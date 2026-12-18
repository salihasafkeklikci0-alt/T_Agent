//! Windows girdi yürütücü.
//!
//! Sıralı savunma:
//! 1. Kill switch (`set_kill_switch`) her eylemin başında ve adımlar arasında
//!    kontrol edilir.
//! 2. **Parola alanı ikinci kontrolü**: yazmadan hemen önce odaklanan UIA
//!    elemanı `is_password` ise yazma engellenir (runtime'daki risk katmanına
//!    ek bir savunma hattı).
//! 3. Enjeksiyon: fare düğmelerinde feature `uwp-injector` açıksa UWP
//!    `InputInjector` denenir; kullanılamazsa `SendInput`'a düşülür. Klavye
//!    olayları **önce `SendInput`** ile (tarama kodu + genişletilmiş tuş
//!    bayrağıyla) gönderilir; UWP yalnızca yedektir. Metin yazma (Unicode) ve
//!    tekerlek her zaman `SendInput` ile yapılır.
//! 4. Yazma güvenilirliği: tıklamadan sonra gelen yazmada hedef pencere ön
//!    plana alınır; yazmadan önce ve sonra odaktaki öğenin metni okunur.
//!    Metin alana ulaşmadıysa eylem **başarısız** döner (sessiz "ok" yok).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent_core::action_executor::ActionExecutor;
use agent_core::error::{AgentError, Result};
use agent_core::overlay_renderer::{CursorStyle, OverlayRenderer};
use agent_core::types::{Action, ActionOutcome, MouseButton};

use super::{is_extended_key, judge_typing, split_combo, vk, HeldInputs, TypeCheck};
use crate::uia;

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, SetCursorPos, SetForegroundWindow,
    WindowFromPoint, GA_ROOT,
};

#[cfg(feature = "uwp-injector")]
use windows::UI::Input::Preview::Injection::{
    InjectedInputKeyOptions, InjectedInputKeyboardInfo, InjectedInputMouseInfo,
    InjectedInputMouseOptions, InputInjector,
};
#[cfg(feature = "uwp-injector")]
use windows_collections::IIterable;

/// İmleç yolculuğu: mesafeye göre 90–220 ms, ~60 Hz örnek, ease-out
/// (DeskDive `travel`). Süre overlay ile aynıdır; yapay zekâ imleci ve
/// gerçek imleç birlikte varır.
pub const TRAVEL_MIN_MS: f64 = 90.0;
pub const TRAVEL_MAX_MS: f64 = 220.0;
const TRAVEL_MS_PER_PX: f64 = 0.20;
const TRAVEL_HZ: u64 = 60;
/// Tıkla basılı tutma süresi (ms).
const CLICK_HOLD_MS: u64 = 30;
/// Çift tık aralığı (ms).
const DOUBLE_GAP_MS: u64 = 60;
/// Tekerlek birimi (WHEEL_DELTA).
const WHEEL_DELTA: i32 = 120;
/// Yazma bittikten sonra hedef uygulamanın metni işlemesi için bekleme (ms).
const TYPE_SETTLE_MS: u64 = 150;

/// Fabrika.
pub fn create(overlay: Option<Arc<dyn OverlayRenderer>>) -> Arc<dyn ActionExecutor> {
    Arc::new(WindowsExecutor::new(overlay))
}

/// Windows girdi yürütücüsü.
pub struct WindowsExecutor {
    kill: AtomicBool,
    overlay: Option<Arc<dyn OverlayRenderer>>,
    /// Son sol tıklamanın ekran noktası; ardından gelen yazma bu noktadaki
    /// pencereye gitmelidir. Klavye eylemi gelince tüketilir.
    last_click: Mutex<Option<(i32, i32)>>,
    /// Basılıp henüz bırakılmamış sentetik tuş/düğmeler. Durdurmada görev
    /// geleceği bas-bırak arasında düşürülürse bunlar takılı kalırdı.
    held: Mutex<HeldInputs>,
}

impl WindowsExecutor {
    pub fn new(overlay: Option<Arc<dyn OverlayRenderer>>) -> Self {
        Self {
            kill: AtomicBool::new(false),
            overlay,
            last_click: Mutex::new(None),
            held: Mutex::new(HeldInputs::default()),
        }
    }

    fn take_last_click(&self) -> Option<(i32, i32)> {
        self.last_click.lock().ok().and_then(|mut c| c.take())
    }

