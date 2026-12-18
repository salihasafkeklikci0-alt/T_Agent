//! GoClick-TR: cihazda çalışan GUI konumlandırıcı (Florence-2 tabanlı, ~0,27B).
//!
//! Model klasörü (`goclick-tr-r2.zip` açılmış hali) şunları içerir:
//! `vision_encoder_int8.onnx`, `text_encoder_int8.onnx`, `decoder_int8.onnx`,
//! `meta.json`, `tokenizer.json` ve Windows'ta `onnxruntime.dll`.
//! Eğitim ve dışa aktarma: `ml/` (Python tarafı `ml/export/export_onnx.py`).
//!
//! Akış Python'daki `OnnxGrounder` ile aynıdır: görüntü 768x768'e indirilip
//! normalize edilir, istem "Hedefi bul: …" kalıbıyla belirteçlenir, kod çözücü
//! önbelleksiz ve açgözlü çalışır, çıktıdaki ilk iki `<loc_N>` noktayı verir.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use agent_core::grounder::LocalGrounder;
use base64::Engine;
use image::imageops::FilterType;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use tokenizers::Tokenizer;

/// Paketteki dosyalar; hepsi varsa model "yüklü" sayılır.
pub const MODEL_FILES: [&str; 5] = [
    "vision_encoder_int8.onnx",
    "text_encoder_int8.onnx",
    "decoder_int8.onnx",
    "meta.json",
    "tokenizer.json",
];

/// İnce ayarda Türkçe tarifler için kullanılan istem kalıbı (`ml/goclick/model.py` > "tr").
pub fn prompt(target: &str) -> String {
    format!(
        "Hedefi bul: {} (Output the center coordinates of the target)",
        target.trim()
    )
}

#[derive(Deserialize)]
struct Meta {
    start_ids: Vec<i64>,
    eos: i64,
    image_size: Vec<u32>,
    image_mean: Vec<f32>,
    image_std: Vec<f32>,
}

pub struct GoClick {
    vision: Mutex<Session>,
    text: Mutex<Session>,
    decoder: Mutex<Session>,
    tokenizer: Tokenizer,
    meta: Meta,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Model klasöründe tüm dosyalar var mı?
pub fn is_installed(dir: &Path) -> bool {
    MODEL_FILES.iter().all(|f| dir.join(f).is_file())
}

impl GoClick {
    /// Model klasöründen yükler. `runtime_lib` verilirse onnxruntime oradan
    /// yüklenir (Windows'ta paketteki `onnxruntime.dll`); süreç başına bir kez.
    pub fn load(dir: &Path, runtime_lib: Option<PathBuf>) -> Result<Self, String> {
        if let Some(lib) = runtime_lib {
            // onnxruntime süreç başına bir kez yüklenir; yeniden yüklemede ilk kitaplık kalır.
            static INIT: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
            INIT.get_or_init(|| {
                ort::init_from(lib.to_string_lossy())
                    .commit()
                    .map(|_| ())
                    .map_err(err)
            })
            .clone()?;
        }
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
        let open = |name: &str| -> Result<Mutex<Session>, String> {
            Session::builder()
                .map_err(err)?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .map_err(err)?
                .with_intra_threads(threads)
                .map_err(err)?
                .commit_from_file(dir.join(name))
                .map(Mutex::new)
                .map_err(|e| format!("{name}: {e}"))
        };
        let meta: Meta =
            serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).map_err(err)?)
                .map_err(err)?;
        if meta.image_size.len() != 2 || meta.image_mean.len() != 3 || meta.image_std.len() != 3 {
            return Err("meta.json beklenen biçimde değil".into());
        }
        Ok(Self {
            vision: open("vision_encoder_int8.onnx")?,
            text: open("text_encoder_int8.onnx")?,
            decoder: open("decoder_int8.onnx")?,
            tokenizer: Tokenizer::from_file(dir.join("tokenizer.json")).map_err(err)?,
            meta,
        })
    }

    /// Görüntüyü modelin beklediği [1,3,H,W] dizisine çevirir.
    fn pixels(&self, img: &image::RgbImage) -> (Vec<usize>, Vec<f32>) {
        let (h, w) = (self.meta.image_size[0], self.meta.image_size[1]);
        // Florence işlemcisi BICUBIC kullanır; CatmullRom aynı ailedendir.
        let r = image::imageops::resize(img, w, h, FilterType::CatmullRom);
        let plane = (w * h) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (i, p) in r.pixels().enumerate() {
            for c in 0..3 {
                data[c * plane + i] =
                    (p[c] as f32 / 255.0 - self.meta.image_mean[c]) / self.meta.image_std[c];
            }
        }
        (vec![1, 3, h as usize, w as usize], data)
    }

    /// Hedefin merkezi, 0-1 aralığında (x, y).
    pub fn locate_normalized(
        &self,
        target: &str,
        img: &image::RgbImage,
    ) -> Result<Option<(f64, f64)>, String> {
        let (shape, data) = self.pixels(img);
        let feats = {
            let mut s = self.vision.lock().map_err(err)?;
            let out = s
                .run(
                    ort::inputs!["pixel_values" => Tensor::from_array((shape, data)).map_err(err)?],
                )
                .map_err(err)?;
            let (sh, d) = out["image_features"]
                .try_extract_tensor::<f32>()
                .map_err(err)?;
            (
                sh.iter().map(|&v| v as usize).collect::<Vec<_>>(),
                d.to_vec(),
            )
        };
        let enc = self.tokenizer.encode(prompt(target), true).map_err(err)?;
        let ids: Vec<i64> = enc.get_ids().iter().map(|&v| v as i64).collect();
        let hidden = {
            let mut s = self.text.lock().map_err(err)?;
            let out = s
                .run(ort::inputs![
                    "image_features" => Tensor::from_array((feats.0, feats.1)).map_err(err)?,
                    "input_ids" => Tensor::from_array(([1usize, ids.len()], ids)).map_err(err)?
                ])
                .map_err(err)?;
            let (sh, d) = out["encoder_hidden_states"]
                .try_extract_tensor::<f32>()
                .map_err(err)?;
            (
                sh.iter().map(|&v| v as usize).collect::<Vec<_>>(),
                d.to_vec(),
            )
        };
        let mut seq = self.meta.start_ids.clone();
        let mut dec = self.decoder.lock().map_err(err)?;
        for _ in 0..12 {
            let out = dec
                .run(ort::inputs![
                    "decoder_input_ids" => Tensor::from_array(([1usize, seq.len()], seq.clone())).map_err(err)?,
                    "encoder_hidden_states" => Tensor::from_array((hidden.0.clone(), hidden.1.clone())).map_err(err)?
                ])
                .map_err(err)?;
            let (_, logits) = out["logits"].try_extract_tensor::<f32>().map_err(err)?;
            let next = logits
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(self.meta.eos, |(i, _)| i as i64);
            seq.push(next);
            if next == self.meta.eos {
                break;
            }
        }
        let tokens: Vec<String> = seq
            .iter()
            .filter_map(|&id| self.tokenizer.id_to_token(id as u32))
            .collect();
        Ok(parse_locs(&tokens))
    }
}

