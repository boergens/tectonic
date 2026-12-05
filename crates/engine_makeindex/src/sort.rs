// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! The order of index entries.

use std::cmp::Ordering;

use crate::scan::{Entry, MAX_LEVELS};

/// The three kinds of keys. Symbols come before numbers, and numbers before
/// everything else.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Class {
    /// Starts with a punctuation character.
    Symbol,
    /// Starts with a digit but isn't a number.
    MixedDigits,
    /// Only digits.
    Number,
    /// Starts with a letter, a blank or any other character.
    Alpha,
}

fn class(key: &[u8]) -> Class {
    match key.first() {
        Some(c) if c.is_ascii_digit() => {
            if key.iter().all(u8::is_ascii_digit) {
                Class::Number
            } else {
                Class::MixedDigits
            }
        }
        Some(c) if c.is_ascii_punctuation() => Class::Symbol,
        _ => Class::Alpha,
    }
}

/// Order two sort keys, actual keys or encapsulators.
///
/// An empty one comes first. Numbers are in numeric order, and two spellings
/// of the same number are equal. Keys that start with a punctuation character
/// or a digit are in the order of their bytes. Everything else is ordered
/// without regard to the case of letters; if that makes two keys equal, the
/// uppercase letter comes first.
pub(crate) fn compare_keys(a: &[u8], b: &[u8]) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }

    let by_class = class(a).cmp(&class(b));
    if by_class != Ordering::Equal {
        return by_class;
    }

    if class(a) == Class::Number {
        let strip =
            |key: &'_ [u8]| -> Vec<u8> { key.iter().copied().skip_while(|&c| c == b'0').collect() };
        let (a, b) = (strip(a), strip(b));
        return a.len().cmp(&b.len()).then_with(|| a.cmp(&b));
    }

    if class(a) != Class::Alpha {
        return a.cmp(b);
    }

    let lower = |key: &'_ [u8]| -> Vec<u8> { key.to_ascii_lowercase() };
    lower(a).cmp(&lower(b)).then_with(|| a.cmp(b))
}

/// Order two entries by their keys, level by level, and then by page. An
/// entry without an actual key comes before one with.
fn compare_items(a: &Entry, b: &Entry) -> Ordering {
    for level in 0..MAX_LEVELS {
        let ordering = compare_keys(&a.sort[level], &b.sort[level])
            .then_with(|| compare_keys(&a.actual[level], &b.actual[level]));
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    a.page.compare(&b.page)
}

/// Put the entries in the order in which the index lists them: by item and
/// page, and as in the input where those are the same.
pub(crate) fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| compare_items(a, b).then_with(|| a.line.cmp(&b.line)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(keys: &[&str]) -> Vec<String> {
        let mut keys: Vec<&str> = keys.to_vec();
        keys.sort_by(|a, b| compare_keys(a.as_bytes(), b.as_bytes()));
        keys.into_iter().map(str::to_owned).collect()
    }

    #[test]
    fn symbols_then_numbers_then_the_rest() {
        assert_eq!(
            sorted(&["alpha", "10", "9 lives", " lead", "~tilde", "2", "#hash", "1.5", "é"]),
            ["#hash", "~tilde", "1.5", "9 lives", "2", "10", " lead", "alpha", "é"]
        );
        assert_eq!(
            sorted(&["\\alpha", "\\LaTeX", "#b", "#B", "#a", "3d", "3D", "3a"]),
            ["#B", "#a", "#b", "\\LaTeX", "\\alpha", "3D", "3a", "3d"]
        );
    }

    #[test]
    fn letters_ignore_case_and_uppercase_breaks_ties() {
        assert_eq!(
            sorted(&["ab", "aB", "a b", "a1", "A1", "a:", "a[", "aZ", "az", "a", "A", "a{b}"]),
            ["A", "a", "a b", "A1", "a1", "a:", "a[", "aB", "ab", "aZ", "az", "a{b}"]
        );
    }

    #[test]
    fn numbers_compare_by_value() {
        assert_eq!(
            sorted(&["10", "9", "007", "123"]),
            ["007", "9", "10", "123"]
        );
        assert_eq!(compare_keys(b"01", b"1"), Ordering::Equal);
        assert_eq!(compare_keys(b"", b"a"), Ordering::Less);
    }
}
