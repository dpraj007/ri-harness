//! Sample file contents for the checks: the images from Pi's `tools.test.ts` (MIT, Copyright (c) 2026
//! Earendil Inc.).

/// Pi's 1x1 PNG (`iVBORw0KGgo...`).
pub(crate) const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
    0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
    0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0xF8, 0x0F, 0x00, 0x01, 0x04, 0x01, 0x00,
    0x5F, 0xE5, 0xC3, 0x4B, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// Pi's `createTinyBmp1x1Red24bpp`: 58 bytes, BITMAPINFOHEADER, 24 bits per pixel.
pub(crate) fn tiny_bmp() -> Vec<u8> {
    let mut bytes: Vec<u8> = vec![0u8; 58];
    let mut put = |offset: usize, value: u32, width: usize| {
        for i in 0..width {
            if let Some(slot) = bytes.get_mut(offset + i) {
                *slot = ((value >> (8 * i)) & 0xFF) as u8;
            }
        }
    };
    put(0, u32::from(b'B'), 1);
    put(1, u32::from(b'M'), 1);
    put(2, 58, 4);
    put(10, 54, 4);
    put(14, 40, 4);
    put(18, 1, 4);
    put(22, 1, 4);
    put(26, 1, 2);
    put(28, 24, 2);
    put(30, 0, 4);
    put(34, 4, 4);
    put(56, 0xFF, 1);
    bytes
}

/// A PNG whose first chunk after IHDR is `acTL` (animated): Pi reads it as text.
pub(crate) fn animated_png() -> Vec<u8> {
    let mut bytes = PNG_1X1.get(..33).unwrap_or(&[]).to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 8]);
    bytes.extend_from_slice(b"acTL");
    bytes.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}
