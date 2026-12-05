// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! Reading the entries of an `.idx` file.

use crate::{
    page::{Page, PageScanner, Precedence},
    style::Style,
};

/// An index has items, subitems and subsubitems.
pub(crate) const MAX_LEVELS: usize = 3;

/// Whether an entry opens or closes an explicit page range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RangeOp {
    None,
    Open,
    Close,
}

/// One accepted index entry.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    /// What each level is sorted by. The levels that the entry doesn't use
    /// are empty.
    pub sort: [Vec<u8>; MAX_LEVELS],

    /// What is printed for each level, where the entry gives that after the
    /// `actual` character. Otherwise empty: the sort key is printed.
    pub actual: [Vec<u8>; MAX_LEVELS],

    /// The command that encapsulates the page number, without the range
    /// operator.
    pub encap: Vec<u8>,

    pub range: RangeOp,

    pub page: Page,

    /// The number of the input line, which keeps equal entries in order.
    pub line: usize,
}

impl Entry {
    /// How many levels the entry uses.
    pub fn depth(&self) -> usize {
        self.sort.iter().take_while(|key| !key.is_empty()).count()
    }

    /// The text to print for a level.
    pub fn display(&self, level: usize) -> &[u8] {
        if self.actual[level].is_empty() {
            &self.sort[level]
        } else {
            &self.actual[level]
        }
    }

    /// Whether the two entries are for the same item.
    pub fn same_key(&self, other: &Entry) -> bool {
        self.sort == other.sort && self.actual == other.actual
    }
}

/// The result of reading an `.idx` file.
pub(crate) struct Scanned {
    pub entries: Vec<Entry>,
    pub rejected: usize,
}

/// The characters with a special meaning in the input, as bytes.
struct Syntax {
    keyword: Vec<u8>,
    arg_open: u8,
    arg_close: u8,
    quote: u8,
    escape: u8,
    level: u8,
    actual: u8,
    encap: u8,
    range_open: u8,
    range_close: u8,
}

impl Syntax {
    fn new(style: &Style) -> Syntax {
        // makeindex works on bytes. A style can only set these to one byte.
        let byte = |c: char| u8::try_from(u32::from(c)).unwrap_or(b'?');
        Syntax {
            keyword: style.keyword.clone().into_bytes(),
            arg_open: byte(style.arg_open),
            arg_close: byte(style.arg_close),
            quote: byte(style.quote),
            escape: byte(style.escape),
            level: byte(style.level),
            actual: byte(style.actual),
            encap: byte(style.encap),
            range_open: byte(style.range_open),
            range_close: byte(style.range_close),
        }
    }
}

enum Line {
    Blank,
    Rejected,
    Accepted(Box<Entry>),
}

/// Read all entries. A line that isn't a well-formed entry is rejected and
/// the others are kept, as makeindex does.
pub(crate) fn scan(data: &[u8], style: &Style) -> Scanned {
    let syntax = Syntax::new(style);
    let precedence = if style.page_precedence_is_set {
        Precedence::from_style(style.page_precedence.as_bytes())
    } else {
        Precedence::default_blocks()
    };
    let mut pages = PageScanner::new(&precedence, style.page_compositor.as_bytes());

    let mut scanned = Scanned {
        entries: Vec::new(),
        rejected: 0,
    };
    for (index, line) in data.split(|&c| c == b'\n').enumerate() {
        match scan_line(line, &syntax, &mut pages, index + 1) {
            Line::Blank => {}
            Line::Rejected => scanned.rejected += 1,
            Line::Accepted(entry) => scanned.entries.push(*entry),
        }
    }
    scanned
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r')
}