    fn set_last_click(&self, at: Option<(f64, f64)>) {
        if let Ok(mut c) = self.last_click.lock() {
            *c = at.map(|(x, y)| (x.round() as i32, y.round() as i32));
        }
    }

    fn check_kill(&self) -> Result<()> {
        if self.kill.load(Ordering::SeqCst) {
            Err(AgentError::Killed)
        } else {
            Ok(())
        }
    }

    /// İmleci hedefe yumuşak (ease-out) bir yolculukla taşır. Her örnek
    /// başlangıca göre zamanlanır; yavaş bir adım gecikme biriktirmez.
    async fn animate_to(&self, x: f64, y: f64) -> Result<()> {
        let (cx, cy) = cursor_pos()?;
        let dist = (x - cx).hypot(y - cy);
        if dist > 3.0 {
            let duration_us = (travel_ms(dist) * 1000.0) as u64;
            let steps = (duration_us * TRAVEL_HZ).div_ceil(1_000_000).max(1);
            let started = Instant::now();
            for i in 1..steps {
                self.check_kill()?;
                let deadline = started + Duration::from_micros(duration_us * i / steps);
                let now = Instant::now();
                if now > deadline {
                    continue;
                }
                tokio::time::sleep(deadline - now).await;
                let t = ease_out(i as f64 / steps as f64);
                set_cursor_pos(cx + (x - cx) * t, cy + (y - cy) * t)?;
            }
            let end = started + Duration::from_micros(duration_us);
            let now = Instant::now();
            if end > now {
                tokio::time::sleep(end - now).await;
            }
        }
        self.check_kill()?;
        set_cursor_pos(x, y)?;
        if let Some(overlay) = &self.overlay {
            let _ = overlay.move_cursor(x, y);
        }
        Ok(())
    }

    /// Bir tuşa bas-bırak.
    async fn press_vk(&self, code: u16) -> Result<()> {
        self.check_kill()?;
        self.key_event(code, false)?;
        tokio::time::sleep(Duration::from_millis(20)).await;
        // Tuş her durumda bırakılır.
        self.key_event(code, true)
    }

    /// Fare düğmesi bas/ bırak; basılı düğmeler kaydedilir. Durdurmada
    /// zaten bırakılmış bir düğme için "bırak" tekrar gönderilmez.
    fn mouse_button(&self, flags: MOUSE_EVENT_FLAGS) -> Result<()> {
        if let Some(up) = up_flag_of(flags) {
            self.inject_mouse(flags)?;
            if let Ok(mut h) = self.held.lock() {
                h.press_button(up.0);
            }
            self.release_if_killed();
            return Ok(());
        }
        let was_held = self
            .held
            .lock()
            .map(|mut h| h.release_button(flags.0))
            .unwrap_or(true);
        if was_held {
            self.inject_mouse(flags)
        } else {
            Ok(())
        }
    }

    /// Bir tuş olayı (bas/ bırak); basılı tuşlar kaydedilir. Durdurmada
    /// zaten bırakılmış bir tuş için "bırak" tekrar gönderilmez.
    fn key_event(&self, code: u16, up: bool) -> Result<()> {
        if up {
            let was_held = self
                .held
                .lock()
                .map(|mut h| h.release_key(code))
                .unwrap_or(true);
            return if was_held {
                self.inject_key(code, true)
            } else {
                Ok(())
            };
        }
        self.inject_key(code, false)?;
        if let Ok(mut h) = self.held.lock() {
            h.press_key(code);
        }
        self.release_if_killed();
        Ok(())
    }

    /// "Bas" gönderilirken durdurma geldiyse (yarış) basılanı hemen bırak.
    fn release_if_killed(&self) {
        if self.kill.load(Ordering::SeqCst) {
            self.release_held();
        }
    }

