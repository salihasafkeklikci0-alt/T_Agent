//! UI Automation eleman ağacı ayrıştırıcısı.
//!
//! Gözlem (observe) turu: kök elementten itibaren ağaç yürücüsüyle derinlik
//! sınırlı gezinme → [`ScreenElement`] listesi. Üretilen metin KVKK için
//! [`mask_text`](agent_core::redaction::mask_text) ile maskelenir; elemanlar
//! yalnızca JSON yükü olarak planlayıcıya gider (prompt injection savunması).

use std::collections::HashMap;
use std::sync::Arc;

use agent_core::error::{AgentError, Result};
use agent_core::redaction::mask_text;
use agent_core::screen_parser::ScreenParser;
use agent_core::types::{BBox, CapturedFrame, ElementRole, ScreenElement, ScreenParseResult};
use uiautomation::core::{UICacheRequest, UITreeWalker};
use uiautomation::types::{ControlType, Handle, UIProperty};
use uiautomation::{UIAutomation, UIElement};

/// Maksimum ağaç derinliği.
const MAX_DEPTH: usize = 12;
/// Maksimum eleman sayısı.
const MAX_ELEMENTS: usize = 200;
/// Tek bir düğümde kardeş sınırı (aşırı geniş ağaçlarda koruma).
const MAX_SIBLINGS: usize = 300;
/// Metin dökümü için üst sınır (karakter).
const MAX_TEXT: usize = 4_000;
/// Metin dökümü için eleman başına üst sınır.
const MAX_CAPTION: usize = 160;

/// Fabrika.
pub fn create() -> Arc<dyn ScreenParser> {
    Arc::new(UiAParser::new())
}

/// UI Automation tabanlı [`ScreenParser`].
pub struct UiAParser {
    max_depth: usize,
    max_elements: usize,
}

impl UiAParser {
    pub fn new() -> Self {
        Self {
            max_depth: MAX_DEPTH,
            max_elements: MAX_ELEMENTS,
        }
    }
}

impl Default for UiAParser {
    fn default() -> Self {
        Self::new()
    }
}

/// Karakterleri temizle: kontrol karakterleri boşlukla değiştirilir.
fn sanitize(input: &str) -> String {
    // Kontrol karakterlerini boşluğa çevir, ardışık boşlukları tek boşluğa indir.
    let cleaned: String = input
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > MAX_CAPTION {
        let head: String = collapsed.chars().take(MAX_CAPTION).collect();
        format!("{head}…")
    } else {
        collapsed
    }
}

/// UIA kontrol türünü paylaşılan role'a çevirir.
fn map_control_type(ct: ControlType, class_name: &str) -> ElementRole {
    match ct {
        ControlType::Button | ControlType::SplitButton => ElementRole::Button,
        ControlType::Edit => ElementRole::Edit,
        ControlType::Text | ControlType::HeaderItem | ControlType::Separator => ElementRole::Text,
        ControlType::Hyperlink => ElementRole::Hyperlink,
        ControlType::CheckBox => ElementRole::Checkbox,
        ControlType::RadioButton => ElementRole::RadioButton,
        ControlType::ComboBox => ElementRole::ComboBox,
        ControlType::ListItem | ControlType::Thumb => ElementRole::ListItem,
        ControlType::List => ElementRole::List,
        ControlType::MenuItem | ControlType::MenuBar | ControlType::AppBar => ElementRole::MenuItem,
        ControlType::Menu => ElementRole::Menu,
        ControlType::Tab => ElementRole::Tab,
        ControlType::TabItem => ElementRole::TabItem,
        ControlType::Tree => ElementRole::Tree,
        ControlType::TreeItem => ElementRole::TreeItem,
        ControlType::Window => {
            // Sistem diyalog penceresi (#32770) → Dialog rolü.
            if class_name == "#32770" {
                ElementRole::Dialog
            } else {
                ElementRole::Window
            }
        }
        ControlType::Pane => ElementRole::Pane,
        ControlType::ProgressBar => ElementRole::ProgressBar,
        ControlType::Slider | ControlType::Spinner | ControlType::Calendar => ElementRole::Slider,
        ControlType::ScrollBar => ElementRole::ScrollBar,
        ControlType::StatusBar => ElementRole::StatusBar,
        ControlType::ToolBar => ElementRole::ToolBar,
        ControlType::ToolTip => ElementRole::ToolTip,
        ControlType::Image => ElementRole::Image,
        ControlType::Header => ElementRole::Header,
        ControlType::DataGrid | ControlType::Table => ElementRole::DataGrid,
        ControlType::DataItem => ElementRole::DataItem,
        ControlType::Document => ElementRole::Document,
        ControlType::Group => ElementRole::Group,
        ControlType::TitleBar => ElementRole::TitleBar,
        _ => ElementRole::Unknown,
    }
}

