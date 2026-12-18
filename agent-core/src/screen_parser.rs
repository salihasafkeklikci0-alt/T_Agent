//! Ekran yakalama ve ayrıştırma trait'leri.
//!
//! Akış: `ScreenCapture::capture()` → `CapturedFrame` → `ScreenParser::parse()`
//! → [`ScreenParseResult`](crate::types::ScreenParseResult).
//!
//! Arka uçlar (agent-windows içinde):
//! - `dxgi` : DXGI Desktop Duplication (birincil, 60 FPS hedefi)
//! - `gdi`  : BitBlt/PrintWindow (yedek)
//! - `uia`  : UI Automation eleman ağacı + yerel OCR (Tesseract) yedeği

use crate::error::Result;
use crate::types::{CapturedFrame, ScreenParseResult};

/// Ekran yakalayıcı. Platform implementasyonu (`agent-windows`).
pub trait ScreenCapture: Send {
    /// Son kareyi yakala (gerekirse oturumu başlatır).
    fn capture(&mut self) -> Result<CapturedFrame>;

    /// Yeni kareyi en fazla `wait` kadar bekleyerek yakalar; süre dolarsa
    /// eldeki son kare döner. Bekleme yapmayan yakalayıcılar için `capture`.
    fn capture_within(&mut self, _wait: std::time::Duration) -> Result<CapturedFrame> {
        self.capture()
    }

    /// Zaten yakalanmış kareyi `max_width` genişliğe küçültüp PNG'ye kodlar
    /// (ham PNG baytları). Aynı kare hem modele hem onay modalına gider;
    /// ikinci kez ekran yakalanmaz.
    fn encode_png(&self, frame: &CapturedFrame, max_width: u32) -> Result<Vec<u8>>;

    /// Arka ad ("dxgi", "gdi").
    fn backend_name(&self) -> &str;

    /// Yakalama bölgesinde kırpma (KVKK: kullanıcı bölge seçimi).
    fn set_crop(&mut self, crop: Option<crate::types::BBox>);
}

/// Ham kareyi yapılandırılmış elemanlara dönüştürücü.
pub trait ScreenParser: Send + Sync {
    /// Kareyi ayrıştır. `capture` izni verilmiş olmalıdır (çağran taraf kontrol eder).
    fn parse(&self, frame: &CapturedFrame) -> Result<ScreenParseResult>;

    /// Arka ad ("uia", "omniparser", "ocr").
    fn backend_name(&self) -> &str;
}

/// Bir öğenin modele giden sade görünümü (görüntü koordinatlarında).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CompactElement {
    pub id: String,
    pub role: crate::types::ElementRole,
    pub name: String,
    /// Merkez (görüntü pikseli).
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// Öğenin güncel değeri (metin kutusu içeriği, hesap makinesi ekranı…);
    /// sonucu doğrulamak için. PII maskelenmiş ve kısaltılmıştır.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
}

/// Öğe değeri için üst sınır (karakter); uzun belgelerin sonu korunur
/// (yazılan metin genellikle sondadır).
const MAX_VALUE_CHARS: usize = 300;

fn clip_value(v: &str) -> String {
    let n = v.chars().count();
    if n <= MAX_VALUE_CHARS {
        v.to_string()
    } else {
        let tail: String = v.chars().skip(n - MAX_VALUE_CHARS).collect();
        format!("…{tail}")
    }
}

/// Modelin tıklayabileceği öğeler önce gelir; adsız kaplar en sona kalır.
/// Tıklanabilir/yazılabilir bir rol mü?
pub fn is_interactive(e: &crate::types::ScreenElement) -> bool {
    use crate::types::ElementRole::*;
    matches!(
        e.role,
        Button
            | Edit
            | Hyperlink
            | Checkbox
            | RadioButton
            | ComboBox
            | ListItem
            | MenuItem
            | TabItem
            | TreeItem
            | DataItem
            | Slider
    )
}

fn element_priority(e: &crate::types::ScreenElement) -> u8 {
    let named = !e.caption.trim().is_empty();
    let interactive = is_interactive(e);
    match (interactive, named) {
        (true, true) => 0,
        (false, true) => 1,
        (true, false) => 2,
        (false, false) => 3,
    }
}

/// Modele gidecek öğeler, öncelik sırasıyla (öğe listesi ve Set-of-Marks
/// aynı kümeyi kullanır).
pub fn observed_elements(
    result: &ScreenParseResult,
    max_elements: usize,
) -> Vec<&crate::types::ScreenElement> {
    let mut ranked: Vec<&crate::types::ScreenElement> = result
        .elements
        .iter()
        .filter(|e| e.bbox.w > 1.0 && e.bbox.h > 1.0)
        .collect();
    // Kararlı sıralama: aynı öncelikte ağaç sırası korunur.
    ranked.sort_by_key(|e| element_priority(e));
    ranked.truncate(max_elements);
    ranked
}