    /// Ajanın basılı tuttuğu tuş ve düğmeleri bırakır; başka girdiye dokunmaz.
    ///
    /// Durdurma fiziksel devralma kancasının (WH_*_LL) içinden de gelir;
    /// kanca geri çağırımı uzarsa Windows kancayı sessizce kaldırabilir. Bu
    /// yüzden kayıt burada boşaltılır, "bırak" olayları ayrı iş parçacığında
    /// yalnızca `SendInput` ile gönderilir (tuş durumu sisteme geneldir).
    fn release_held(&self) {
        let (keys, buttons) = match self.held.lock() {
            Ok(mut h) => h.drain(),
            Err(_) => return,
        };
        if keys.is_empty() && buttons.is_empty() {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("girdi-birak".into())
            .spawn(move || {
                for code in keys {
                    if let Err(e) = send_key(code, true) {
                        tracing::warn!("durdurmada tuş bırakılamadı (0x{code:02X}): {e}");
                    }
                }
                for up in buttons {
                    if let Err(e) = send_mouse(MOUSE_EVENT_FLAGS(up), 0) {
                        tracing::warn!("durdurmada fare düğmesi bırakılamadı: {e}");
                    }
                }
                tracing::info!("durdurmada ajanın basılı bıraktığı girdiler serbest bırakıldı");
            });
        if let Err(e) = spawned {
            tracing::warn!("girdi bırakma iş parçacığı başlatılamadı: {e}");
        }
    }

    /// Fare düğmesi olayı: UWP yolu varsa o, yoksa SendInput.
    fn inject_mouse(&self, flags: MOUSE_EVENT_FLAGS) -> Result<()> {
        #[cfg(feature = "uwp-injector")]
        {
            if let Some(res) = uwp::attempt_mouse(flags, 0) {
                return res;
            }
        }
        send_mouse(flags, 0)
    }

    /// Bir tuş olayı (bas/ bırak): önce SendInput (tarama kodlu), başarısız
    /// olursa UWP yolu.
    fn inject_key(&self, code: u16, up: bool) -> Result<()> {
        match send_key(code, up) {
            Ok(()) => Ok(()),
            Err(e) => {
                #[cfg(feature = "uwp-injector")]
                {
                    if let Some(res) = uwp::attempt_key(code, up) {
                        return res;
                    }
                }
                Err(e)
            }
        }
    }

    /// Sol tık (geri bildirim overlay'e iletilir).
    async fn click(&self, button: MouseButton) -> Result<()> {
        let (down, up, label) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, "sol"),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, "sağ"),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, "orta"),
        };
        self.check_kill()?;
        if let Some(overlay) = &self.overlay {
            let _ = overlay.set_cursor_style(CursorStyle::Clicking);
        }
        self.mouse_button(down)?;
        tokio::time::sleep(Duration::from_millis(CLICK_HOLD_MS)).await;
        // Düğme kill switch gelse bile bırakılır (takılı kalmasın).
        self.mouse_button(up)?;
        tokio::time::sleep(Duration::from_millis(80)).await;
        if let Some(overlay) = &self.overlay {
            let _ = overlay.set_cursor_style(CursorStyle::Ready);
        }
        tracing::debug!("{label} tık uygulandı");
        Ok(())
    }

    /// Yazma öncesi ikinci savunma: odak parola alanındaysa `true`.
    fn typing_blocked_by_password() -> bool {
        let automation = match uiautomation::UIAutomation::new()
            .or_else(|_| uiautomation::UIAutomation::new_direct())
        {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!("parola denetimi başlatılamadı (yazmaya izin veriliyor): {e}");
                return false;
            }
        };
        match automation.get_focused_element() {
            Ok(el) => {
                let password = el.is_password().unwrap_or(false);
                if password {
                    tracing::warn!(
                        "parola alanına yazma denemesi ikinci savunma tarafından engellendi"
                    );
                }
                password
            }
            Err(_) => false,
        }
    }
}

/// Tıklanan noktadaki üst düzey pencere ön planda değilse ön plana alır.
/// Döndürdüğü metin geçmişe yazılır (boşsa sorun yok).
fn ensure_foreground_at(x: i32, y: i32) -> Option<String> {
    unsafe {
        let target = WindowFromPoint(POINT { x, y });
        if target.is_invalid() {
            return None;
        }
        let root = GetAncestor(target, GA_ROOT);
        let fg = GetForegroundWindow();
        if root.is_invalid() || root == fg {
            return None;
        }
        if SetForegroundWindow(root).as_bool() {
            tracing::debug!("yazma öncesi tıklanan pencere ön plana alındı");
            Some("tıklanan pencere ön planda değildi, ön plana alındı".into())
        } else {
            tracing::warn!("tıklanan pencere ön plana alınamadı");
            Some("UYARI: tıklanan pencere ön planda değil ve ön plana alınamadı".into())
        }
    }
}

