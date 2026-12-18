//! Overlay: sanal imleç halkası, hedef vurgusu ve ipucu balonu.
//!
//! Windows'ta tek bir `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST |
//! WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` pencere tüm sanal ekranı kaplar;
//! render iş parçacığı 125 Hz'de (8 ms) **yalnızca durum değiştiğinde**
//! yeniden boyar (`dirty` bayrağı) ve boşaldığında pencereyi gizler.

#[cfg_attr(not(windows), allow(unused_imports))]
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use agent_core::error::{AgentError, Result};
#[cfg(windows)]
use agent_core::overlay_renderer::OverlayRenderer;
use agent_core::overlay_renderer::{CursorStyle, HighlightStyle};
use agent_core::types::BBox;

pub mod renderer;
#[cfg(windows)]
pub mod window;

/// Süre (ms): gizleme sönümlemesi.
#[allow(dead_code)]
const FADE_MS: u128 = 180;
/// Render periyodu (µs): 125 Hz.
#[allow(dead_code)]
const TICK_US: u64 = 8_000;
/// İmleç animasyonu yakınsama eşiği (piksel).
#[allow(dead_code)]
const CURSOR_EPS: f64 = 0.5;
/// Hareket süresi sınırları (ms). Süre mesafeyle birlikte uzar; gerçek
/// imlecin yolculuğuyla aynıdır (DeskDive: 90–220 ms, ease-out).
const MOVE_MIN_MS: f64 = 90.0;
const MOVE_MAX_MS: f64 = 220.0;
const MOVE_MS_PER_PX: f64 = 0.20;
/// Tıklama dalgası süresi (ms).
pub const RIPPLE_MS: u128 = 520;

/// Mesafeye göre hareket süresi (ms).
fn move_duration_ms(dist: f64) -> f64 {
    (MOVE_MIN_MS + dist * MOVE_MS_PER_PX).clamp(MOVE_MIN_MS, MOVE_MAX_MS)
}

/// Hızlı başlayıp yumuşak duran eğri (ease-out quad); gerçek imleçle aynı.
fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2)
}

/// Başlangıçtan hedefe düz yol üzerindeki nokta (gerçek imleçle aynı yol).
fn path_point(from: (f64, f64), to: (f64, f64), t: f64) -> (f64, f64) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

/// Süren bir imleç hareketi.
#[derive(Debug, Clone, Copy)]
pub struct CursorMove {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub start: Instant,
    pub duration_ms: f64,
}

/// Overlay'in paylaşılan durumu (trait çağrıları ↔ render iş parçacığı).
#[derive(Debug, Clone)]
pub struct OverlayState {
    /// Hedef konum (mutlak ekran koordinatı).
    pub cursor: Option<(f64, f64)>,
    /// Animasyondaki mevcut konum.
    pub cursor_pos: (f64, f64),
    pub cursor_style: CursorStyle,
    pub highlight: Option<(BBox, HighlightStyle)>,
    pub tooltip: Option<(String, f64, f64)>,
    /// Süren hareket (ease-out).
    pub movement: Option<CursorMove>,
    /// Son tıklama anı (dalga animasyonu için).
    pub click_at: Option<Instant>,
    /// Yazma göstergesinin başladığı an (üç nokta animasyonu).
    pub typing_since: Option<Instant>,
    /// Görünürlük (sönümleme tamamlanınca `false` olur).
    pub visible: bool,
    /// Sönümleme başlangıcı.
    pub fade_start: Option<Instant>,
    /// Genel saydamlık (255 → 0).
    pub alpha: u8,
    /// Yeniden çizim gerekli.
    pub dirty: bool,
}

impl OverlayState {
    /// Başlangıç durumu (gizli).
    pub fn initial() -> Self {
        Self {
            cursor: None,
            cursor_pos: (0.0, 0.0),
            cursor_style: CursorStyle::Idle,
            highlight: None,
            tooltip: None,
            movement: None,
            click_at: None,
            typing_since: None,
            visible: false,
            fade_start: None,
            alpha: 255,
            dirty: false,
        }
    }

    /// İmleci yeni hedefe götürmeye başlar.
    pub fn start_move(&mut self, to: (f64, f64), now: Instant) {
        let from = self.cursor_pos;
        let dist = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        self.cursor = Some(to);
        self.movement = if dist > CURSOR_EPS {
            Some(CursorMove {
                from,
                to,
                start: now,
                duration_ms: move_duration_ms(dist),
            })
        } else {
            self.cursor_pos = to;
            None
        };
        self.dirty = true;
    }

