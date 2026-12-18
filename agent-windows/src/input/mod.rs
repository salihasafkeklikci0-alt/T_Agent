//! Girdi enjeksiyonu: tuş adı → VK eşlemesi (platform bağımsız) ve
//! Windows yürütücü.
//!
//! Tuş eşlemesi saflıkta tutulur ki Linux üzerinde de birim testiyle
//! doğrulansın (Türkçe planlayıcı çıktıları dahil).

#[cfg(windows)]
pub mod executor;

#[cfg(windows)]
pub use executor::WindowsExecutor;

/// Windows sanal tuş kodları (VK_*). Windows kütüphanesinden bağımsız
/// tutulmuştur; `executor` bunları `VIRTUAL_KEY(vk)`ye çevirir.
pub mod vk {
    pub const CONTROL: u16 = 0x11;
    pub const SHIFT: u16 = 0x10;
    pub const MENU: u16 = 0x12; // Alt
    pub const LWIN: u16 = 0x5B;
    pub const RETURN: u16 = 0x0D;
    pub const ESCAPE: u16 = 0x1B;
    pub const TAB: u16 = 0x09;
    pub const SPACE: u16 = 0x20;
    pub const BACK: u16 = 0x08;
    pub const DELETE: u16 = 0x2E;
    pub const INSERT: u16 = 0x2D;
    pub const HOME: u16 = 0x24;
    pub const END: u16 = 0x23;
    pub const PRIOR: u16 = 0x21; // Page Up
    pub const NEXT: u16 = 0x22; // Page Down
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const CAPITAL: u16 = 0x14; // Caps Lock
    pub const SNAPSHOT: u16 = 0x2C; // Print Screen
    pub const SCROLL: u16 = 0x91;
    pub const PAUSE: u16 = 0x13;
    pub const NUMLOCK: u16 = 0x90;
    pub const APPS: u16 = 0x5D; // Sağ tık menü tuşu
    pub const VOLUME_MUTE: u16 = 0xAD;
    pub const VOLUME_DOWN: u16 = 0xAE;
    pub const VOLUME_UP: u16 = 0xAF;
    pub const MEDIA_PLAY_PAUSE: u16 = 0xB3;
    pub const MEDIA_NEXT_TRACK: u16 = 0xB0;
    pub const MEDIA_PREV_TRACK: u16 = 0xB1;
    pub const F1: u16 = 0x70;
    pub const OEM_1: u16 = 0xBA; // ;:
    pub const OEM_PLUS: u16 = 0xBB; // =+
    pub const OEM_COMMA: u16 = 0xBC; // ,<
    pub const OEM_MINUS: u16 = 0xBD; // -_
    pub const OEM_PERIOD: u16 = 0xBE; // .>
    pub const OEM_2: u16 = 0xBF; // /?
    pub const OEM_3: u16 = 0xC0; // `~
    pub const OEM_4: u16 = 0xDB; // [{
    pub const OEM_5: u16 = 0xDC; // \|
    pub const OEM_6: u16 = 0xDD; // ]}
    pub const OEM_7: u16 = 0xDE; // '"
    pub const NUMPAD0: u16 = 0x60;

    /// Bir VK kodunun modifier (basılı tutulan) tuş olup olmadığı.
    pub fn is_modifier(vk: u16) -> bool {
        matches!(vk, CONTROL | SHIFT | MENU | LWIN)
    }
}