fn done(detail: impl Into<String>) -> ActionOutcome {
    ActionOutcome {
        success: true,
        detail: detail.into(),
    }
}

/// Bir "bas" bayrağının karşılığı olan "bırak" bayrağı; "bas" değilse `None`.
fn up_flag_of(flags: MOUSE_EVENT_FLAGS) -> Option<MOUSE_EVENT_FLAGS> {
    if flags == MOUSEEVENTF_LEFTDOWN {
        Some(MOUSEEVENTF_LEFTUP)
    } else if flags == MOUSEEVENTF_RIGHTDOWN {
        Some(MOUSEEVENTF_RIGHTUP)
    } else if flags == MOUSEEVENTF_MIDDLEDOWN {
        Some(MOUSEEVENTF_MIDDLEUP)
    } else {
        None
    }
}

fn cursor_pos() -> Result<(f64, f64)> {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) }
        .map_err(|e| AgentError::Action(format!("imleç konumu alınamadı: {e}")))?;
    Ok((pt.x as f64, pt.y as f64))
}

/// Mesafeye göre yolculuk süresi (ms).
pub fn travel_ms(dist: f64) -> f64 {
    (TRAVEL_MIN_MS + TRAVEL_MS_PER_PX * dist).clamp(TRAVEL_MIN_MS, TRAVEL_MAX_MS)
}

/// Hızlı başlayıp yumuşak duran eğri (ease-out quad).
pub fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2)
}

fn set_cursor_pos(x: f64, y: f64) -> Result<()> {
    let (px, py) = (x.round() as i32, y.round() as i32);
    // Kendi hareketimiz fiziksel devralma sayılmasın.
    crate::takeover::note_synthetic_move(px, py);
    unsafe { SetCursorPos(px, py) }
        .map_err(|e| AgentError::Action(format!("imleç taşınamadı: {e}")))?;
    Ok(())
}

/// `SendInput` ile tekli olay gönderimi.
fn send_inputs(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(AgentError::Action(format!(
            "SendInput {sent}/{} olay gönderemedi (UIPI/ekran kilidi?)",
            inputs.len()
        )));
    }
    Ok(())
}

fn send_mouse(flags: MOUSE_EVENT_FLAGS, data: u32) -> Result<()> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: crate::takeover::MARKER,
            },
        },
    };
    send_inputs(&[input])
}

fn send_key(code: u16, up: bool) -> Result<()> {
    let mut flags = if up {
        KEYEVENTF_KEYUP
    } else {
        Default::default()
    };
    if is_extended_key(code) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // Tarama kodu: bazı uygulamalar (WinUI, oyun motorları) yalnızca buna bakar.
    let scan = unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_VSC) } as u16;
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(code),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: crate::takeover::MARKER,
            },
        },
    };
    send_inputs(&[input])
}

/// Unicode karakter yaz (SendInput; UWP bu yolu desteklemez).
///
/// Her UTF-16 birimi için bas **ve bırak** olayı gönderilir; yalnızca "bas"
/// gönderilirse bazı uygulamalar (ör. tarayıcılar, Office) karakteri
/// almaz veya tuşu basılı sanar.
fn type_char(c: char) -> Result<()> {
    let mut buf = [0u16; 2];
    let units = c.encode_utf16(&mut buf);
    let unicode_input = |unit: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: if up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: crate::takeover::MARKER,
            },
        },
    };
    let mut inputs = Vec::with_capacity(units.len() * 2);
    for unit in units.iter() {
        inputs.push(unicode_input(*unit, false));
    }
    for unit in units.iter() {
        inputs.push(unicode_input(*unit, true));
    }
    send_inputs(&inputs)
}

fn wheel(data: i32, horizontal: bool) -> Result<()> {
    let flags = if horizontal {
        MOUSEEVENTF_HWHEEL
    } else {
        MOUSEEVENTF_WHEEL
    };
    send_mouse(flags, data as u32)
}

/// UWP `InputInjector` yolu (feature `uwp-injector`).
///
/// Injector COM apartmanı nedeniyle iş parçacığı yerelinde saklanır; ilk
/// deneme başarısız olursa o iş parçacığında kalıcı olarak SendInput'a düşülür.
#[cfg(feature = "uwp-injector")]
mod uwp {
    use super::*;

