//! After a fuzzy match: widening replacements to whole lines, so that lines no edit touches keep their
//! original bytes and touched lines are rewritten from the fuzzy-normalised text.
//!
//! Behaviour ported from Pi (packages/coding-agent/src/core/tools/edit-diff.ts,
//! `widenReplacementsToLines`), MIT licence, Copyright (c) 2026 Earendil Inc.

use crate::messages::{LINE_COUNT_MISMATCH, RANGE_OUTSIDE};
use crate::splice::apply_replacements;
use crate::types::Replacement;

/// A line's byte range, its LF included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineSpan {
    start: usize,
    end: usize,
}

/// Pi's `getLineSpans` over `/[^\n]*\n|[^\n]+/g`: every line with its LF, then the text after the last
/// LF if it is not empty.
fn line_spans(content: &str) -> Vec<LineSpan> {
    let mut spans = Vec::new();
    let mut start = 0;
    for (index, byte) in content.bytes().enumerate() {
        if byte == b'\n' {
            spans.push(LineSpan {
                start,
                end: index + 1,
            });
            start = index + 1;
        }
    }
    if start < content.len() {
        spans.push(LineSpan {
            start,
            end: content.len(),
        });
    }
    spans
}

/// Consecutive replacements whose line ranges overlap, with the lines they cover (end exclusive).
struct Group {
    start_line: usize,
    end_line: usize,
    replacements: Vec<Replacement>,
}

/// Pi's `widenReplacementsToLines`. `replacements` were matched in `base_content` (the fuzzy-normalised
/// form of `original_content`) and are sorted by position. Returns replacements of `original_content`.
pub(crate) fn widen_replacements_to_lines(
    original_content: &str,
    base_content: &str,
    replacements: &[Replacement],
) -> Result<Vec<Replacement>, String> {
    let original_lines = line_spans(original_content);
    let base_lines = line_spans(base_content);
    if original_lines.len() != base_lines.len() {
        return Err(LINE_COUNT_MISMATCH.to_string());
    }
    let groups = group_by_lines(base_lines.as_slice(), replacements)?;
    let mut widened = Vec::with_capacity(groups.len());
    for group in &groups {
        widened.push(widen_group(
            original_lines.as_slice(),
            base_lines.as_slice(),
            base_content,
            group,
        )?);
    }
    Ok(widened)
}

fn group_by_lines(
    base_lines: &[LineSpan],
    replacements: &[Replacement],
) -> Result<Vec<Group>, String> {
    let mut groups: Vec<Group> = Vec::new();
    // Replacements are sorted, so each line search can resume where the previous one stopped. Pi
    // searches from the first line each time and finds the same lines.
    let mut cursor = 0;
    for replacement in replacements {
        let (start_line, end_line) = line_range(base_lines, replacement, &mut cursor)?;
        if let Some(current) = groups.last_mut()
            && start_line < current.end_line
        {
            current.end_line = current.end_line.max(end_line);
            current.replacements.push(Replacement::clone(replacement));
            continue;
        }
        groups.push(Group {
            start_line,
            end_line,
            replacements: vec![Replacement::clone(replacement)],
        });
    }
    Ok(groups)
}

/// Pi's `getReplacementLineRange`: the line where the replacement starts, and one past the line where
/// it ends.
fn line_range(
    lines: &[LineSpan],
    replacement: &Replacement,
    cursor: &mut usize,
) -> Result<(usize, usize), String> {
    let start = replacement.match_index;
    let end = replacement
        .match_index
        .saturating_add(replacement.match_length);
    while let Some(line) = lines.get(*cursor) {
        if start < line.end {
            break;
        }
        *cursor += 1;
    }
    match lines.get(*cursor) {
        Some(line) if start >= line.start => {}
        _ => return Err(RANGE_OUTSIDE.to_string()),
    }
    let mut end_line = *cursor;
    while let Some(line) = lines.get(end_line) {
        if line.end >= end {
            return Ok((*cursor, end_line + 1));
        }
        end_line += 1;
    }
    Err(RANGE_OUTSIDE.to_string())
}

fn widen_group(
    original_lines: &[LineSpan],
    base_lines: &[LineSpan],
    base_content: &str,
    group: &Group,
) -> Result<Replacement, String> {
    let outside = || RANGE_OUTSIDE.to_string();
    let base_first = base_lines.get(group.start_line).ok_or_else(outside)?;
    let base_last = base_lines.get(group.end_line - 1).ok_or_else(outside)?;
    let original_first = original_lines.get(group.start_line).ok_or_else(outside)?;
    let original_last = original_lines.get(group.end_line - 1).ok_or_else(outside)?;
    let base_slice = base_content
        .get(base_first.start..base_last.end)
        .ok_or_else(outside)?;
    Ok(Replacement {
        match_index: original_first.start,
        match_length: original_last.end - original_first.start,
        new_text: apply_replacements(base_slice, group.replacements.as_slice(), base_first.start)?,
    })
}