fn scan_line(line: &[u8], syntax: &Syntax, pages: &mut PageScanner, number: usize) -> Line {
    let mut rest = line;
    let skip_blanks = |rest: &mut &[u8]| {
        while rest.first().is_some_and(|&c| is_blank(c)) {
            *rest = &rest[1..];
        }
    };

    skip_blanks(&mut rest);
    if rest.is_empty() {
        return Line::Blank;
    }

    // The keyword is everything up to the first argument, without blanks.
    let Some(open) = rest.iter().position(|&c| c == syntax.arg_open) else {
        return Line::Rejected;
    };
    let keyword: Vec<u8> = rest[..open]
        .iter()
        .copied()
        .filter(|&c| !is_blank(c))
        .collect();
    if keyword != syntax.keyword {
        return Line::Rejected;
    }
    rest = &rest[open + 1..];

    // The first argument ends at the closing delimiter that balances its
    // opening one. A quoted or escaped character does not count.
    let mut depth = 1;
    let mut index = 0;
    let key = loop {
        let Some(&c) = rest.get(index) else {
            return Line::Rejected;
        };
        if c == syntax.quote || c == syntax.escape {
            index += 1;
        } else if c == syntax.arg_open {
            depth += 1;
        } else if c == syntax.arg_close {
            depth -= 1;
            if depth == 0 {
                break &rest[..index];
            }
        }
        index += 1;
    };
    rest = &rest[(index + 1).min(rest.len())..];

    // The second argument is the page number. Nothing may follow it.
    skip_blanks(&mut rest);
    if rest.first() != Some(&syntax.arg_open) {
        return Line::Rejected;
    }
    let Some(close) = rest.iter().position(|&c| c == syntax.arg_close) else {
        return Line::Rejected;
    };
    let page = &rest[1..close];
    if !rest[close + 1..].iter().all(|&c| is_blank(c)) {
        return Line::Rejected;
    }

    let Some(key) = scan_key(key, syntax) else {
        return Line::Rejected;
    };
    let Some(page) = pages.scan(page) else {
        return Line::Rejected;
    };
    Line::Accepted(Box::new(Entry {
        sort: key.sort,
        actual: key.actual,
        encap: key.encap,
        range: key.range,
        page,
        line: number,
    }))
}

/// The parts of the first argument of an entry.
struct Key {
    sort: [Vec<u8>; MAX_LEVELS],
    actual: [Vec<u8>; MAX_LEVELS],
    encap: Vec<u8>,
    range: RangeOp,
}