/// Tuş adını VK koduna çevirir. Kabul edilen biçimler:
/// İngilizce (`ctrl`, `enter`, `pageup`, `f5`, `a`, `1`, `;` …) ve
/// planlayıcı için Türkçe takma adlar (`giriş`, `esc`, `yukarı`, `sol` …).
///
/// Bilinmeyen tuş için `None`.
pub fn key_to_vk(key: &str) -> Option<u16> {
    let k = key.trim().to_lowercase();
    // "İ" Türkçe küçük harfi "i" + birleşik nokta (U+0307) üretir; onu at.
    let k: String = k.chars().filter(|c| *c != '\u{307}').collect();
    let k = k.as_str();
    Some(match k {
        "ctrl" | "control" | "kontrol" => vk::CONTROL,
        "shift" | "değiştir" => vk::SHIFT,
        "alt" | "option" => vk::MENU,
        "win" | "meta" | "super" | "windows" | "pencere" => vk::LWIN,
        "enter" | "return" | "ret" | "giriş" | "gonder" => vk::RETURN,
        "esc" | "escape" | "kaç" | "kac" => vk::ESCAPE,
        "tab" | "sekme" => vk::TAB,
        "space" | "boşluk" | "bosluk" => vk::SPACE,
        "backspace" | "geri" | "geri sil" => vk::BACK,
        "delete" | "del" | "sil" => vk::DELETE,
        "insert" | "ins" | "ekle" => vk::INSERT,
        "home" | "başlangıç" | "baslangic" => vk::HOME,
        "end" | "son" => vk::END,
        "pageup" | "pgup" | "yukarı sayfa" | "yukari sayfa" => vk::PRIOR,
        "pagedown" | "pgdn" | "aşağı sayfa" | "asagi sayfa" => vk::NEXT,
        "up" | "yukarı" | "yukari" => vk::UP,
        "down" | "aşağı" | "asagi" => vk::DOWN,
        "left" | "sol" => vk::LEFT,
        "right" | "sağ" | "sag" => vk::RIGHT,
        "capslock" | "caps" | "büyük harf" | "buyuk harf" => vk::CAPITAL,
        "printscreen" | "prtsc" | "print" => vk::SNAPSHOT,
        "scrolllock" | "scroll" => vk::SCROLL,
        "pause" | "break" | "duraklat" => vk::PAUSE,
        "numlock" => vk::NUMLOCK,
        "menu" | "apps" | "context" | "menü" => vk::APPS,
        "volumeup" | "volume_up" | "sesartır" | "ses artır" => vk::VOLUME_UP,
        "volumedown" | "volume_down" | "seskıs" | "ses kıs" => vk::VOLUME_DOWN,
        "volumemute" | "volume_mute" | "mute" | "sessiz" => vk::VOLUME_MUTE,
        "playpause" | "play_pause" | "mediaplaypause" | "oynat" => vk::MEDIA_PLAY_PAUSE,
        "nexttrack" | "next_track" | "medianext" => vk::MEDIA_NEXT_TRACK,
        "prevtrack" | "prev_track" | "mediaprev" => vk::MEDIA_PREV_TRACK,
        _ => {
            if let Some(rest) = k.strip_prefix("f") {
                if let Ok(n) = rest.parse::<u16>() {
                    if (1..=24).contains(&n) {
                        return Some(vk::F1 + n - 1);
                    }
                }
            }
            if let Some(rest) = k.strip_prefix("numpad") {
                if let Ok(n) = rest.parse::<u16>() {
                    if n <= 9 {
                        return Some(vk::NUMPAD0 + n);
                    }
                }
            }
            let chars: Vec<char> = k.chars().collect();
            if chars.len() == 1 {
                let c = chars[0];
                if c.is_ascii_lowercase() {
                    return Some((b'A' + c as u8 - b'a') as u16);
                }
                if c.is_ascii_digit() {
                    return Some((b'0' + c as u8 - b'0') as u16);
                }
                return match c {
                    ';' => Some(vk::OEM_1),
                    '=' => Some(vk::OEM_PLUS),
                    ',' => Some(vk::OEM_COMMA),
                    '-' => Some(vk::OEM_MINUS),
                    '.' => Some(vk::OEM_PERIOD),
                    '/' => Some(vk::OEM_2),
                    '`' => Some(vk::OEM_3),
                    '[' => Some(vk::OEM_4),
                    '\\' => Some(vk::OEM_5),
                    ']' => Some(vk::OEM_6),
                    '\'' => Some(vk::OEM_7),
                    _ => None,
                };
            }
            return None;
        }
    })
}

/// Tuş kombinasyonunu (ör. `["ctrl", "s"]`) modifier/main olarak böler.
/// Modifier'lar girilen sırayla, ana tuşlar sonra basılır.
pub fn split_combo(keys: &[String]) -> Option<(Vec<u16>, Vec<u16>)> {
    if keys.is_empty() {
        return None;
    }
    let mut modifiers = Vec::new();
    let mut mains = Vec::new();
    for key in keys {
        let vk = key_to_vk(key)?;
        if vk::is_modifier(vk) {
            modifiers.push(vk);
        } else {
            mains.push(vk);
        }
    }
    if modifiers.is_empty() && mains.is_empty() {
        return None;
    }
    Some((modifiers, mains))
}

/// Yazma sonrası kontrolün kararı.
#[derive(Debug, PartialEq, Eq)]
pub enum TypeCheck {
    /// Metin alanda görüldü.
    Confirmed,
    /// Alan okunabildi ama metin değişmedi: girdi ulaşmadı.
    NotDelivered,
    /// Odaktaki öğenin metni okunamadı; doğrulanamadı.
    Unknown,
}

