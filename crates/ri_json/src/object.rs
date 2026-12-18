//! Repeated keys in a parsed object.
//!
//! JavaScript keeps a repeated key at its first position with its last value. Most objects have no repeated
//! key, so the check comes first and the merge only runs when it finds one. Small objects are checked
//! pairwise; large ones by a stable sort, so an object with many keys cannot make parsing quadratic.

use crate::value::Json;

const PAIRWISE_LIMIT: usize = 16;

/// Applies JavaScript's rule for repeated keys to members in source order.
pub(crate) fn merge_duplicate_keys(members: Vec<(String, Json)>) -> Vec<(String, Json)> {
    match first_occurrences(&members) {
        None => members,
        Some(first_of) => merge(members, &first_of),
    }
}

/// For each member, the index of the first member with the same key, or `None` if no key repeats.
fn first_occurrences(members: &[(String, Json)]) -> Option<Vec<usize>> {
    if members.len() < 2 {
        return None;
    }
    if members.len() <= PAIRWISE_LIMIT {
        first_occurrences_pairwise(members)
    } else {
        first_occurrences_sorted(members)
    }
}

fn first_occurrences_pairwise(members: &[(String, Json)]) -> Option<Vec<usize>> {
    let mut first_of: Option<Vec<usize>> = None;
    for (i, (key, _)) in members.iter().enumerate() {
        for (j, (earlier, _)) in members.iter().enumerate().take(i) {
            if earlier.as_str() == key.as_str() {
                set_first(&mut first_of, members.len(), i, j);
                break;
            }
        }
    }
    first_of
}

fn first_occurrences_sorted(members: &[(String, Json)]) -> Option<Vec<usize>> {
    let mut order: Vec<(&str, usize)> = Vec::with_capacity(members.len());
    for (i, (key, _)) in members.iter().enumerate() {
        order.push((key.as_str(), i));
    }
    // Stable, so within a run of equal keys the first member comes first.
    order.sort_by(|a: &(&str, usize), b: &(&str, usize)| a.0.cmp(b.0));
    let mut first_of: Option<Vec<usize>> = None;
    let mut run_key: &str = "";
    let mut run_first: usize = usize::MAX;
    for (key, index) in order {
        if run_first != usize::MAX && key == run_key {
            set_first(&mut first_of, members.len(), index, run_first);
        } else {
            run_key = key;
            run_first = index;
        }
    }
    first_of
}

fn set_first(first_of: &mut Option<Vec<usize>>, len: usize, index: usize, first: usize) {
    let table = first_of.get_or_insert_with(|| (0..len).collect());
    if let Some(slot) = table.get_mut(index) {
        *slot = first;
    }
}

fn merge(members: Vec<(String, Json)>, first_of: &[usize]) -> Vec<(String, Json)> {
    let mut merged: Vec<(String, Json)> = Vec::with_capacity(members.len());
    // Where each first occurrence landed in `merged`.
    let mut position: Vec<usize> = vec![0usize; members.len()];
    // In source order, so the last of several repeats is written last and wins.
    for (index, (key, value)) in members.into_iter().enumerate() {
        let first = first_of.get(index).copied().unwrap_or(index);
        if first == index {
            if let Some(slot) = position.get_mut(index) {
                *slot = merged.len();
            }
            merged.push((key, value));
            continue;
        }
        let at = position.get(first).copied().unwrap_or(usize::MAX);
        if let Some(entry) = merged.get_mut(at) {
            entry.1 = value;
        }
    }
    merged
}