/// Planlayıcıya giden güvenli yük: öğeler **JSON** olarak gider. Tüm metin
/// alanları (ad, değer, metin dökümü) burada bir kez daha
/// [`mask_text`](crate::redaction::mask_text) ile maskelenir: ayrıştırıcı
/// maskelemeyi unutsa bile PII API'ye çıkmaz (KVKK, derinlemesine savunma).
/// Parola alanlarının değeri hiç gönderilmez.
///
/// Öğeler (serbest metin
/// prompt'a yığılmaz — prompt injection savunmasının yapılandırılmış veri
/// şartı). Koordinatlar `scale` ile görüntü uzayına çevrilir
/// (`görüntü_px = ekran_px * scale`), böylece model ekran görüntüsünde
/// gördüğü konumla aynı sayıları kullanır.
pub fn build_observation_payload(
    result: &ScreenParseResult,
    max_elements: usize,
    scale: f64,
) -> String {
    #[derive(serde::Serialize)]
    struct Payload {
        image_width: u32,
        image_height: u32,
        elements: Vec<CompactElement>,
        text: String,
    }
    use crate::redaction::mask_text;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let elements = observed_elements(result, max_elements)
        .into_iter()
        .map(|e| {
            let (cx, cy) = e.center();
            CompactElement {
                id: e.id.clone(),
                role: e.role,
                name: mask_text(&e.caption),
                x: (cx * scale).round() as i64,
                y: (cy * scale).round() as i64,
                w: (e.bbox.w * scale).round() as i64,
                h: (e.bbox.h * scale).round() as i64,
                app: e.app.clone(),
                value: if e.is_password || e.text.trim().is_empty() {
                    String::new()
                } else {
                    clip_value(&mask_text(e.text.trim()))
                },
            }
        })
        .collect();
    let payload = Payload {
        image_width: (result.width as f64 * scale).round() as u32,
        image_height: (result.height as f64 * scale).round() as u32,
        elements,
        text: mask_text(&result.text_dump),
    };
    serde_json::to_string(&payload).unwrap_or_else(|_| "{\"elements\":[],\"text\":\"\"}".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BBox, ElementRole, ScreenElement};

    fn el(id: &str, role: ElementRole, name: &str, bbox: BBox) -> ScreenElement {
        ScreenElement {
            id: id.into(),
            bbox,
            role,
            caption: name.into(),
            confidence: 0.9,
            text: String::new(),
            is_password: false,
            automation_id: String::new(),
            class_name: String::new(),
            app: "notepad".into(),
        }
    }

    #[test]
    fn payload_scales_and_prioritizes() {
        let result = ScreenParseResult {
            elements: vec![
                el(
                    "el-0",
                    ElementRole::Pane,
                    "",
                    BBox::new(0.0, 0.0, 2000.0, 1000.0),
                ),
                el(
                    "el-1",
                    ElementRole::Button,
                    "Kaydet",
                    BBox::new(100.0, 200.0, 80.0, 40.0),
                ),
            ],
            text_dump: "Kaydet".into(),
            screenshot_png_b64: None,
            width: 2000,
            height: 1000,
            backend: "test".into(),
            captured_at_ms: 0,
        };
        let json = build_observation_payload(&result, 10, 0.5);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["image_width"], 1000);
        assert_eq!(v["elements"][0]["id"], "el-1");
        assert_eq!(v["elements"][0]["x"], 70); // (100 + 40) * 0.5
        assert_eq!(v["elements"][0]["y"], 110); // (200 + 20) * 0.5
        assert_eq!(v["elements"][1]["id"], "el-0");
    }

    #[test]
    fn payload_masks_pii_and_includes_values() {
        let mut edit = el(
            "el-1",
            ElementRole::Edit,
            "E-posta: ali@example.com",
            BBox::new(0.0, 0.0, 100.0, 20.0),
        );
        edit.text = "IBAN TR330006100519786457841326 ödendi".into();
        let mut pw = el(
            "el-2",
            ElementRole::Edit,
            "Parola",
            BBox::new(0.0, 30.0, 100.0, 20.0),
        );
        pw.is_password = true;
        pw.text = "gizli123".into();
        let result = ScreenParseResult {
            elements: vec![edit, pw],
            text_dump: "ali@example.com".into(),
            screenshot_png_b64: None,
            width: 200,
            height: 100,
            backend: "test".into(),
            captured_at_ms: 0,
        };
        let json = build_observation_payload(&result, 10, 1.0);
        assert!(!json.contains("ali@example.com"), "{json}");
        assert!(!json.contains("TR330006100519786457841326"), "{json}");
        assert!(!json.contains("gizli123"), "{json}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v["elements"][0]["value"]
            .as_str()
            .unwrap()
            .contains("ödendi"));
        assert!(v["elements"][1].get("value").is_none());
    }
}
