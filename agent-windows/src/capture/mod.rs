//! Ekran yakalama: DXGI (Windows, birincil) + GDI (Windows, yedek) ve ortak
//! görüntü işlemleri.
//!
//! Ortak yardımcılar ([`crop_rgba`], [`downscale_rgba`], [`encode_png`])
//! platform bağımsızdır; Linux üzerinde derlenir ve birim testiyle doğrulanır.

use agent_core::error::{AgentError, Result};
use agent_core::types::{BBox, CapturedFrame};

#[cfg(windows)]
pub mod dxgi;
#[cfg(windows)]
pub mod gdi;

/// Unix epoch cinsinden milisaniye.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0)
}

/// Kareyi kırp. Kırpma alanının tamamı karenin dışında ise `None`.
///
/// Koordinatlar ekran uzayındadır (sol üst köşe orijinli); sınırlar kare
/// boyutuna göre kırpılır.
pub fn crop_rgba(frame: &CapturedFrame, crop: &BBox) -> Option<CapturedFrame> {
    let x0 = crop.x.floor().max(0.0) as u32;
    let y0 = crop.y.floor().max(0.0) as u32;
    let x1 = (crop.x + crop.w).ceil().min(frame.width as f64) as u32;
    let y1 = (crop.y + crop.h).ceil().min(frame.height as f64) as u32;
    if x1 <= x0 || y1 <= y0 || frame.rgba.len() < (frame.width as usize * frame.height as usize * 4)
    {
        return None;
    }
    if x0 == 0 && y0 == 0 && x1 == frame.width && y1 == frame.height {
        return Some(frame.clone());
    }
    let mut rgba = Vec::with_capacity((x1 - x0) as usize * (y1 - y0) as usize * 4);
    for y in y0..y1 {
        let start = ((y * frame.width + x0) as usize) * 4;
        let end = ((y * frame.width + x1) as usize) * 4;
        rgba.extend_from_slice(frame.rgba.get(start..end)?);
    }
    Some(CapturedFrame {
        rgba,
        width: x1 - x0,
        height: y1 - y0,
        monitor: frame.monitor,
        captured_at_ms: frame.captured_at_ms,
    })
}

/// Kutu (box) filtresiyle yeniden boyutlandırır. Yalnızca küçültür;
/// `width <= max_width` ise kopyayı döner.
pub fn downscale_rgba(rgba: &[u8], width: u32, height: u32, max_width: u32) -> (Vec<u8>, u32, u32) {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || max_width == 0 || rgba.len() < expected {
        return (rgba.to_vec(), width, height);
    }
    if width <= max_width {
        return (rgba.to_vec(), width, height);
    }
    let new_w = max_width;
    let new_h = (((height as u64 * new_w as u64) / width as u64).max(1)) as u32;
    let mut out = vec![0u8; new_w as usize * new_h as usize * 4];
    let sx = width as f64 / new_w as f64;
    let sy = height as f64 / new_h as f64;
    for ny in 0..new_h {
        let y0 = (ny as f64 * sy) as u32;
        let y1 = (((ny as f64 + 1.0) * sy).ceil() as u32)
            .min(height)
            .max(y0 + 1);
        for nx in 0..new_w {
            let x0 = (nx as f64 * sx) as u32;
            let x1 = (((nx as f64 + 1.0) * sx).ceil() as u32)
                .min(width)
                .max(x0 + 1);
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for y in y0..y1 {
                let row = y as usize * width as usize * 4;
                for x in x0..x1 {
                    let i = row + x as usize * 4;
                    r += rgba[i] as u32;
                    g += rgba[i + 1] as u32;
                    b += rgba[i + 2] as u32;
                    a += rgba[i + 3] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            let o = (ny as usize * new_w as usize + nx as usize) * 4;
            out[o] = (r / n) as u8;
            out[o + 1] = (g / n) as u8;
            out[o + 2] = (b / n) as u8;
            out[o + 3] = (a / n) as u8;
        }
    }
    (out, new_w, new_h)
}

/// Alpha kanalını 255'e sabitle (DXGI kareleri saydam alpha üretebilir).
pub fn force_opaque(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }
}

/// RGBA kareyi PNG'ye kodlar. Alfa kanalı atılır (RGB) ve hızlı sıkıştırma
/// kullanılır: modele giden görüntü daha çabuk hazırlanır ve küçülür.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || rgba.len() < expected {
        return Err(AgentError::Capture("PNG için geçersiz kare boyutu".into()));
    }
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in rgba[..expected].chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    let mut buf = Vec::with_capacity(expected / 4 + 1024);
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| AgentError::Capture(format!("PNG başlığı yazılamadı: {e}")))?;
        writer
            .write_image_data(&rgb)
            .map_err(|e| AgentError::Capture(format!("PNG verisi yazılamadı: {e}")))?;
    }
    Ok(buf)
}