/// Değeri okunacak roller (metin kutusu, belge, açılır kutu).
fn has_readable_value(role: ElementRole) -> bool {
    matches!(
        role,
        ElementRole::Edit | ElementRole::Document | ElementRole::ComboBox
    )
}

/// Öğenin metin içeriğini okur: önce `ValuePattern`, olmazsa `TextPattern`
/// belge aralığı. Okunamazsa `None` (öğe metin tutmuyor veya desen yok).
///
/// Sonuç doğrulaması için kullanılır: Not Defteri'ne yazılan metin, form
/// alanındaki değer vb. Modele gitmeden önce maskelenir.
pub fn read_element_text(el: &UIElement, max_chars: i32) -> Option<String> {
    if let Ok(vp) = el.get_pattern::<uiautomation::patterns::UIValuePattern>() {
        if let Ok(v) = vp.get_value() {
            return Some(v);
        }
    }
    if let Ok(tp) = el.get_pattern::<uiautomation::patterns::UITextPattern>() {
        if let Ok(range) = tp.get_document_range() {
            if let Ok(t) = range.get_text(max_chars) {
                return Some(t);
            }
        }
    }
    None
}

/// Klavye odağındaki öğenin özeti (yazma doğrulaması için). COM nesnesi
/// tutmaz; `await` noktaları arasında güvenle taşınabilir.
#[derive(Debug, Clone)]
pub struct FocusInfo {
    /// İnsan-okur rol + ad, ör. `Edit "Metin düzenleyici"`.
    pub label: String,
    /// Metin içeriği (okunabiliyorsa).
    pub text: Option<String>,
    pub is_password: bool,
}

fn automation() -> Option<UIAutomation> {
    UIAutomation::new()
        .or_else(|_| UIAutomation::new_direct())
        .map_err(|e| tracing::warn!("UIAutomation başlatılamadı: {e}"))
        .ok()
}

/// Odaktaki öğeyi ve (varsa) metnini okur.
pub fn focused_info() -> Option<FocusInfo> {
    let el = automation()?.get_focused_element().ok()?;
    let ct = el.get_control_type().unwrap_or(ControlType::Custom);
    let name = sanitize(&el.get_name().unwrap_or_default());
    let short: String = name.chars().take(40).collect();
    let is_password = el.is_password().unwrap_or(false);
    let text = if is_password {
        None
    } else {
        read_element_text(&el, 100_000)
    };
    Some(FocusInfo {
        label: format!("{ct:?} \"{short}\""),
        text,
        is_password,
    })
}

/// Odaktaki (parola olmayan, yazılabilir) öğeye `ValuePattern.SetValue` ile
/// değer atar ve sonra okunan metni döndürür. Desteklenmiyorsa `None`.
pub fn set_focused_value(value: &str) -> Option<String> {
    let el = automation()?.get_focused_element().ok()?;
    if el.is_password().unwrap_or(true) {
        return None;
    }
    let vp = el
        .get_pattern::<uiautomation::patterns::UIValuePattern>()
        .ok()?;
    if vp.is_readonly().unwrap_or(true) {
        return None;
    }
    vp.set_value(value).ok()?;
    read_element_text(&el, 100_000)
}