/// Önce/sonra metinlerine bakarak yazmanın ulaşıp ulaşmadığına karar verir.
pub fn judge_typing(before: Option<&str>, after: Option<&str>, typed: &str) -> TypeCheck {
    let norm = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n");
    match (before, after) {
        (Some(b), Some(a)) => {
            let (b, a, t) = (norm(b), norm(a), norm(typed));
            let probe: String = t.trim().chars().take(40).collect();
            if a != b || (!probe.is_empty() && a.contains(&probe) && !b.contains(&probe)) {
                TypeCheck::Confirmed
            } else if t.trim().is_empty() {
                // Yalnızca boşluk/Enter: içerik değişmemiş olabilir ama
                // satır sonu farkları okunamayabilir.
                TypeCheck::Unknown
            } else {
                TypeCheck::NotDelivered
            }
        }
        (None, Some(a)) => {
            let probe: String = norm(typed).trim().chars().take(40).collect();
            if !probe.is_empty() && norm(a).contains(&probe) {
                TypeCheck::Confirmed
            } else {
                TypeCheck::Unknown
            }
        }
        _ => TypeCheck::Unknown,
    }
}

/// Genişletilmiş tuşlar: bu bayrak olmadan End/Home/oklar/Delete,
/// NumLock durumuna göre sayısal tuş takımı tuşu olarak yorumlanabilir.
pub fn is_extended_key(code: u16) -> bool {
    matches!(
        code,
        vk::HOME
            | vk::END
            | vk::PRIOR
            | vk::NEXT
            | vk::LEFT
            | vk::RIGHT
            | vk::UP
            | vk::DOWN
            | vk::INSERT
            | vk::DELETE
            | vk::LWIN
            | vk::APPS
            | vk::SNAPSHOT
            | vk::VOLUME_MUTE
            | vk::VOLUME_DOWN
            | vk::VOLUME_UP
            | vk::MEDIA_PLAY_PAUSE
            | vk::MEDIA_NEXT_TRACK
            | vk::MEDIA_PREV_TRACK
    )
}

/// Ajanın enjekte edip henüz bırakmadığı girdiler (tuş VK kodları ve fare
/// düğmelerinin "bırak" bayrakları). Ajan durdurulduğunda yalnızca bunlar
/// bırakılır; kullanıcının fiziksel girdilerine dokunulmaz.
#[derive(Debug, Default)]
pub struct HeldInputs {
    keys: Vec<u16>,
    buttons: Vec<u32>,
}

impl HeldInputs {
    pub fn press_key(&mut self, code: u16) {
        if !self.keys.contains(&code) {
            self.keys.push(code);
        }
    }

