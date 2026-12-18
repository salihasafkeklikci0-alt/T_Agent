//! Yerel konumlandırıcı modeli (GoClick-TR): indirme, doğrulama, yükleme.
//!
//! Model ~590 MB olduğu için MSI'ya gömülmez; kullanıcı Ayarlar > Gelişmiş'ten
//! indirir. Paket onnxruntime.dll içerdiği (yani çalıştırılabilir kod taşıdığı)
//! için SHA-256 özeti sabit değerle karşılaştırılır; tutmazsa açılmaz.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agent_core::runtime::AgentRuntime;
use futures::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const MODEL_NAME: &str = "goclick-tr-r2";
pub const MODEL_URL: &str =
    "https://github.com/ad2581504-tech/T_Agent/releases/download/model-goclick-tr-r2/goclick-tr-r2.zip";
/// `ml/results/kaggle/model_sha256.txt` (Kaggle sürüm 4 = 2. eğitim koşusu).
pub const MODEL_SHA256: &str = "49184660bb91db430b9a2f5b33a3c001724d4336b6e258fb2a9ffff3ee70a462";
pub const MODEL_BYTES: u64 = 593_246_535;

#[derive(Clone, Default, Serialize)]
pub struct LocalModelStatus {
    pub installed: bool,
    pub loaded: bool,
    pub downloading: bool,
    /// 0-1 arası indirme ilerlemesi.
    pub progress: f64,
    pub size_mb: u64,
    pub error: Option<String>,
}

pub struct LocalModel {
    pub dir: PathBuf,
    status: Mutex<LocalModelStatus>,
}

impl LocalModel {
    pub fn new(app_dir: &Path) -> Arc<Self> {
        let dir = app_dir.join("models").join(MODEL_NAME);
        Arc::new(Self {
            status: Mutex::new(LocalModelStatus {
                installed: agent_goclick::is_installed(&dir),
                size_mb: MODEL_BYTES / 1_000_000,
                ..Default::default()
            }),
            dir,
        })
    }

    pub fn status(&self) -> LocalModelStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn update(&self, f: impl FnOnce(&mut LocalModelStatus)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }

    /// Kuruluysa modeli yükleyip çalışma zamanına takar (birkaç saniye sürer).
    pub fn load_into(&self, runtime: &AgentRuntime) {
        if !agent_goclick::is_installed(&self.dir) {
            return;
        }
        let dll = self.dir.join("onnxruntime.dll");
        let lib = if dll.is_file() {
            Some(dll)
        } else {
            std::env::var("ORT_DYLIB_PATH").ok().map(PathBuf::from)
        };
        match agent_goclick::GoClick::load(&self.dir, lib) {
            Ok(g) => {
                runtime.set_local_grounder(Some(Arc::new(g)));
                self.update(|s| {
                    s.loaded = true;
                    s.error = None;
                });
            }
            Err(e) => {
                tracing::warn!("yerel konumlandırıcı yüklenemedi: {e}");
                self.update(|s| s.error = Some(format!("Model yüklenemedi: {e}")));
            }
        }
    }

    /// İndirir, özeti doğrular, açar ve yükler. İlerleme `status()` ile izlenir.
    pub async fn download(self: Arc<Self>, runtime: Arc<AgentRuntime>) -> Result<(), String> {
        if self.status().downloading {
            return Ok(());
        }
        self.update(|s| {
            s.downloading = true;
            s.progress = 0.0;
            s.error = None;
        });
        let result = self.download_inner().await;
        self.update(|s| {
            s.downloading = false;
            s.installed = agent_goclick::is_installed(&self.dir);
            if let Err(e) = &result {
                s.error = Some(e.clone());
            }
        });
        result?;
        let me = Arc::clone(&self);
        tokio::task::spawn_blocking(move || me.load_into(&runtime))
            .await
            .map_err(|e| e.to_string())
    }

    async fn download_inner(&self) -> Result<(), String> {
        let parent = self.dir.parent().ok_or("model klasörü yok")?.to_path_buf();
        std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let tmp_zip = parent.join(format!("{MODEL_NAME}.zip.part"));
        let resp = reqwest::get(MODEL_URL)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("İndirilemedi: {e}"))?;
        let total = resp.content_length().unwrap_or(MODEL_BYTES).max(1);
        let mut file = std::fs::File::create(&tmp_zip).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut done = 0u64;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("İndirme kesildi: {e}"))?;
            hasher.update(&chunk);
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            done += chunk.len() as u64;
            self.update(|s| s.progress = (done as f64 / total as f64).min(1.0));
        }
        drop(file);
        let digest = format!("{:x}", hasher.finalize());
        if digest != MODEL_SHA256 {
            let _ = std::fs::remove_file(&tmp_zip);
            return Err("İndirilen dosya doğrulanamadı (özet tutmuyor); tekrar deneyin.".into());
        }
        let staging = parent.join(format!("{MODEL_NAME}.new"));
        let _ = std::fs::remove_dir_all(&staging);
        let zip_path = tmp_zip.clone();
        let out = staging.clone();
        tokio::task::spawn_blocking(move || extract(&zip_path, &out))
            .await
            .map_err(|e| e.to_string())??;
        let _ = std::fs::remove_file(&tmp_zip);
        // Yüklü eski model dosyaları (Windows'ta açık DLL) silinemeyebilir: yeni klasör yanına konur.
        if self.dir.exists() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
        std::fs::rename(&staging, &self.dir).map_err(|e| e.to_string())
    }
}

/// Düz (alt klasörsüz) zip'i açar; yalnızca beklenen dosya adlarını yazar.
fn extract(zip_path: &Path, out: &Path) -> Result<(), String> {
    let allowed: Vec<&str> = agent_goclick::MODEL_FILES
        .iter()
        .copied()
        .chain(["onnxruntime.dll", "RAPOR.md"])
        .collect();
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().to_string();
        if !allowed.contains(&name.as_str()) {
            continue;
        }
        let mut dst = std::fs::File::create(out.join(&name)).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut dst).map_err(|e| e.to_string())?;
    }
    if agent_goclick::is_installed(out) {
        Ok(())
    } else {
        Err("Paket eksik dosya içeriyor.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_keeps_only_known_files() {
        let d = std::env::temp_dir().join(format!("goclick-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let zp = d.join("m.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
            let o = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for n in agent_goclick::MODEL_FILES
                .iter()
                .chain(&["../kaçak.txt", "baska.exe"])
            {
                w.start_file(*n, o).unwrap();
                w.write_all(b"x").unwrap();
            }
            w.finish().unwrap();
        }
        extract(&zp, &d.join("out")).unwrap();
        assert!(agent_goclick::is_installed(&d.join("out")));
        assert!(!d.join("out").join("baska.exe").exists());
        assert!(!d.join("kaçak.txt").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