/// Bir sürecin (`Notepad`, `CalculatorApp`, `msedge` …) üst düzey
/// pencerelerindeki öğe adlarını ve metin değerlerini toplar. Değerlendirme
/// (TR-WinBench) doğrulayıcıları için; **maskelenmez** ve modele gitmez.
/// Pencere yoksa boş liste döner.
pub fn process_texts(process: &str) -> Result<Vec<String>> {
    let automation =
        automation().ok_or_else(|| AgentError::Parse("UIAutomation başlatılamadı".into()))?;
    let root = automation
        .get_root_element()
        .map_err(|e| AgentError::Parse(format!("kök eleman: {e}")))?;
    let walker = automation
        .create_tree_walker()
        .map_err(|e| AgentError::Parse(format!("ağaç yürücüsü: {e}")))?;
    let want = process.to_lowercase().trim_end_matches(".exe").to_string();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut out = Vec::new();

    let mut top = walker.get_first_child(&root).ok();
    while let Some(win) = top {
        let pid = win.get_process_id().unwrap_or(0);
        let name = names
            .entry(pid)
            .or_insert_with(|| process_name(pid).to_lowercase())
            .clone();
        if name == want {
            let mut stack = vec![(win.clone(), 0usize)];
            while let Some((el, depth)) = stack.pop() {
                if out.len() >= 2_000 {
                    break;
                }
                if let Ok(n) = el.get_name() {
                    let n = n.trim().to_string();
                    if !n.is_empty() {
                        out.push(n);
                    }
                }
                let ct = el.get_control_type().unwrap_or(ControlType::Custom);
                if matches!(
                    ct,
                    ControlType::Edit | ControlType::Document | ControlType::ComboBox
                ) && !el.is_password().unwrap_or(false)
                {
                    if let Some(t) = read_element_text(&el, 100_000) {
                        if !t.trim().is_empty() {
                            out.push(t);
                        }
                    }
                }
                if depth < 25 {
                    if let Ok(first) = walker.get_first_child(&el) {
                        let mut cur = first;
                        let mut n = 0;
                        loop {
                            stack.push((cur.clone(), depth + 1));
                            n += 1;
                            if n >= MAX_SIBLINGS {
                                break;
                            }
                            match walker.get_next_sibling(&cur) {
                                Ok(next) => cur = next,
                                Err(_) => break,
                            }
                        }
                    }
                }
            }
        }
        top = walker.get_next_sibling(&win).ok();
    }
    Ok(out)
}

/// Sürecin (uygulamanın) dosya adı; alınamazsa boş dize.
#[cfg(windows)]
fn process_name(pid: u32) -> String {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return String::new();
    }
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            Err(_) => return String::new(),
        };
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let queried = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        if queried.is_err() || size == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

#[cfg(not(windows))]
fn process_name(_pid: u32) -> String {
    String::new()
}

impl UiAParser {
    /// Tek bir UIA elemanını [`ScreenElement`]e çevirir; alınmayacaksa `None`.
    fn element_of(
        &self,
        el: &UIElement,
        props: Props,
        counter: &mut u32,
        apps: &mut HashMap<u32, String>,
    ) -> Option<(ScreenElement, String)> {
        let Props {
            ct,
            offscreen,
            is_control,
            rect,
            name,
            class_name,
            automation_id,
            is_password,
            pid,
            ..
        } = props;
        // Gizli/çevrimdışı öğeler ve denetim dışı metin yaprakları elenir.
        if offscreen {
            return None;
        }
        if !is_control && !matches!(ct, ControlType::Text | ControlType::Document) {
            return None;
        }
        let (left, top, w, h) = rect?;
        if w <= 0 || h <= 0 {
            return None;
        }
        let name = sanitize(&name);
        let role = map_control_type(ct, &class_name);
        let confidence = if name.is_empty() { 0.55 } else { 0.95 };
        // Metin kutusu/belge içeriği: modelin ve doğrulayıcının sonucu
        // görebilmesi için (parola alanları hiç okunmaz).
        let text = if !is_password && has_readable_value(role) {
            read_element_text(el, 2_000)
                .map(|t| mask_text(&t))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let element = ScreenElement {
            id: format!("el-{}", *counter),
            bbox: BBox::new(left as f64, top as f64, w as f64, h as f64),
            role,
            caption: mask_text(&name),
            confidence,
            text,
            is_password,
            automation_id,
            class_name,
            // Süreç adı süreç başına bir kez sorgulanır (OpenProcess pahalı).
            app: apps.entry(pid).or_insert_with(|| process_name(pid)).clone(),
        };
        *counter = counter.saturating_add(1);
        Some((element, name))
    }
}

/// Ön plandaki pencere (kullanıcının baktığı uygulama).
fn foreground_window() -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        None
    } else {
        Some(hwnd.0 as isize)
    }
}

/// Ön plandaki pencerenin süreç adı (küçük harf, uzantısız). Mağaza
/// uygulamalarında (Hesap Makinesi …) üst pencere `ApplicationFrameHost`'a
/// aittir; asıl uygulama onun çocuk penceresindedir.
pub fn foreground_process_name() -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let name = process_name(pid);
        if !name.eq_ignore_ascii_case("ApplicationFrameHost") {
            return (!name.is_empty()).then(|| name.to_lowercase());
        }
        let mut child = FindWindowExW(Some(hwnd), None, PCWSTR::null(), PCWSTR::null()).ok();
        while let Some(c) = child.filter(|c| !c.is_invalid()) {
            let mut cpid = 0u32;
            GetWindowThreadProcessId(c, Some(&mut cpid));
            if cpid != 0 && cpid != pid {
                let n = process_name(cpid);
                if !n.is_empty() {
                    return Some(n.to_lowercase());
                }
            }
            child = FindWindowExW(Some(hwnd), Some(c), PCWSTR::null(), PCWSTR::null()).ok();
        }
        Some(name.to_lowercase())
    }
}