    thread_local! {
        static INJECTOR: std::cell::RefCell<Option<InputInjector>> =
            const { std::cell::RefCell::new(None) };
        static TRIED: AtomicBool = const { AtomicBool::new(false) };
    }

    /// Injector hazır ise `f` ile çalışır; UWP kullanılamıyorsa `None`.
    fn with_injector<F>(f: F) -> Option<Result<()>>
    where
        F: FnOnce(&InputInjector) -> Option<Result<()>>,
    {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        // COM apartmanı (yoksa eklenir; mevcut model değiştirilmez).
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        INJECTOR.with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() && !TRIED.with(|t| t.swap(true, Ordering::SeqCst)) {
                match InputInjector::TryCreate() {
                    Ok(injector) => *slot = Some(injector),
                    Err(e) => {
                        tracing::debug!("InputInjector kullanılamıyor, SendInput'a düşülüyor: {e}")
                    }
                }
            }
            let injector = slot.as_ref()?;
            f(injector)
        })
    }

    /// Fare düğmesi olayı dener (`None` → SendInput'a düş).
    pub fn attempt_mouse(flags: MOUSE_EVENT_FLAGS, data: u32) -> Option<Result<()>> {
        with_injector(|injector| {
            let info: InjectedInputMouseInfo = match InjectedInputMouseInfo::new() {
                Ok(info) => info,
                Err(_) => return None,
            };
            info.SetMouseOptions(InjectedInputMouseOptions(flags.0))
                .ok()?;
            if data != 0 {
                info.SetMouseData(data).ok()?;
            }
            // COM arayüzü için `Type::Default = Option<Self>`, bu yüzden
            // tek elemanlı bir `Option` vektörü ile IIterable oluşturulur.
            let items: IIterable<InjectedInputMouseInfo> = vec![Some(info)].into();
            match injector.InjectMouseInput(&items) {
                Ok(()) => Some(Ok(())),
                Err(e) => {
                    tracing::debug!("InjectMouseInput başarısız, SendInput'a düşülüyor: {e}");
                    None
                }
            }
        })
    }

    /// Tuş olayı dener (`None` → SendInput'a düş).
    pub fn attempt_key(code: u16, up: bool) -> Option<Result<()>> {
        with_injector(|injector| {
            let info = match InjectedInputKeyboardInfo::new() {
                Ok(info) => info,
                Err(_) => return None,
            };
            info.SetVirtualKey(code).ok()?;
            let options = if up {
                InjectedInputKeyOptions::KeyUp
            } else {
                InjectedInputKeyOptions(0)
            };
            info.SetKeyOptions(options).ok()?;
            // COM arayüzü için `Type::Default = Option<Self>`, bu yüzden
            // tek elemanlı bir `Option` vektörü ile IIterable oluşturulur.
            let items: IIterable<InjectedInputKeyboardInfo> = vec![Some(info)].into();
            match injector.InjectKeyboardInput(&items) {
                Ok(()) => Some(Ok(())),
                Err(e) => {
                    tracing::debug!("InjectKeyboardInput başarısız, SendInput'a düşülüyor: {e}");
                    None
                }
            }
        })
    }
}

#[async_trait::async_trait]
impl ActionExecutor for WindowsExecutor {
    fn foreground_app(&self) -> Option<String> {
        uia::foreground_process_name()
    }

