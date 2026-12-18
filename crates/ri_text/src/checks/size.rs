//! Checks for `format_size`. Expected strings were confirmed with Node's `toFixed(1)`.

use crate::checks::util::same_text;
use crate::size::format_size;

fn table(rows: &[(usize, &str)]) -> Result<(), String> {
    for (bytes, expected) in rows {
        same_text(
            &format!("format_size({bytes})"),
            expected,
            format_size(*bytes).as_str(),
        )?;
    }
    Ok(())
}

pub fn check_format_size_bytes() -> Result<(), String> {
    table(&[(0, "0B"), (1, "1B"), (512, "512B"), (1023, "1023B")])
}

pub fn check_format_size_kilobytes() -> Result<(), String> {
    table(&[
        (1024, "1.0KB"),
        (1075, "1.0KB"),
        (1076, "1.1KB"),
        (51_200, "50.0KB"),
        // 1048575 / 1024 = 1023.999..., which toFixed(1) rounds up to 1024.0.
        (1_048_575, "1024.0KB"),
    ])
}

pub fn check_format_size_rounds_ties_up() -> Result<(), String> {
    // Exact ties: Rust's {:.1} would print 1.2KB, 1.8KB, 1.2MB, 1.8MB.
    table(&[
        (1280, "1.3KB"),
        (1792, "1.8KB"),
        (1_310_720, "1.3MB"),
        (1_835_008, "1.8MB"),
        // 5.05 MB is 5295308.8 bytes: one byte below rounds down, one above rounds up.
        (5_295_308, "5.0MB"),
        (5_295_309, "5.1MB"),
    ])
}

pub fn check_format_size_megabytes() -> Result<(), String> {
    table(&[
        (1_048_576, "1.0MB"),
        (2_097_151, "2.0MB"),
        (209_715_200, "200.0MB"),
        (2_147_483_647, "2048.0MB"),
    ])?;
    // Must not overflow or panic at the top of the range.
    let top = format_size(usize::MAX);
    if top.ends_with("MB") {
        Ok(())
    } else {
        Err(format!(
            "format_size(usize::MAX): expected an MB value, actual {top}"
        ))
    }
}
