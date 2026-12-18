//! Doğruluk ve hız ölçümü: `cargo run --release -p agent-goclick --example eval -- <model_klasörü> <data.jsonl> [ort_kitaplığı]`
//! jsonl satırı: {"image": "...", "bbox": [x1,y1,x2,y2] (piksel), "instruction": "..."} (ml/data/synth biçimi).
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, data) = (Path::new(&a[1]), Path::new(&a[2]));
    let g =
        agent_goclick::GoClick::load(dir, a.get(3).map(PathBuf::from)).expect("model yüklenemedi");
    let root = data.parent().unwrap_or(Path::new("."));
    let (mut hit, mut n, mut ms) = (0, 0, Vec::new());
    for line in std::fs::read_to_string(data).expect("jsonl").lines() {
        let r: serde_json::Value = serde_json::from_str(line).expect("satır");
        let img = image::open(root.join(r["image"].as_str().unwrap_or_default()))
            .expect("görüntü")
            .to_rgb8();
        let b: Vec<f64> = r["bbox"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_f64())
            .collect();
        let t = Instant::now();
        let p = g
            .locate_normalized(r["instruction"].as_str().unwrap_or_default(), &img)
            .expect("çalıştırma");
        ms.push(t.elapsed().as_millis());
        let ok = p.is_some_and(|(x, y)| {
            let (x, y) = (x * img.width() as f64, y * img.height() as f64);
            b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3]
        });
        hit += ok as u32;
        n += 1;
    }
    ms.sort();
    println!(
        "doğruluk {:.1}% ({hit}/{n}), medyan {} ms",
        100.0 * hit as f64 / n.max(1) as f64,
        ms.get(ms.len() / 2).copied().unwrap_or(0)
    );
}
