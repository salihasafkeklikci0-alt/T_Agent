//! `agent-windows` — Windows platform uygulaması.
//!
//! | Modül   | İçerik |
//! |---------|--------|
//! | capture | DXGI Desktop Duplication (birincil) + GDI BitBlt (yedek) |
//! | uia     | UI Automation eleman ağacı → `ScreenParser` |
//! | input   | UWP `InputInjector` + `SendInput` yedeği → `ActionExecutor` |
//! | overlay | Yapay zekâ imleci: `WS_EX_LAYERED` pencere + tiny-skia 125 Hz render → `OverlayRenderer` |
//! | secrets | `keyring` → Windows Credential Manager (DPAPI) |
//! | hotkey  | Global kill switch kısayolu (`Ctrl+Alt+Shift+K`) |
//! | takeover | Fiziksel devralma: kullanıcı fareyi/klavyeyi kullanınca ajan durur (DeskDive) |
//!
//! Windows dışı derlemelerde mock uygulamalar döner (geliştirme/test için);
//! üretim hedefi Windows'tur.

use agent_core::action_executor::ActionExecutor;
use agent_core::error::{AgentError, Result};
use agent_core::overlay_renderer::OverlayRenderer;
use agent_core::screen_parser::{ScreenCapture, ScreenParser};
use agent_core::secrets::SecureStore;
use std::sync::Arc;

pub mod capture;
pub mod hotkey;
pub mod input;
pub mod overlay;
pub mod secrets;
pub mod takeover;

#[cfg(windows)]
pub mod uia;

#[cfg(not(windows))]
pub mod mock;

/// Ekran yakalayıcı oluştur (DXGI → GDI yedeği).
pub fn create_capture() -> Result<Box<dyn ScreenCapture + Send>> {
    #[cfg(windows)]
    {
        match capture::dxgi::DxgiCapture::start() {
            Ok(c) => Ok(Box::new(c)),
            Err(e) => {
                tracing::warn!("DXGI yakalama başlatılamadı, GDI'ye düşülüyor: {e}");
                Ok(Box::new(capture::gdi::GdiCapture::new()?))
            }
        }
    }
    #[cfg(not(windows))]
    {
        tracing::warn!("Windows dışı platform: mock ekran yakalayıcı kullanılıyor");
        Ok(Box::new(mock::MockCapture::new()))
    }
}

/// UIA ekran ayrıştırıcısı oluştur.
pub fn create_parser() -> Result<Arc<dyn ScreenParser>> {
    #[cfg(windows)]
    {
        Ok(Arc::new(uia::UiAParser::new()))
    }
    #[cfg(not(windows))]
    {
        Ok(Arc::new(mock::MockParser::new()))
    }
}

/// Eylem yürütücü oluştur.
pub fn create_executor(overlay: Option<Arc<dyn OverlayRenderer>>) -> Arc<dyn ActionExecutor> {
    #[cfg(windows)]
    {
        Arc::new(input::WindowsExecutor::new(overlay))
    }
    #[cfg(not(windows))]
    {
        Arc::new(mock::MockExecutor::new(overlay))
    }
}

/// Overlay oluştur.
pub fn create_overlay() -> Result<Arc<dyn OverlayRenderer>> {
    #[cfg(windows)]
    {
        Ok(Arc::new(overlay::WindowsOverlay::start()?))
    }
    #[cfg(not(windows))]
    {
        tracing::warn!("Windows dışı platform: mock overlay kullanılıyor");
        Ok(Arc::new(mock::MockOverlay::new()))
    }
}

/// Güvenli saklayıcı (Credential Manager).
pub fn create_secure_store() -> Result<Arc<dyn SecureStore>> {
    secrets::create_store()
}

/// Windows dışı platformda yakalama/overlay gibi platform yetenekleri yok.
pub fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else {
        "mock"
    }
}

/// Desteklenmeyen platform hatası üretici (yedek).
pub fn unsupported(what: &str) -> AgentError {
    AgentError::UnsupportedPlatform(format!("{what} yalnızca Windows'ta kullanılabilir"))
}

pub use hotkey::{spawn_kill_hotkey, KillCallback};
pub use takeover::{spawn_takeover_watch, TakeoverKind};