/// Risk modalı önizlemesi: kareyi `max_width`e küçültüp PNG'ye kodlar.
pub fn preview_png(frame: &CapturedFrame, max_width: u32) -> Result<Vec<u8>> {
    let (rgba, w, h) = if max_width > 0 && frame.width > max_width {
        downscale_rgba(&frame.rgba, frame.width, frame.height, max_width)
    } else {
        (frame.rgba.clone(), frame.width, frame.height)
    };
    encode_png(w, h, &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> CapturedFrame {
        let mut data = Vec::new();
        for _ in 0..width * height {
            data.extend_from_slice(&rgba);
        }
        CapturedFrame {
            rgba: data,
            width,
            height,
            monitor: 0,
            captured_at_ms: 1,
        }
    }

    #[test]
    fn crop_clips_to_bounds() {
        let frame = solid(100, 80, [10, 20, 30, 255]);
        let cropped = crop_rgba(&frame, &BBox::new(-10.0, -5.0, 40.0, 30.0)).expect("kırpma");
        assert_eq!(cropped.width, 30);
        assert_eq!(cropped.height, 25);
        assert_eq!(cropped.rgba.len(), 30 * 25 * 4);
        assert_eq!(&cropped.rgba[..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn crop_outside_returns_none() {
        let frame = solid(10, 10, [0, 0, 0, 255]);
        assert!(crop_rgba(&frame, &BBox::new(50.0, 50.0, 10.0, 10.0)).is_none());
    }

    #[test]
    fn crop_full_frame_is_identity() {
        let frame = solid(8, 8, [1, 2, 3, 255]);
        let out = crop_rgba(&frame, &BBox::new(0.0, 0.0, 8.0, 8.0)).expect("kırpma");
        assert_eq!(out.width, 8);
        assert_eq!(out.height, 8);
        assert_eq!(out.rgba, frame.rgba);
    }

    #[test]
    fn downscale_halves_width_and_averages() {
        // 4x2 kare: sol half kırmızı, sağ half mavi.
        let mut rgba = Vec::new();
        for _y in 0..2u32 {
            for x in 0..4u32 {
                if x < 2 {
                    rgba.extend_from_slice(&[200, 0, 0, 255]);
                } else {
                    rgba.extend_from_slice(&[0, 0, 200, 255]);
                }
            }
        }
        let (out, w, h) = downscale_rgba(&rgba, 4, 2, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(out.len(), 2 * 4);
        // Sol piksel ortalama (200,0,0), sağ (0,0,200).
        assert_eq!(&out[0..4], &[200, 0, 0, 255]);
        assert_eq!(&out[4..8], &[0, 0, 200, 255]);
    }

    #[test]
    fn downscale_keeps_small_frames() {
        let rgba = vec![9u8; 4 * 4 * 4];
        let (out, w, h) = downscale_rgba(&rgba, 4, 4, 480);
        assert_eq!((w, h), (4, 4));
        assert_eq!(out, rgba);
    }

    #[test]
    fn encode_png_has_signature_and_dimensions() {
        let rgba = vec![128u8; 3 * 2 * 4];
        let png_bytes = encode_png(3, 2, &rgba).expect("png");
        assert_eq!(&png_bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        // IHDR: byte 16..20 genişlik, 20..24 yükseklik (big-endian).
        let w = u32::from_be_bytes([png_bytes[16], png_bytes[17], png_bytes[18], png_bytes[19]]);
        let h = u32::from_be_bytes([png_bytes[20], png_bytes[21], png_bytes[22], png_bytes[23]]);
        assert_eq!((w, h), (3, 2));
    }

    #[test]
    fn force_opaque_overwrites_alpha() {
        let mut rgba = vec![1u8, 2, 3, 4, 5, 6, 7, 0];
        force_opaque(&mut rgba);
        assert_eq!(rgba[3], 255);
        assert_eq!(rgba[7], 255);
    }

    #[test]
    fn preview_png_downscales() {
        let frame = solid(1000, 500, [50, 60, 70, 255]);
        let png_bytes = preview_png(&frame, 480).expect("önizleme");
        let w = u32::from_be_bytes([png_bytes[16], png_bytes[17], png_bytes[18], png_bytes[19]]);
        assert_eq!(w, 480);
    }
}
