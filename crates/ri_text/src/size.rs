//! Pi's `formatSize`, ported from `packages/coding-agent/src/core/tools/truncate.ts`
//! (MIT, Copyright (c) 2026 Earendil Inc.).

const KIB: usize = 1024;
const MIB: usize = 1_048_576;

/// Formats a byte count the way Pi shows it to the model: `512B`, `50.0KB`, `1.3MB`.
///
/// Pi uses JavaScript's `toFixed(1)`, which rounds the exact quotient half up (1280 bytes is exactly
/// 1.25 KB and prints `1.3KB`). Rust's `{:.1}` rounds ties to even, so the tenths are computed with
/// integer arithmetic instead.
pub fn format_size(bytes: usize) -> String {
    if bytes < KIB {
        format!("{bytes}B")
    } else if bytes < MIB {
        format_tenths(bytes, KIB, "KB")
    } else {
        format_tenths(bytes, MIB, "MB")
    }
}

/// `(bytes / unit).toFixed(1) + suffix`, for `bytes >= unit`.
fn format_tenths(bytes: usize, unit: usize, suffix: &str) -> String {
    let whole = bytes / unit;
    let rest = bytes % unit;
    // rest < unit <= 2^20, so rest * 10 cannot overflow even with a 32-bit usize; whole * 10 cannot
    // either, since whole <= usize::MAX / 2^10.
    let rest_tenths = (rest * 10 + unit / 2) / unit;
    let tenths = whole * 10 + rest_tenths;
    format!("{}.{}{}", tenths / 10, tenths % 10, suffix)
}
