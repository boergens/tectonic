// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! Reading the entries of an `.idx` file.

use crate::{
    page::{Page, PageScanner, Precedence},
    style::Style,
    Options,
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

    /// The numbers of the input lines that are not an entry.
    pub rejected: Vec<usize>,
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

    /// Whether blanks in the keys are compressed.
    compress: bool,

    /// Whether the keys are for German ordering.
    german: bool,
}

impl Syntax {
    fn new(style: &Style, options: &Options) -> Syntax {
        Syntax {
            compress: options.compress_blanks,
            german: options.german_ordering,
            keyword: style.keyword.clone(),
            arg_open: style.arg_open,
            arg_close: style.arg_close,
            quote: style.quote,
            escape: style.escape,
            level: style.level,
            actual: style.actual,
            encap: style.encap,
            range_open: style.range_open,
            range_close: style.range_close,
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
pub(crate) fn scan(data: &[u8], style: &Style, options: &Options) -> Scanned {
    let syntax = Syntax::new(style, options);
    let precedence = if style.from_file {
        Precedence::from_style(&style.page_precedence)
    } else {
        Precedence::default_blocks()
    };
    let mut pages = PageScanner::new(&precedence, &style.page_compositor);

    let mut scanned = Scanned {
        entries: Vec::new(),
        rejected: Vec::new(),
    };
    for (index, line) in data.split(|&c| c == b'\n').enumerate() {
        match scan_line(line, &syntax, &mut pages, index + 1) {
            Line::Blank => {}
            Line::Rejected => scanned.rejected.push(index + 1),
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
///
/// When blanks are compressed, a blank or tab that follows another blank, or
/// that starts a part, is left out, unless it is quoted. Then a blank at the
/// end of a part is taken off, quoted or not.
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
        } else if syntax.compress && matches!(c, b' ' | b'\t') {
            if !matches!(target.last(), None | Some(b' ' | b'\t')) {
                target.push(b' ');
            }
        } else {
            target.push(c);
        }
    }

    if syntax.compress {
        let parts = sort
            .iter_mut()
            .chain(actual.iter_mut())
            .chain(encap.as_mut());
        for part in parts {
            if matches!(part.last(), Some(b' ' | b'\t')) {
                part.pop();
            }
        }
    }

    // A level can only be empty if those below it are. "!b", "a!!b" and "@a"
    // have a field that is missing; "a!" and "a!!" do not.
    let depth = sort.iter().take_while(|key| !key.is_empty()).count();
    let missing =
        (depth..MAX_LEVELS).any(|level| !sort[level].is_empty() || !actual[level].is_empty());
    if depth == 0 || missing {
        return None;
    }

    // German ordering sorts the shorthands for umlauts as the letters that
    // they stand for. The key is still printed as it was written.
    if syntax.german {
        for level in 0..depth {
            let expanded = expand_umlauts(&sort[level]);
            if expanded != sort[level] {
                let written = std::mem::replace(&mut sort[level], expanded);
                if actual[level].is_empty() {
                    actual[level] = written;
                }
            }
        }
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

/// Write the shorthands `"a`, `"o`, `"u` and `"s` out as ae, oe, ue and ss.
fn expand_umlauts(key: &[u8]) -> Vec<u8> {
    let mut expanded = Vec::with_capacity(key.len() + 2);
    let mut index = 0;
    while let Some(&c) = key.get(index) {
        index += 1;
        match key.get(index) {
            Some(&next) if c == b'"' && b"aouAOUs".contains(&next) => {
                expanded.push(next);
                expanded.push(if next == b's' { b's' } else { b'e' });
                index += 1;
            }
            _ => expanded.push(c),
        }
    }
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_text(text: &str) -> Scanned {
        scan(text.as_bytes(), &Style::default(), &Options::default())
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
            summary(
                "  \\indexentry {a!} { 2 }\n\\indexentry{b@}{3}\n\\indexentry{c|}{4}\n\n\
                 \\indexentry{d!!}{5}\n\\indexentry{e!f!}{6}\n\\indexentry{g@!h}{7}\n"
            ),
            [
                "a || 2",
                "b || 3",
                "c || 4",
                "d || 5",
                "e ! f || 6",
                "g ! h || 7"
            ]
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
            "\\indexentry{a!b!!}{1}",
            "\\indexentry{a!!b}{1}",
            "\\indexentry{a@b@c}{1}",
            "\\indexentry{a|b|c}{1}",
            "\\indexentry{a|b!c}{1}",
            "\\indexentry{a}{}",
            "\\indexentry{a}",
        ];
        let scanned = scan_text(&rejected.join("\n"));
        assert!(scanned.entries.is_empty());
        assert_eq!(scanned.rejected, (1..=rejected.len()).collect::<Vec<_>>());
    }
}