/// Split the first argument into its levels, its sort and actual keys and
/// its encapsulator.
fn scan_key(key: &[u8], syntax: &Syntax) -> Option<Key> {
    let mut sort: [Vec<u8>; MAX_LEVELS] = Default::default();
    let mut actual: [Vec<u8>; MAX_LEVELS] = Default::default();
    let mut encap: Option<Vec<u8>> = None;
    let mut level = 0;
    let mut in_actual = false;

    let mut index = 0;
    while let Some(&c) = key.get(index) {
        index += 1;
        let next = key.get(index).copied();
        let target = match &mut encap {
            Some(encap) => encap,
            None if in_actual => &mut actual[level],
            None => &mut sort[level],
        };

        if c == syntax.quote {
            // The character after it has no special meaning.
            target.extend(next);
            index += 1;
        } else if c == syntax.escape {
            // It is kept, and keeps a quote or another escape after it from
            // having its meaning.
            target.push(c);
            if next == Some(syntax.quote) || next == Some(syntax.escape) {
                target.extend(next);
                index += 1;
            }
        } else if c == syntax.level || c == syntax.actual || c == syntax.encap {
            if encap.is_some() {
                return None;
            }
            if c == syntax.encap {
                encap = Some(Vec::new());
            } else if sort[level].is_empty() {
                // "!b", "a!!b" and "@a" have a field that is missing.
                return None;
            } else if c == syntax.actual {
                if in_actual {
                    return None;
                }
                in_actual = true;
            } else {
                level += 1;
                if level == MAX_LEVELS {
                    return None;
                }
                in_actual = false;
            }
        } else {
            target.push(c);
        }
    }

    if sort[0].is_empty() {
        return None;
    }

    let mut encap = encap.unwrap_or_default();
    let range = match encap.first() {
        Some(&c) if c == syntax.range_open => RangeOp::Open,
        Some(&c) if c == syntax.range_close => RangeOp::Close,
        _ => RangeOp::None,
    };
    if range != RangeOp::None {
        encap.remove(0);
    }

    Some(Key {
        sort,
        actual,
        encap,
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_text(text: &str) -> Scanned {
        scan(text.as_bytes(), &Style::default())
    }

    /// The printed levels, the encapsulator and the page of each entry.
    fn summary(text: &str) -> Vec<String> {
        scan_text(text)
            .entries
            .iter()
            .map(|entry| {
                let levels: Vec<String> = (0..entry.depth())
                    .map(|level| {
                        let sort = String::from_utf8_lossy(&entry.sort[level]);
                        let actual = String::from_utf8_lossy(&entry.actual[level]);
                        if actual.is_empty() {
                            sort.into_owned()
                        } else {
                            format!("{sort}@{actual}")
                        }
                    })
                    .collect();
                format!(
                    "{} |{}| {}",
                    levels.join(" ! "),
                    String::from_utf8_lossy(&entry.encap),
                    String::from_utf8_lossy(&entry.page.text)
                )
            })
            .collect()
    }

    #[test]
    fn splits_levels_actual_keys_and_encapsulators() {
        assert_eq!(
            summary("\\indexentry{a@\\textbf{A}!b!c|see{d}}{12}\n\\indexentry{x|(textbf}{iv}\n"),
            ["a@\\textbf{A} ! b ! c |see{d}| 12", "x |textbf| iv"]
        );
        let scanned = scan_text("\\indexentry{x|(}{1}\n\\indexentry{x|)}{2}\n\\indexentry{x}{3}\n");
        let ranges: Vec<RangeOp> = scanned.entries.iter().map(|entry| entry.range).collect();
        assert_eq!(ranges, [RangeOp::Open, RangeOp::Close, RangeOp::None]);
    }

    #[test]
    fn quote_and_escape_take_away_special_meanings() {
        assert_eq!(
            summary(
                "\\indexentry{bang\"!x}{1}\n\\indexentry{quote\"\"d}{2}\n\\indexentry{f\\\"ur}{3}\n\
                 \\indexentry{esc\\!x}{4}\n\\indexentry{dbl\\\\\"!x}{5}\n\\indexentry{br\"{ace}{6}\n\
                 \\indexentry{br\\{ace}{7}\n"
            ),
            [
                "bang!x || 1",
                "quote\"d || 2",
                "f\\\"ur || 3",
                "esc\\ ! x || 4",
                "dbl\\\\!x || 5",
                "br{ace || 6",
                "br\\{ace || 7"
            ]
        );
    }

    #[test]
    fn tolerates_blanks_and_empty_trailing_fields() {
        assert_eq!(
            summary("  \\indexentry {a!} { 2 }\n\\indexentry{b@}{3}\n\\indexentry{c|}{4}\n\n"),
            ["a || 2", "b || 3", "c || 4"]
        );
    }

    #[test]
    fn rejects_malformed_entries() {
        let rejected = [
            "junk \\indexentry{a}{1}",
            "\\INDEXENTRY{a}{1}",
            "\\indexentry{a}{1}{2}",
            "\\indexentry{a}{1} x",
            "\\indexentry{a}{1}\\indexentry{b}{2}",
            "\\indexentry{un{balanced}{1}",
            "\\indexentry{quote at end\"}{1}",
            "\\indexentry{}{1}",
            "\\indexentry{!b}{1}",
            "\\indexentry{@a}{1}",
            "\\indexentry{x!@y}{1}",
            "\\indexentry{a!b!c!d}{1}",
            "\\indexentry{a@b@c}{1}",
            "\\indexentry{a|b|c}{1}",
            "\\indexentry{a|b!c}{1}",
            "\\indexentry{a}{}",
            "\\indexentry{a}",
        ];
        let scanned = scan_text(&rejected.join("\n"));
        assert!(scanned.entries.is_empty());
        assert_eq!(scanned.rejected, rejected.len());
    }
}