    /// Animasyonları ilerletir; değişiklik varsa `dirty` işaretlenir.
    #[allow(dead_code)]
    fn advance(&mut self) {
        self.advance_at(Instant::now());
    }

    /// `now` anına göre animasyonları ilerletir (test ve önizleme için).
    pub fn advance_at(&mut self, now: Instant) {
        // Hedef doğrudan değiştiyse (hareket başlatılmadan) yine yumuşakça git.
        if let Some(target) = self.cursor {
            let moving_to = self.movement.map(|m| m.to);
            if moving_to != Some(target) && self.cursor_pos != target {
                self.start_move(target, now);
            }
        }
        if let Some(m) = self.movement {
            let elapsed = now.saturating_duration_since(m.start).as_secs_f64() * 1000.0;
            let t = (elapsed / m.duration_ms).clamp(0.0, 1.0);
            self.cursor_pos = if t >= 1.0 {
                m.to
            } else {
                path_point(m.from, m.to, ease_out(t))
            };
            if t >= 1.0 {
                self.movement = None;
            }
            self.dirty = true;
        }
        // Yazma göstergesi: noktalar sürekli canlandırılır.
        if self.typing_since.is_some() && self.visible {
            self.dirty = true;
        }
        // Tıklama dalgası: süre boyunca her karede yeniden çiz.
        if let Some(at) = self.click_at {
            if now.saturating_duration_since(at).as_millis() >= RIPPLE_MS {
                self.click_at = None;
            }
            self.dirty = true;
        }
        // Sönümleme (255 → 0 doğrusal).
        if let Some(start) = self.fade_start {
            let elapsed = now.saturating_duration_since(start).as_millis();
            let linear = if elapsed >= FADE_MS {
                0u8
            } else {
                (255u32 as u128 * (FADE_MS - elapsed) / FADE_MS) as u8
            };
            if self.alpha != linear {
                self.alpha = linear;
                self.dirty = true;
            }
            if linear == 0 {
                self.visible = false;
                self.fade_start = None;
                // Bir sonraki görev temiz başlasın.
                self.highlight = None;
                self.tooltip = None;
                self.click_at = None;
                self.typing_since = None;
                self.movement = None;
                self.dirty = true;
            }
        }
    }
}

/// Kilit zehirlenmesini tek yere çevirir.
#[cfg_attr(not(windows), allow(dead_code))]
fn lock_state(state: &Mutex<OverlayState>) -> Result<MutexGuard<'_, OverlayState>> {
    state
        .lock()
        .map_err(|_| AgentError::Other("overlay durumu kilitlendi".into()))
}

/// Windows overlay uygulaması (render iş parçacığını başlatır).
#[cfg(windows)]
pub struct WindowsOverlay {
    state: Arc<Mutex<OverlayState>>,
}

#[cfg(windows)]
impl WindowsOverlay {
    /// Overlay'i başlatır: katmanlı pencere + 125 Hz render iş parçacığı.
    pub fn start() -> Result<Self> {
        let state = Arc::new(Mutex::new(OverlayState::initial()));
        let thread_state = Arc::clone(&state);
        std::thread::Builder::new()
            .name("agent-overlay".into())
            .spawn(move || {
                if let Err(e) = window::render_loop(thread_state) {
                    tracing::error!("overlay render döngüsü durdu: {e}");
                }
            })
            .map_err(|e| AgentError::Other(format!("overlay iş parçacığı: {e}")))?;
        tracing::info!("overlay başlatıldı (125 Hz, dirty-flag)");
        Ok(Self { state })
    }
}