/// Ayrıştırmada okunan öğe özellikleri. UIA önbelleğiyle (CacheRequest)
/// hepsi gezinme çağrısıyla birlikte tek süreçler arası turda gelir; öğe
/// başına ~10 ayrı COM çağrısı yerine bir. Önbellek yoksa canlı okunur.
struct Props {
    ct: ControlType,
    offscreen: bool,
    is_control: bool,
    rect: Option<(i32, i32, i32, i32)>,
    name: String,
    class_name: String,
    automation_id: String,
    is_password: bool,
    pid: u32,
    hwnd: Option<isize>,
}

/// Önbelleğe alınacak özellikler ([`Props`] alanları).
const CACHED_PROPERTIES: [UIProperty; 10] = [
    UIProperty::ControlType,
    UIProperty::IsOffscreen,
    UIProperty::IsControlElement,
    UIProperty::BoundingRectangle,
    UIProperty::Name,
    UIProperty::ClassName,
    UIProperty::AutomationId,
    UIProperty::IsPassword,
    UIProperty::ProcessId,
    UIProperty::NativeWindowHandle,
];

fn cache_request(automation: &UIAutomation) -> Option<UICacheRequest> {
    let req = automation.create_cache_request().ok()?;
    for p in CACHED_PROPERTIES {
        req.add_property(p).ok()?;
    }
    Some(req)
}

fn rect_of(r: uiautomation::types::Rect) -> (i32, i32, i32, i32) {
    (r.get_left(), r.get_top(), r.get_width(), r.get_height())
}

impl Props {
    fn read(el: &UIElement) -> Self {
        match el.get_cached_control_type() {
            Ok(ct) => Self::cached(el, ct),
            Err(_) => Self::live(el),
        }
    }

    fn cached(el: &UIElement, ct: ControlType) -> Self {
        let flag = |p: UIProperty| {
            el.get_cached_property_value(p)
                .ok()
                .and_then(|v| TryInto::<bool>::try_into(v).ok())
                .unwrap_or(false)
        };
        Self {
            ct,
            offscreen: flag(UIProperty::IsOffscreen),
            is_control: flag(UIProperty::IsControlElement),
            rect: el.get_cached_bounding_rectangle().ok().map(rect_of),
            name: el.get_cached_name().unwrap_or_default(),
            class_name: el.get_cached_classname().unwrap_or_default(),
            automation_id: el.get_cached_automation_id().unwrap_or_default(),
            is_password: flag(UIProperty::IsPassword),
            pid: el.get_cached_process_id().unwrap_or(0) as u32,
            hwnd: el.get_cached_native_window_handle().ok().map(Into::into),
        }
    }

    fn live(el: &UIElement) -> Self {
        Self {
            ct: el.get_control_type().unwrap_or(ControlType::Custom),
            offscreen: el.is_offscreen().unwrap_or(false),
            is_control: el.is_control_element().unwrap_or(false),
            rect: el.get_bounding_rectangle().ok().map(rect_of),
            name: el.get_name().unwrap_or_default(),
            class_name: el.get_classname().unwrap_or_default(),
            automation_id: el.get_automation_id().unwrap_or_default(),
            is_password: el.is_password().unwrap_or(false),
            pid: el.get_process_id().unwrap_or(0),
            hwnd: el.get_native_window_handle().ok().map(Into::into),
        }
    }
}

fn first_child(
    w: &UITreeWalker,
    el: &UIElement,
    cache: Option<&UICacheRequest>,
) -> Option<UIElement> {
    match cache {
        Some(c) => w.get_first_child_build_cache(el, c).ok(),
        None => w.get_first_child(el).ok(),
    }
}

fn next_sibling(
    w: &UITreeWalker,
    el: &UIElement,
    cache: Option<&UICacheRequest>,
) -> Option<UIElement> {
    match cache {
        Some(c) => w.get_next_sibling_build_cache(el, c).ok(),
        None => w.get_next_sibling(el).ok(),
    }
}