    /// Tuş bizim tarafımızdan basılı tutuluyorsa kaydı siler ve `true`
    /// döner; değilse (ör. durdurmada zaten bırakıldı) "bırak" gönderilmez.
    pub fn release_key(&mut self, code: u16) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| *k != code);
        self.keys.len() != before
    }

    pub fn press_button(&mut self, up_flag: u32) {
        if !self.buttons.contains(&up_flag) {
            self.buttons.push(up_flag);
        }
    }

    pub fn release_button(&mut self, up_flag: u32) -> bool {
        let before = self.buttons.len();
        self.buttons.retain(|b| *b != up_flag);
        self.buttons.len() != before
    }

    /// Basılı kalan her şeyi boşaltır: tuşlar basılış sırasının tersiyle
    /// (önce ana tuş, sonra Ctrl/Alt), ardından fare düğmeleri.
    pub fn drain(&mut self) -> (Vec<u16>, Vec<u32>) {
        let mut keys = std::mem::take(&mut self.keys);
        keys.reverse();
        (keys, std::mem::take(&mut self.buttons))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_inputs_release_only_what_the_agent_still_holds() {
        let mut held = HeldInputs::default();
        // Normal akış: bas → bırak; kayıt kalmaz, durdurmada bir şey gönderilmez.
        held.press_key(vk::CONTROL);
        assert!(held.release_key(vk::CONTROL));
        assert_eq!(held.drain(), (vec![], vec![]));

        // Ctrl+Shift basılıyken ve sol düğme inikken durduruldu.
        held.press_key(vk::CONTROL);
        held.press_key(vk::SHIFT);
        held.press_key(vk::SHIFT);
        held.press_button(0x0004);
        assert_eq!(held.drain(), (vec![vk::SHIFT, vk::CONTROL], vec![0x0004]));

        // Durdurmadan sonra yarıda kalan eylemin kendi "bırak"ı tekrar gitmez.
        assert!(!held.release_key(vk::CONTROL));
        assert!(!held.release_button(0x0004));
    }

    #[test]
    fn media_keys() {
        assert_eq!(key_to_vk("volumeup"), Some(vk::VOLUME_UP));
        assert_eq!(key_to_vk("volumedown"), Some(vk::VOLUME_DOWN));
        assert_eq!(key_to_vk("volumemute"), Some(vk::VOLUME_MUTE));
        assert_eq!(key_to_vk("playpause"), Some(vk::MEDIA_PLAY_PAUSE));
        assert!(is_extended_key(vk::VOLUME_UP));
    }

    #[test]
    fn english_aliases() {
        assert_eq!(key_to_vk("ctrl"), Some(vk::CONTROL));
        assert_eq!(key_to_vk("CONTROL"), Some(vk::CONTROL));
        assert_eq!(key_to_vk(" enter "), Some(vk::RETURN));
        assert_eq!(key_to_vk("esc"), Some(vk::ESCAPE));
        assert_eq!(key_to_vk("pageup"), Some(vk::PRIOR));
        assert_eq!(key_to_vk("f1"), Some(vk::F1));
        assert_eq!(key_to_vk("f12"), Some(vk::F1 + 11));
        assert_eq!(key_to_vk("a"), Some(b'A' as u16));
        assert_eq!(key_to_vk("z"), Some(b'Z' as u16));
        assert_eq!(key_to_vk("5"), Some(b'5' as u16));
        assert_eq!(key_to_vk(";"), Some(vk::OEM_1));
        assert_eq!(key_to_vk("numpad7"), Some(vk::NUMPAD0 + 7));
    }

    #[test]
    fn turkish_aliases() {
        assert_eq!(key_to_vk("giriş"), Some(vk::RETURN));
        assert_eq!(key_to_vk("yukarı"), Some(vk::UP));
        assert_eq!(key_to_vk("aşağı"), Some(vk::DOWN));
        assert_eq!(key_to_vk("sol"), Some(vk::LEFT));
        assert_eq!(key_to_vk("sağ"), Some(vk::RIGHT));
        assert_eq!(key_to_vk("boşluk"), Some(vk::SPACE));
        assert_eq!(key_to_vk("sil"), Some(vk::DELETE));
        // "ı" sorunsuz normalize edilir.
        assert_eq!(key_to_vk("GİRİŞ"), Some(vk::RETURN));
    }

    #[test]
    fn unknown_key_is_none() {
        assert_eq!(key_to_vk("hyper"), None);
        assert_eq!(key_to_vk(""), None);
        assert_eq!(key_to_vk("f25"), None);
        assert_eq!(key_to_vk("ab"), None);
    }

    #[test]
    fn modifier_detection() {
        assert!(vk::is_modifier(vk::CONTROL));
        assert!(vk::is_modifier(vk::SHIFT));
        assert!(vk::is_modifier(vk::MENU));
        assert!(vk::is_modifier(vk::LWIN));
        assert!(!vk::is_modifier(vk::RETURN));
    }

    #[test]
    fn combo_split() {
        let keys: Vec<String> = ["ctrl", "shift", "t"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (mods, mains) = split_combo(&keys).expect("böl");
        assert_eq!(mods, vec![vk::CONTROL, vk::SHIFT]);
        assert_eq!(mains, vec![b'T' as u16]);

        let single: Vec<String> = vec!["enter".to_string()];
        let (mods, mains) = split_combo(&single).expect("böl");
        assert!(mods.is_empty());
        assert_eq!(mains, vec![vk::RETURN]);

        assert!(split_combo(&[]).is_none());
    }

    #[test]
    fn typing_judgement() {
        // Not Defteri'nde metin değişmedi → ulaşmadı (canlı test T1/T8).
        assert_eq!(
            judge_typing(Some("eski"), Some("eski"), "Merhaba"),
            TypeCheck::NotDelivered
        );
        assert_eq!(
            judge_typing(Some(""), Some("Merhaba"), "Merhaba"),
            TypeCheck::Confirmed
        );
        assert_eq!(
            judge_typing(Some("a\r\nb"), Some("a\r\nb Tamam"), " Tamam"),
            TypeCheck::Confirmed
        );
        // Odak metin alanı değil (sekme, düğme) → bilinmiyor, ama yalan "ok" da yok.
        assert_eq!(judge_typing(None, None, "x"), TypeCheck::Unknown);
        assert_eq!(
            judge_typing(None, Some("Merhaba dünya"), "Merhaba"),
            TypeCheck::Confirmed
        );
        // Yalnızca Enter: satır sonu okunamayabilir → bilinmiyor.
        assert_eq!(judge_typing(Some("a"), Some("a"), "\n"), TypeCheck::Unknown);
    }

    #[test]
    fn navigation_keys_are_extended() {
        assert!(is_extended_key(vk::END));
        assert!(is_extended_key(vk::HOME));
        assert!(is_extended_key(vk::LEFT));
        assert!(is_extended_key(vk::DELETE));
        assert!(!is_extended_key(vk::RETURN));
        assert!(!is_extended_key(b'A' as u16));
    }
}
