//! Fiziksel devralma (DeskDive "cursor takeover" uyarlaması).
//!
//! Ajan çalışırken kullanıcı fareyi oynatır, tıklar, tekerleği çevirir ya da
//! bir tuşa basarsa ajan anında durur: denetim her zaman insandadır. Ajanın
//! kendi gönderdiği olaylar (`SendInput` + [`MARKER`]) ve `SetCursorPos`
//! sıçramaları sayılmaz. İki kez hızlıca Esc görev sürerken her durumda durdurur.
//!
//! Düşük seviyeli `WH_MOUSE_LL` / `WH_KEYBOARD_LL` kancaları ayrı bir iş
//! parçacığında kurulur; geri çağırımlar kısa tutulur. Yazılan metin
//! toplanmaz, yalnızca "bir tuşa basıldı" bilgisi kullanılır.
//!
//! Kaynak: <https://github.com/lymvista/DeskDive> (MIT OR Apache-2.0),
//! `src/desktop/win32/input.rs` ve `src/control/owner.rs`.

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Ajanın enjekte ettiği girdilere `dwExtraInfo` olarak yazılan işaret.
pub const MARKER: usize = 0x5441_4745;
/// Bu kadar pikselden küçük fiziksel fare titremeleri yok sayılır.
pub const DEADBAND_PX: f64 = 6.0;
/// İki Esc arasındaki en uzun süre.
pub const DOUBLE_ESCAPE: Duration = Duration::from_millis(600);

/// Devralma sebebi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeoverKind {
    /// Kullanıcı fareyi oynattı / tıkladı / kaydırdı.
    Mouse,
    /// Kullanıcı bir tuşa bastı.
    Key,
    /// Kullanıcı iki kez Esc'ye bastı (onay beklerken de durdurur).
    DoubleEscape,
}

impl TakeoverKind {
    /// Denetim kaydında görünen kaynak adı.
    pub fn source(self) -> &'static str {
        match self {
            TakeoverKind::Mouse => "takeover-mouse",
            TakeoverKind::Key => "takeover-key",
            TakeoverKind::DoubleEscape => "double-escape",
        }
    }
}

/// Bu tür girdi şu an ajanı durdurmalı mı? (ör. fare yalnızca ajan ekranı
/// kullanırken, çift Esc görev sürdüğü sürece.)
pub type ArmedFn = Arc<dyn Fn(TakeoverKind) -> bool + Send + Sync + 'static>;
/// Devralma olduğunda çağrılır.
pub type TakeoverFn = Arc<dyn Fn(TakeoverKind) + Send + Sync + 'static>;

/// Ajanın son taşıdığı imleç noktaları (x,y tek sayıya paketli). Kanca
/// olayı birkaç adım geç işleyebildiği için tek nokta yetmez.
const RECENT: usize = 16;
static RECENT_SYNTHETIC: [AtomicI64; RECENT] = [const { AtomicI64::new(i64::MIN) }; RECENT];
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

fn pack(x: i32, y: i32) -> i64 {
    ((x as i64) << 32) | (y as u32 as i64)
}

/// Ajan imleci bir noktaya taşımadan hemen önce çağırır; o noktaya gelen
/// fare olayı fiziksel sayılmaz (`SetCursorPos` enjekte bayrağı taşımaz).
pub fn note_synthetic_move(x: i32, y: i32) {
    let slot = NEXT_SLOT.fetch_add(1, Ordering::Relaxed) % RECENT;
    RECENT_SYNTHETIC[slot].store(pack(x, y), Ordering::SeqCst);
}

/// Olay ajandan mı geldi? Nokta eşleşmesi yalnızca imleç hareketinde
/// geçerlidir: kullanıcı ajanın bıraktığı noktada tıklarsa bu fizikseldir.
pub fn is_synthetic(injected: bool, extra: usize, motion_at: Option<(i32, i32)>) -> bool {
    injected
        || extra == MARKER
        || motion_at.is_some_and(|(x, y)| {
            let packed = pack(x, y);
            RECENT_SYNTHETIC
                .iter()
                .any(|p| p.load(Ordering::SeqCst) == packed)
        })
}

/// Fiziksel fare hareketi devralma eşiğini aştı mı?
pub fn exceeds_deadband(dx: f64, dy: f64) -> bool {
    dx.hypot(dy) > DEADBAND_PX
}

/// Kancaları kuran iş parçacığını başlatır.
#[cfg(windows)]
pub fn spawn_takeover_watch(armed: ArmedFn, on_takeover: TakeoverFn) {
    let spawned = std::thread::Builder::new()
        .name("agent-takeover".into())
        .spawn(move || win::run(armed, on_takeover));
    if let Err(e) = spawned {
        tracing::warn!("devralma izleyicisi başlatılamadı: {e}");
    }
}