    async fn execute(&self, action: &Action) -> Result<ActionOutcome> {
        self.check_kill()?;
        match action {
            Action::Wait { ms } => {
                let capped = (*ms).min(30_000);
                tokio::time::sleep(Duration::from_millis(capped)).await;
                Ok(done(format!("{capped} ms bekledi")))
            }
            Action::Done { summary } => Ok(done(summary.clone())),
            Action::OpenApp { app } => {
                // Hedef her zaman izin listesinden gelir; model yol/komut veremez.
                let Some(target) = agent_core::apps::resolve(app) else {
                    return Ok(ActionOutcome {
                        success: false,
                        detail: format!(
                            "'{app}' izin listesinde yok; bilinen anahtarlar: {}. \
                             Başlat menüsünden açmayı deneyin.",
                            agent_core::apps::known_keys()
                        ),
                    });
                };
                shell_open(&target.target)?;
                // Pencerenin açılıp öne gelmesi için kısa bekleme.
                tokio::time::sleep(Duration::from_millis(1200)).await;
                self.set_last_click(None);
                Ok(done(format!("{} açıldı", target.label)))
            }
            Action::Fail { reason } => Ok(ActionOutcome {
                success: false,
                detail: reason.clone(),
            }),
            Action::MoveMouse { x, y } => {
                self.animate_to(*x, *y).await?;
                Ok(done(format!("imleç ({x:.0}, {y:.0}) konumuna taşındı")))
            }
            Action::Click { x, y, button, .. } => {
                self.animate_to(*x, *y).await?;
                self.click(*button).await?;
                self.set_last_click(matches!(button, MouseButton::Left).then_some((*x, *y)));
                let label = match button {
                    MouseButton::Left => "sol",
                    MouseButton::Right => "sağ",
                    MouseButton::Middle => "orta",
                };
                Ok(done(format!("({x:.0}, {y:.0}) konumuna {label} tıklandı")))
            }
            Action::DoubleClick { x, y, .. } => {
                self.animate_to(*x, *y).await?;
                self.click(MouseButton::Left).await?;
                tokio::time::sleep(Duration::from_millis(DOUBLE_GAP_MS)).await;
                self.click(MouseButton::Left).await?;
                self.set_last_click(Some((*x, *y)));
                Ok(done(format!("({x:.0}, {y:.0}) konumuna çift tıklandı")))
            }
            Action::RightClick { x, y } => {
                self.animate_to(*x, *y).await?;
                self.click(MouseButton::Right).await?;
                self.set_last_click(None);
                Ok(done(format!("({x:.0}, {y:.0}) konumuna sağ tıklandı")))
            }
            Action::TypeText { text, .. } => {
                let mut notes: Vec<String> = Vec::new();
                // Tıklamanın hemen ardından yazılıyorsa, tıklanan pencere ön
                // planda olmalı (aksi halde tuşlar başka pencereye gider).
                if let Some((cx, cy)) = self.take_last_click() {
                    if let Some(n) = ensure_foreground_at(cx, cy) {
                        notes.push(n);
                        tokio::time::sleep(Duration::from_millis(120)).await;
                    }
                }

                let focus_before = uia::focused_info();
                if focus_before.as_ref().is_some_and(|f| f.is_password) {
                    tracing::warn!(
                        "parola alanına yazma denemesi ikinci savunma tarafından engellendi"
                    );
                    return Err(AgentError::Action(
                        "odak parola alanında; yazma ikinci savunma tarafından engellendi".into(),
                    ));
                }

                let mut count = 0usize;
                for c in text.chars() {
                    self.check_kill()?;
                    match c {
                        '\n' | '\r' => self.press_vk(vk::RETURN).await?,
                        '\t' => self.press_vk(vk::TAB).await?,
                        _ => type_char(c)?,
                    }
                    count += 1;
                    if count % 25 == 0 {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                }

                // --- yazma doğrulaması ---
                tokio::time::sleep(Duration::from_millis(TYPE_SETTLE_MS)).await;
                let focus_after = uia::focused_info();
                let label = focus_after
                    .as_ref()
                    .or(focus_before.as_ref())
                    .map(|f| f.label.clone())
                    .unwrap_or_else(|| "bilinmeyen öğe".into());
                let before_text = focus_before.as_ref().and_then(|f| f.text.as_deref());
                let after_text = focus_after.as_ref().and_then(|f| f.text.as_deref());
                let mut check = judge_typing(before_text, after_text, text);

                // Yedek yol: alan boştu ve SendInput metni ulaştıramadıysa
                // ValuePattern ile değer atanır (yalnızca boş alanda; içerik ezilmez).
                if check == TypeCheck::NotDelivered && before_text.is_some_and(|b| b.is_empty()) {
                    let now = uia::set_focused_value(text);
                    if judge_typing(Some(""), now.as_deref(), text) == TypeCheck::Confirmed {
                        notes.push(
                            "tuş vuruşları ulaşmadı; metin UI Automation ile alana yazıldı".into(),
                        );
                        check = TypeCheck::Confirmed;
                    }
                }

                let extra = if notes.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", notes.join("; "))
                };
                match check {
                    TypeCheck::Confirmed => Ok(done(format!(
                        "{count} karakter yazıldı ve {label} içinde görüldü{extra}"
                    ))),
                    TypeCheck::NotDelivered => Ok(ActionOutcome {
                        success: false,
                        detail: format!(
                            "{count} karakter gönderildi ama odaktaki {label} metni DEĞİŞMEDİ; \
metin alana ulaşmadı. Önce metin alanının içine tıkla (yönetici olarak çalışan \
uygulamalara da yazılamaz){extra}"
                        ),
                    }),
                    TypeCheck::Unknown => Ok(done(format!(
                        "{count} karakter gönderildi; UYARI: odaktaki öğe ({label}) metin \
içeriği okunamadığı için ulaştığı doğrulanamadı, ekrandan kontrol et{extra}"
                    ))),
                }
            }
            Action::PressKeys { keys } => {
                if let Some((cx, cy)) = self.take_last_click() {
                    // "win" gibi kısayollar pencere değiştirir; yalnızca ana
                    // tuş içeren basımlarda tıklanan pencereye odaklan.
                    let only_win = keys
                        .iter()
                        .all(|k| matches!(super::key_to_vk(k), Some(vk::LWIN)));
                    if !only_win {
                        let _ = ensure_foreground_at(cx, cy);
                    }
                }
                if Self::typing_blocked_by_password() {
                    return Err(AgentError::Action(
                        "odak parola alanında; tuş basımı ikinci savunma tarafından engellendi"
                            .into(),
                    ));
                }
                let (modifiers, mains) = split_combo(keys).ok_or_else(|| {
                    AgentError::Action(format!("geçersiz tuş kombinasyonu: {}", keys.join("+")))
                })?;
                // Hata veya kill switch olsa bile basılan modifier'lar MUTLAKA
                // bırakılır; aksi halde Ctrl/Alt/Win takılı kalır.
                let mut pressed: Vec<u16> = Vec::new();
                let result: Result<()> = async {
                    for m in &modifiers {
                        self.check_kill()?;
                        self.key_event(*m, false)?;
                        pressed.push(*m);
                        tokio::time::sleep(Duration::from_millis(15)).await;
                    }
                    for k in &mains {
                        self.check_kill()?;
                        self.key_event(*k, false)?;
                        tokio::time::sleep(Duration::from_millis(25)).await;
                        self.key_event(*k, true)?;
                        tokio::time::sleep(Duration::from_millis(15)).await;
                    }
                    Ok(())
                }
                .await;
                for m in pressed.iter().rev() {
                    let _ = self.key_event(*m, true);
                }
                // Yalnız "win" basıldıysa (Başlat menüsü) menünün açılmasını bekle.
                if result.is_ok() && mains.is_empty() {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                result?;
                Ok(done(format!("tuşlar: {}", keys.join("+"))))
            }
            Action::Scroll { x, y, dx, dy } => {
                self.animate_to(*x, *y).await?;
                // Planlayıcı sözleşmesi: dy > 0 aşağı kaydırır. Windows'ta
                // pozitif WHEEL değeri yukarı kaydırdığı için işaret çevrilir.
                if *dy != 0 {
                    wheel(dy.saturating_mul(-WHEEL_DELTA), false)?;
                }
                if *dx != 0 {
                    wheel(dx.saturating_mul(WHEEL_DELTA), true)?;
                }
                Ok(done(format!("kaydırıldı (dx={dx}, dy={dy})")))
            }
        }
    }

    fn set_kill_switch(&self, active: bool) {
        self.kill.store(active, Ordering::SeqCst);
        if active {
            tracing::warn!("kill switch etkin — girdi enjeksiyonu kapatıldı");
            // Görev geleceği bas-bırak arasında düşürülür; ajanın bastığı ve
            // hâlâ basılı olan girdiler burada bırakılır.
            self.release_held();
        }
    }

    fn notify_move(&self, x: f64, y: f64) {
        if let Some(overlay) = &self.overlay {
            let _ = overlay.move_cursor(x, y);
        }
    }
}

/// İzin listesindeki hedefi `ShellExecuteW` ile açar.
fn shell_open(target: &str) -> Result<()> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file = HSTRING::from(target);
    // SAFETY: tüm dize işaretçileri çağrı boyunca geçerli; pencere tutamacı yok.
    let rc = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    // Belgelere göre 32'den büyük değer başarıdır.
    let code = rc.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(AgentError::Action(format!(
            "{target} açılamadı (ShellExecute kodu {code})"
        )))
    }
}