/// İlk iki `<loc_N>` belirtecinden 0-1 aralığında nokta (Python `parse_point` ile aynı).
pub fn parse_locs(tokens: &[String]) -> Option<(f64, f64)> {
    let mut v = tokens.iter().filter_map(|t| {
        t.strip_prefix("<loc_")?
            .strip_suffix('>')?
            .parse::<u32>()
            .ok()
    });
    let (x, y) = (v.next()?, v.next()?);
    Some((
        x.min(999) as f64 / 1000.0 + 0.0005,
        y.min(999) as f64 / 1000.0 + 0.0005,
    ))
}

impl LocalGrounder for GoClick {
    fn locate(
        &self,
        target: &str,
        image_png_b64: &str,
        image_w: u32,
        image_h: u32,
    ) -> Result<Option<(f64, f64)>, String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image_png_b64)
            .map_err(err)?;
        let img = image::load_from_memory(&bytes).map_err(err)?.to_rgb8();
        Ok(self
            .locate_normalized(target, &img)?
            .map(|(x, y)| (x * image_w as f64, y * image_h as f64)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_first_two_locations() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_locs(&t(&[
                "</s>",
                "<s>",
                "(",
                "<loc_500>",
                ",",
                "<loc_250>",
                ")",
                "</s>"
            ])),
            Some((0.5005, 0.2505))
        );
        let (x, y) = parse_locs(&t(&["<loc_1000>", "<loc_3>"])).unwrap();
        assert!((x - 0.9995).abs() < 1e-9 && (y - 0.0035).abs() < 1e-9);
        assert_eq!(parse_locs(&t(&["<loc_12>", "x"])), None);
    }

    /// Gerçek modelle uçtan uca: `GOCLICK_DIR` (ve Linux'ta `ORT_DYLIB_PATH`) verilirse çalışır.
    #[test]
    fn real_model_finds_a_button_when_available() {
        let Ok(dir) = std::env::var("GOCLICK_DIR") else {
            return;
        };
        let lib = std::env::var("ORT_DYLIB_PATH").ok().map(PathBuf::from);
        let g = GoClick::load(Path::new(&dir), lib).expect("yükleme");
        // Beyaz zemin, sağ altta mavi "Kaydet" kutusu yerine düz renkli blok: nokta görüntü içinde olmalı.
        let mut img = image::RgbImage::from_pixel(1280, 720, image::Rgb([255, 255, 255]));
        for y in 600..660 {
            for x in 1000..1200 {
                img.put_pixel(x, y, image::Rgb([0, 90, 200]));
            }
        }
        let p = g.locate_normalized("mavi düğme", &img).expect("çalıştırma");
        let (x, y) = p.expect("nokta yok");
        assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y));
        eprintln!("nokta: {x:.3},{y:.3}");
    }
}