/// Windows dışı: kanca yok.
#[cfg(not(windows))]
pub fn spawn_takeover_watch(_armed: ArmedFn, _on_takeover: TakeoverFn) {
    tracing::debug!("fiziksel devralma yalnızca Windows'ta desteklenir");
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::cell::{Cell, OnceCell};
    use std::time::Instant;

    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetCursorPos, GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
        WH_KEYBOARD_LL, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    };

    struct Watch {
        armed: ArmedFn,
        on_takeover: TakeoverFn,
        cursor: Cell<POINT>,
        /// Fiziksel hareketin başladığı nokta; küçük adımlar birikir.
        anchor: Cell<Option<POINT>>,
        escape_down: Cell<bool>,
        last_escape: Cell<Option<Instant>>,
    }

    thread_local! {
        static WATCH: OnceCell<Watch> = const { OnceCell::new() };
    }

    impl Watch {
        fn fire(&self, kind: TakeoverKind) {
            if (self.armed)(kind) {
                (self.on_takeover)(kind);
            }
        }

        fn on_mouse(&self, message: u32, event: &MSLLHOOKSTRUCT) {
            // Her iki kaynağı da izle: bir sonraki fiziksel fark, ajanın
            // önceki sıçramasını içermesin.
            let previous = self.cursor.replace(event.pt);
            let synthetic = is_synthetic(
                event.flags & LLMHF_INJECTED != 0,
                event.dwExtraInfo,
                (message == WM_MOUSEMOVE).then_some((event.pt.x, event.pt.y)),
            );
            if synthetic {
                self.anchor.set(None);
                return;
            }
            let takeover = match message {
                WM_MOUSEMOVE => {
                    if !(self.armed)(TakeoverKind::Mouse) {
                        self.anchor.set(None);
                        return;
                    }
                    let anchor = self.anchor.get().unwrap_or(previous);
                    self.anchor.set(Some(anchor));
                    exceeds_deadband(
                        f64::from(event.pt.x - anchor.x),
                        f64::from(event.pt.y - anchor.y),
                    )
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => true,
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => (event.mouseData >> 16) as i16 != 0,
                _ => false,
            };
            if takeover {
                self.fire(TakeoverKind::Mouse);
            }
        }

        fn on_key(&self, event: &KBDLLHOOKSTRUCT) {
            if event.flags.0 & LLKHF_INJECTED.0 != 0 || event.dwExtraInfo == MARKER {
                return;
            }
            let pressed = event.flags.0 & LLKHF_UP.0 == 0;
            if event.vkCode == u32::from(VK_ESCAPE.0) {
                // Basılı tutulan Esc'nin tekrarı ikinci basış sayılmaz.
                let repeat = self.escape_down.replace(pressed) && pressed;
                if !pressed || repeat {
                    return;
                }
                let now = Instant::now();
                let double = self
                    .last_escape
                    .replace(Some(now))
                    .is_some_and(|last| now.duration_since(last) <= DOUBLE_ESCAPE);
                if double {
                    self.last_escape.set(None);
                    self.fire(TakeoverKind::DoubleEscape);
                    return;
                }
            }
            if pressed {
                self.fire(TakeoverKind::Key);
            }
        }
    }

    unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            WATCH.with(|w| {
                if let Some(w) = w.get() {
                    // SAFETY: WH_MOUSE_LL için lParam bir MSLLHOOKSTRUCT işaretçisidir.
                    w.on_mouse(wp.0 as u32, unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) });
                }
            });
        }
        unsafe { CallNextHookEx(None, code, wp, lp) }
    }

    unsafe extern "system" fn key_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            WATCH.with(|w| {
                if let Some(w) = w.get() {
                    // SAFETY: WH_KEYBOARD_LL için lParam bir KBDLLHOOKSTRUCT işaretçisidir.
                    w.on_key(unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) });
                }
            });
        }
        unsafe { CallNextHookEx(None, code, wp, lp) }
    }

    pub(super) fn run(armed: ArmedFn, on_takeover: TakeoverFn) {
        let mut cursor = POINT::default();
        // SAFETY: geçerli bir POINT işaretçisi.
        let _ = unsafe { GetCursorPos(&mut cursor) };
        WATCH.with(|w| {
            let _ = w.set(Watch {
                armed,
                on_takeover,
                cursor: Cell::new(cursor),
                anchor: Cell::new(None),
                escape_down: Cell::new(false),
                last_escape: Cell::new(None),
            });
        });
        // SAFETY: kancalar bu iş parçacığında kurulur ve mesaj döngüsü
        // bitince kaldırılır.
        unsafe {
            let instance = GetModuleHandleW(None).ok().map(|m| m.into());
            let mouse = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), instance, 0) {
                Ok(h) => h,
                Err(e) => {
                    tracing::warn!("fare kancası kurulamadı, devralma kapalı: {e}");
                    return;
                }
            };
            let key = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), instance, 0) {
                Ok(h) => Some(h),
                Err(e) => {
                    tracing::warn!("klavye kancası kurulamadı (yalnızca fare izlenir): {e}");
                    None
                }
            };
            tracing::info!("fiziksel devralma etkin (fare/klavye, çift Esc)");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(mouse);
            if let Some(key) = key {
                let _ = UnhookWindowsHookEx(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_jitter_is_ignored() {
        assert!(!exceeds_deadband(3.0, 4.0));
        assert!(exceeds_deadband(5.0, 5.0));
    }

    #[test]
    fn own_moves_are_not_physical() {
        assert!(is_synthetic(true, 0, None));
        assert!(is_synthetic(false, MARKER, None));
        note_synthetic_move(-40, 900);
        assert!(is_synthetic(false, 0, Some((-40, 900))));
        assert!(!is_synthetic(false, 0, Some((-40, 901))));
        // Ajanın bıraktığı noktadaki fiziksel tık/tekerlek devralmadır.
        assert!(!is_synthetic(false, 0, None));
    }

    #[test]
    fn sources_are_distinct() {
        assert_ne!(TakeoverKind::Mouse.source(), TakeoverKind::Key.source());
        assert_eq!(TakeoverKind::DoubleEscape.source(), "double-escape");
    }
}