impl ScreenParser for UiAParser {
    fn parse(&self, frame: &CapturedFrame) -> Result<ScreenParseResult> {
        let automation = UIAutomation::new()
            .or_else(|_| UIAutomation::new_direct())
            .map_err(|e| AgentError::Parse(format!("UIAutomation başlatılamadı: {e}")))?;
        let cache = cache_request(&automation);
        let cache = cache.as_ref();
        let root = match cache {
            Some(c) => automation.get_root_element_build_cache(c),
            None => automation.get_root_element(),
        }
        .map_err(|e| AgentError::Parse(format!("kök eleman alınamadı: {e}")))?;
        let walker = automation
            .create_tree_walker()
            .map_err(|e| AgentError::Parse(format!("ağaç yürücüsü: {e}")))?;

        let own_pid = std::process::id();
        let mut apps: HashMap<u32, String> = HashMap::new();
        let mut elements = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        let mut counter: u32 = 0;

        // 1) Önce ön plandaki pencere: bütçenin çoğu kullanıcının baktığı
        //    uygulamaya gider. 2) Sonra masaüstünün geri kalanı (görev çubuğu,
        //    diğer pencereler). Ajanın kendi penceresi hiç gönderilmez.
        let fg = foreground_window();
        let mut starts: Vec<(UIElement, usize)> = Vec::new();
        if let Some(h) = fg {
            let el = match cache {
                Some(c) => automation.element_from_handle_build_cache(Handle::from(h), c),
                None => automation.element_from_handle(Handle::from(h)),
            };
            if let Ok(el) = el {
                if Props::read(&el).pid != own_pid {
                    starts.push((el, 1));
                }
            }
        }
        starts.push((root, 0));

        for (start, start_depth) in starts {
            let mut stack: Vec<(UIElement, usize)> = vec![(start, start_depth)];
            while let Some((el, depth)) = stack.pop() {
                if elements.len() >= self.max_elements {
                    break;
                }
                let props = Props::read(&el);
                if depth == 1 {
                    // Üst düzey pencere: kendi uygulamamızı ve zaten gezilen
                    // ön plan penceresini (ikinci turda) atla.
                    if props.pid == own_pid {
                        continue;
                    }
                    if start_depth == 0 && fg.is_some() && props.hwnd == fg {
                        continue;
                    }
                }
                if depth < self.max_depth {
                    // Çocukları ters sırayla yığına koy ki ilk kardeş önce işlensin.
                    let mut children = Vec::new();
                    let mut next = first_child(&walker, &el, cache);
                    while let Some(current) = next {
                        next = if children.len() + 1 >= MAX_SIBLINGS {
                            None
                        } else {
                            next_sibling(&walker, &current, cache)
                        };
                        children.push(current);
                    }
                    for child in children.into_iter().rev() {
                        stack.push((child, depth + 1));
                    }
                }
                if let Some((element, text)) = self.element_of(&el, props, &mut counter, &mut apps)
                {
                    if !text.is_empty() {
                        texts.push(text);
                    }
                    elements.push(element);
                }
            }
        }

        let mut text_dump = mask_text(&texts.join("\n"));
        if text_dump.chars().count() > MAX_TEXT {
            let head: String = text_dump.chars().take(MAX_TEXT).collect();
            text_dump = format!("{head}…");
        }

        Ok(ScreenParseResult {
            elements,
            text_dump,
            screenshot_png_b64: None,
            width: frame.width,
            height: frame.height,
            backend: "uia".to_string(),
            captured_at_ms: frame.captured_at_ms,
        })
    }

    fn backend_name(&self) -> &str {
        "uia"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_control_chars_and_truncates() {
        assert_eq!(sanitize("  Merhaba\u{7} dünya  "), "Merhaba dünya");
        let long = "a".repeat(500);
        let out = sanitize(&long);
        assert_eq!(out.chars().count(), MAX_CAPTION + 1);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn control_type_mapping() {
        assert_eq!(
            map_control_type(ControlType::Button, ""),
            ElementRole::Button
        );
        assert_eq!(map_control_type(ControlType::Edit, ""), ElementRole::Edit);
        assert_eq!(
            map_control_type(ControlType::Window, "#32770"),
            ElementRole::Dialog
        );
        assert_eq!(
            map_control_type(ControlType::Window, "Notepad"),
            ElementRole::Window
        );
        assert_eq!(
            map_control_type(ControlType::DataGrid, ""),
            ElementRole::DataGrid
        );
        assert_eq!(
            map_control_type(ControlType::Custom, ""),
            ElementRole::Unknown
        );
    }
}
