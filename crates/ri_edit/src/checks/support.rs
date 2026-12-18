//! Helpers shared by the checks. Each returns `Err` with the expected and actual values.

use crate::apply::apply_edits;
use crate::messages::success_message;
use crate::types::{Edit, EditOutcome};

pub(super) fn edits(pairs: &[(&str, &str)]) -> Vec<Edit> {
    let mut list = Vec::with_capacity(pairs.len());
    for &(old_text, new_text) in pairs {
        list.push(Edit::new(old_text, new_text));
    }
    list
}

pub(super) fn same(label: &str, expected: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    Err(format!("{label}: expected {expected:?}, got {actual:?}"))
}

pub(super) fn same_number(label: &str, expected: usize, actual: usize) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    Err(format!("{label}: expected {expected}, got {actual}"))
}

/// Applies the edits and returns the outcome, or the error as a check failure.
pub(super) fn applied(
    raw: &str,
    path: &str,
    pairs: &[(&str, &str)],
) -> Result<EditOutcome, String> {
    apply_edits(raw, path, edits(pairs).as_slice())
        .map_err(|error: String| format!("expected success, got error {error:?}"))
}

/// The edits succeed, write `expected`, and report as many blocks as there are edits.
pub(super) fn expect_written(
    raw: &str,
    pairs: &[(&str, &str)],
    expected: &str,
) -> Result<(), String> {
    let outcome = applied(raw, "f.txt", pairs)?;
    same("written text", expected, outcome.new_content.as_str())?;
    same_number("replaced blocks", pairs.len(), outcome.replaced)
}

/// The edits succeed with exactly this success message.
pub(super) fn expect_message(
    raw: &str,
    path: &str,
    pairs: &[(&str, &str)],
    expected: &str,
) -> Result<(), String> {
    let outcome = applied(raw, path, pairs)?;
    same(
        "success message",
        expected,
        success_message(path, outcome.replaced).as_str(),
    )
}

/// The edits fail with exactly this message.
pub(super) fn expect_error(
    raw: &str,
    path: &str,
    pairs: &[(&str, &str)],
    expected: &str,
) -> Result<(), String> {
    match apply_edits(raw, path, edits(pairs).as_slice()) {
        Ok(outcome) => Err(format!(
            "expected error {expected:?}, but the edit wrote {:?}",
            outcome.new_content
        )),
        Err(actual) => same("error", expected, actual.as_str()),
    }
}

/// A deterministic generator for the randomised checks (64-bit LCG, high bits).
pub(super) struct Lcg {
    state: u64,
}

impl Lcg {
    pub(super) fn new(seed: u64) -> Lcg {
        Lcg { state: seed }
    }

    /// A number in `0..n` (0 when `n` is 0).
    pub(super) fn below(&mut self, n: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        if n == 0 {
            return 0;
        }
        ((self.state >> 33) % (n as u64)) as usize
    }

    pub(super) fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        let index = self.below(items.len());
        items.get(index).copied().unwrap_or("")
    }
}
