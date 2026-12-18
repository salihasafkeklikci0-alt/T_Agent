//! DXGI Desktop Duplication yakalayıcısı (`windows-capture` 2.0).
//!
//! Birincil arka uç. Ekran değiştiğinde Windows kare üretir; değişiklik
//! olmadığında `capture()` GDI yedeğine düşer (bkz. [`gdi`]).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent_core::error::{AgentError, Result};
use agent_core::screen_parser::ScreenCapture;
use agent_core::types::{BBox, CapturedFrame};
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use super::{crop_rgba, gdi, now_ms, preview_png};

/// Yeni kare için en fazla bekleme; süre dolarsa son kare kullanılır.
const CAPTURE_WAIT: Duration = Duration::from_millis(150);
/// DXGI yakalama işleyicisinin hata tipi.
#[derive(Debug)]
pub struct CaptureError(pub String);

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DXGI yakalama hatası: {}", self.0)
    }
}

impl std::error::Error for CaptureError {}

/// Paylaşılan son kare.
#[derive(Clone)]
pub struct FrameData {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub at_ms: i64,
}

/// DXGI kare olayını karşılayan işleyici; son kareyi paylaşılan yuvaya yazar.
pub struct FrameHandler {
    latest: Arc<Mutex<Option<FrameData>>>,
    scratch: Vec<u8>,
}

impl GraphicsCaptureApiHandler for FrameHandler {
    type Flags = ();
    type Error = CaptureError;

    fn new(_ctx: Context<Self::Flags>) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            latest: Arc::new(Mutex::new(None)),
            scratch: Vec::new(),
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame<'_>,
        _control: InternalCaptureControl,
    ) -> std::result::Result<(), Self::Error> {
        let width = frame.width();
        let height = frame.height();
        if width == 0 || height == 0 {
            return Ok(());
        }
        let buffer = frame
            .buffer()
            .map_err(|e| CaptureError(format!("kare tamponu: {e}")))?;
        self.scratch.clear();
        let bytes = buffer.as_nopadding_buffer(&mut self.scratch);
        let needed = width as usize * height as usize * 4;
        if bytes.len() < needed {
            return Err(CaptureError(format!(
                "beklenmeyen kare boyutu: {} < {needed}",
                bytes.len()
            )));
        }
        let data = bytes[..needed].to_vec();
        let mut slot = self
            .latest
            .lock()
            .map_err(|_| CaptureError("kare yuvası kilitlendi".into()))?;
        *slot = Some(FrameData {
            rgba: data,
            width,
            height,
            at_ms: now_ms(),
        });
        Ok(())
    }
}

/// DXGI oturumunu tutan yakalayıcı. `Drop` oturumu durdurur.
pub struct DxgiCapture {
    latest: Arc<Mutex<Option<FrameData>>>,
    control: Option<CaptureControl<FrameHandler, CaptureError>>,
    crop: Option<BBox>,
    backend: &'static str,
    last_seen_ms: i64,
}

impl DxgiCapture {
    /// Birincil monitörde DXGI oturumu başlatır.
    pub fn start() -> Result<Self> {
        let monitor =
            Monitor::primary().map_err(|e| AgentError::Capture(format!("monitör: {e}")))?;
        let settings = Settings::new(
            monitor,
            CursorCaptureSettings::WithCursor,
            DrawBorderSettings::WithoutBorder,
            SecondaryWindowSettings::Exclude,
            MinimumUpdateIntervalSettings::Custom(Duration::from_millis(16)),
            DirtyRegionSettings::ReportOnly,
            ColorFormat::Rgba8,
            (),
        );
        let control = <FrameHandler as GraphicsCaptureApiHandler>::start_free_threaded(settings)
            .map_err(|e| AgentError::Capture(format!("DXGI oturumu: {e}")))?;
        let latest = {
            let callback = control.callback();
            let handler = callback.lock();
            Arc::clone(&handler.latest)
        };
        tracing::info!("DXGI Desktop Duplication yakalaması başlatıldı");
        Ok(Self {
            latest,
            control: Some(control),
            crop: None,
            backend: "dxgi",
            last_seen_ms: 0,
        })
    }

    fn finalize(&self, data: FrameData) -> CapturedFrame {
        let mut frame = CapturedFrame {
            rgba: data.rgba,
            width: data.width,
            height: data.height,
            monitor: 0,
            captured_at_ms: data.at_ms,
        };
        if let Some(crop) = &self.crop {
            if let Some(cropped) = crop_rgba(&frame, crop) {
                frame = cropped;
            }
        }
        frame
    }
}

impl ScreenCapture for DxgiCapture {
    fn capture(&mut self) -> Result<CapturedFrame> {
        self.capture_within(CAPTURE_WAIT)
    }

    fn capture_within(&mut self, wait: Duration) -> Result<CapturedFrame> {
        // Windows Graphics Capture yalnızca ekran DEĞİŞTİĞİNDE kare üretir;
        // ekran sabitse son kare hâlâ günceldir. Yeni kare için kısa bir süre
        // bekle, gelmezse son kareyi kullan; hiç kare yoksa GDI yedeğine düş.
        let deadline = Instant::now() + wait.min(CAPTURE_WAIT);
        loop {
            let latest = match self.latest.lock() {
                Ok(slot) => slot.as_ref().cloned(),
                Err(_) => None,
            };
            if let Some(data) = latest {
                if data.at_ms > self.last_seen_ms || Instant::now() >= deadline {
                    self.last_seen_ms = data.at_ms;
                    self.backend = "dxgi";
                    return Ok(self.finalize(data));
                }
            } else if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        tracing::debug!("DXGI henüz kare üretmedi; GDI yedeği kullanılıyor");
        let frame = gdi::capture_now(self.crop.as_ref())?;
        self.backend = "gdi-fallback";
        Ok(frame)
    }

    fn encode_png(&self, frame: &CapturedFrame, max_width: u32) -> Result<Vec<u8>> {
        preview_png(frame, max_width)
    }

    fn backend_name(&self) -> &str {
        self.backend
    }

    fn set_crop(&mut self, crop: Option<BBox>) {
        self.crop = crop;
    }
}

impl Drop for DxgiCapture {
    fn drop(&mut self) {
        if let Some(control) = self.control.take() {
            if let Err(e) = control.stop() {
                tracing::warn!("DXGI oturumu durdurulamadı: {e}");
            }
        }
    }
}
