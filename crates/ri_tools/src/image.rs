//! Image detection by magic bytes, as Pi's `read` does it before reading a file as text.
//!
//! Ported from Pi's `packages/coding-agent/src/utils/mime.ts` (MIT, Copyright (c) 2026 Earendil Inc.):
//! JPEG (not JPEG-LS), PNG (not animated), GIF, WebP and BMP with a plausible header. Anything else is
//! read as text.

/// How many bytes Pi reads from the start of a file to detect an image.
pub const SNIFF_BYTES: u64 = 4100;

const PNG_SIGNATURE: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

/// The image MIME type of a file starting with `bytes`, if Pi would treat it as an image.
pub fn detect_image_mime_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return if byte_at(bytes, 3) == 0xF7 { None } else { Some("image/jpeg") };
    }
    if bytes.starts_with(PNG_SIGNATURE) {
        return if is_png(bytes) && !is_animated_png(bytes) { Some("image/png") } else { None };
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"RIFF") && ascii_at(bytes, 8, b"WEBP") {
        return Some("image/webp");
    }
    if bytes.starts_with(b"BM") && is_bmp(bytes) {
        return Some("image/bmp");
    }
    None
}

fn byte_at(bytes: &[u8], offset: usize) -> u32 {
    bytes.get(offset).map(|b: &u8| u32::from(*b)).unwrap_or(0)
}

fn u32_be(bytes: &[u8], offset: usize) -> u64 {
    (u64::from(byte_at(bytes, offset)) << 24)
        | (u64::from(byte_at(bytes, offset + 1)) << 16)
        | (u64::from(byte_at(bytes, offset + 2)) << 8)
        | u64::from(byte_at(bytes, offset + 3))
}

fn u32_le(bytes: &[u8], offset: usize) -> u64 {
    u64::from(byte_at(bytes, offset))
        | (u64::from(byte_at(bytes, offset + 1)) << 8)
        | (u64::from(byte_at(bytes, offset + 2)) << 16)
        | (u64::from(byte_at(bytes, offset + 3)) << 24)
}

fn u16_le(bytes: &[u8], offset: usize) -> u32 {
    byte_at(bytes, offset) | (byte_at(bytes, offset + 1) << 8)
}

fn ascii_at(bytes: &[u8], offset: usize, text: &[u8]) -> bool {
    // Bound first: no generic call inside a comparison (dialect guide 3.1).
    let found: Option<&[u8]> = bytes.get(offset..offset.saturating_add(text.len()));
    found == Some(text)
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.len() >= 16 && u32_be(bytes, PNG_SIGNATURE.len()) == 13 && ascii_at(bytes, 12, b"IHDR")
}

fn is_animated_png(bytes: &[u8]) -> bool {
    let mut offset: u64 = PNG_SIGNATURE.len() as u64;
    let len = bytes.len() as u64;
    while offset + 8 <= len {
        let at = offset as usize;
        let chunk_length = u32_be(bytes, at);
        if ascii_at(bytes, at + 4, b"acTL") {
            return true;
        }
        if ascii_at(bytes, at + 4, b"IDAT") {
            return false;
        }
        let next = offset + 8 + chunk_length + 4;
        if next <= offset || next > len {
            return false;
        }
        offset = next;
    }
    false
}

fn is_bmp(bytes: &[u8]) -> bool {
    if bytes.len() < 26 {
        return false;
    }
    let declared_file_size = u32_le(bytes, 2);
    let pixel_data_offset = u32_le(bytes, 10);
    let dib_header_size = u32_le(bytes, 14);
    if declared_file_size != 0 && declared_file_size < 26 {
        return false;
    }
    if pixel_data_offset < 14 + dib_header_size {
        return false;
    }
    if declared_file_size != 0 && pixel_data_offset >= declared_file_size {
        return false;
    }
    let (color_planes, bits_per_pixel) = if dib_header_size == 12 {
        (u16_le(bytes, 22), u16_le(bytes, 24))
    } else if (40..=124).contains(&dib_header_size) {
        if bytes.len() < 30 {
            return false;
        }
        (u16_le(bytes, 26), u16_le(bytes, 28))
    } else {
        return false;
    };
    color_planes == 1 && matches!(bits_per_pixel, 1 | 4 | 8 | 16 | 24 | 32)
}
