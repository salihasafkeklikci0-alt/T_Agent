//! NVIDIA NIM sağlayıcısı — `https://integrate.api.nvidia.com/v1`.
//!
//! OpenAI-uyumlu `chat/completions` (SSE streaming) ve `models` uçları.
//! KVKK/veri politikası: `data_retention=false`, `no_training=true`
//! yapılandırmada sabittir; isteğe bağlı başlık olarak da iletilir.

mod client;
mod diagnose;
mod pricing;
pub mod tts;

pub use client::{NimConfig, NimProvider};
pub use diagnose::{DiagStep, Diagnosis};
pub use pricing::price_for;

/// Varsayılan uç adresi: SSB EVREN LLM çıkarım servisi (OpenAI uyumlu).
/// Tüm kurulumlar bu adresi kullanır; kullanıcı ayarı yoktur.
pub const DEFAULT_BASE_URL: &str = "https://evren-llmapi.ssyz.org.tr/v1";

/// Varsayılan model: Qwen3-VL-30B (EVREN'de ekran görüntülü çağrıda ~3,7 sn).
pub const DEFAULT_MODEL: &str = "qwen3-vl-30b";