#[cfg(windows)]
impl OverlayRenderer for WindowsOverlay {
    fn move_cursor(&self, x: f64, y: f64) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        if s.cursor.is_none() || !s.visible {
            // İlk görünüş: gerçek imlecin olduğu yerden süzülmeye başla.
            s.cursor_pos = window::real_cursor_pos().unwrap_or((x, y));
            s.movement = None;
        }
        s.start_move((x, y), Instant::now());
        s.fade_start = None;
        s.visible = true;
        s.alpha = 255;
        s.dirty = true;
        Ok(())
    }

    fn set_cursor_style(&self, style: CursorStyle) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        if style == CursorStyle::Clicking {
            s.click_at = Some(Instant::now());
        }
        if style == CursorStyle::Typing {
            if s.typing_since.is_none() {
                s.typing_since = Some(Instant::now());
            }
        } else if s.typing_since.take().is_some() {
            s.dirty = true;
        }
        if s.cursor_style != style {
            s.cursor_style = style;
            s.dirty = true;
        }
        Ok(())
    }

    fn clear_highlight(&self) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        if s.highlight.take().is_some() {
            s.dirty = true;
        }
        Ok(())
    }

    fn highlight(&self, bbox: BBox, style: HighlightStyle) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        s.highlight = Some((bbox, style));
        s.fade_start = None;
        if !s.visible {
            s.visible = true;
            s.alpha = 255;
        }
        s.dirty = true;
        Ok(())
    }

    fn tooltip(&self, text: &str, x: f64, y: f64) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        let short: String = text.chars().take(120).collect();
        s.tooltip = Some((short, x, y));
        s.fade_start = None;
        if !s.visible {
            s.visible = true;
            s.alpha = 255;
        }
        s.dirty = true;
        Ok(())
    }

    fn hide(&self) -> Result<()> {
        let mut s = lock_state(&self.state)?;
        if s.visible && s.fade_start.is_none() {
            s.fade_start = Some(Instant::now());
            s.dirty = true;
        }
        Ok(())
    }

    fn set_visible(&self, visible: bool) -> Result<()> {
        if visible {
            let mut s = lock_state(&self.state)?;
            s.fade_start = None;
            if !s.visible || s.alpha != 255 {
                s.visible = true;
                s.alpha = 255;
                s.dirty = true;
            }
        } else {
            self.hide()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn fade_completes_to_hidden() {
        let mut state = OverlayState::initial();
        state.visible = true;
        state.fade_start = Some(Instant::now() - Duration::from_millis(FADE_MS as u64 + 10));
        state.advance();
        assert_eq!(state.alpha, 0);
        assert!(!state.visible);
        assert!(state.dirty);
    }

    #[test]
    fn cursor_travels_with_the_real_pointer_and_stops_dirty() {
        let mut state = OverlayState::initial();
        let t0 = Instant::now();
        state.start_move((400.0, 0.0), t0);
        let dur = state.movement.unwrap().duration_ms;
        assert!((dur - 170.0).abs() < 1e-9, "400 px -> 90 + 0.2*400 ms");
        // Ease-out: sürenin yarısında yolun yarısından fazlası alınmış olur.
        state.advance_at(t0 + Duration::from_millis((dur / 2.0) as u64));
        assert!(state.cursor_pos.0 > 250.0 && state.cursor_pos.0 < 400.0);
        assert_eq!(state.cursor_pos.1, 0.0);
        // Süre bitince tam hedefte.
        state.advance_at(t0 + Duration::from_millis(dur as u64 + 20));
        assert_eq!(state.cursor_pos, (400.0, 0.0));
        assert!(state.movement.is_none());
        state.dirty = false;
        state.advance_at(t0 + Duration::from_millis(dur as u64 + 40));
        assert!(!state.dirty, "hedefe vardıktan sonra dirty kalmamalı");
    }

    #[test]
    fn easing_is_smooth_at_both_ends() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.1) > 0.1);
        assert!(ease_out(0.9) < 1.0);
        assert_eq!(move_duration_ms(5.0), 91.0);
        assert_eq!(move_duration_ms(5000.0), MOVE_MAX_MS);
    }

    #[test]
    fn click_ripple_expires() {
        let mut state = OverlayState::initial();
        state.click_at = Some(Instant::now() - Duration::from_millis(RIPPLE_MS as u64 + 5));
        state.advance();
        assert!(state.click_at.is_none());
        state.click_at = Some(Instant::now());
        state.dirty = false;
        state.advance();
        assert!(state.dirty, "dalga sürerken yeniden çizilmeli");
    }

    #[test]
    fn typing_indicator_keeps_redrawing() {
        let mut state = OverlayState::initial();
        state.visible = true;
        state.typing_since = Some(Instant::now());
        state.dirty = false;
        state.advance();
        assert!(state.dirty, "yazma noktaları canlandırılmalı");
    }

    #[test]
    fn initial_state_is_hidden() {
        let state = OverlayState::initial();
        assert!(!state.visible);
        assert_eq!(state.alpha, 255);
        assert!(!state.dirty);
    }
}
