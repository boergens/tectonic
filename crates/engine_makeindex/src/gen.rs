// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! Writing the sorted entries as an `.ind` file.

use crate::{
    page::Page,
    scan::{Entry, RangeOp},
    sort::compare_keys,
    style::Style,
};

/// The output of one run.
pub(crate) struct Generated {
    pub ind: Vec<u8>,
    pub warnings: usize,
}

/// The groups that `group_skip` separates and that headings name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Group {
    Symbols,
    Numbers,
    /// A lowercase letter, or the first byte of a key that starts with
    /// neither a letter, a digit nor a punctuation character.
    Other(u8),
}

fn group_of(key: &[u8]) -> Group {
    match key.first() {
        Some(c) if c.is_ascii_digit() => {
            if key.iter().all(u8::is_ascii_digit) {
                Group::Numbers
            } else {
                Group::Symbols
            }
        }
        Some(c) if c.is_ascii_punctuation() => Group::Symbols,
        Some(c) => Group::Other(c.to_ascii_lowercase()),
        None => Group::Symbols,
    }
}

/// The output and the length of its last line, which decides where the page
/// lists wrap.
struct Writer<'a> {
    out: Vec<u8>,
    column: usize,
    style: &'a Style,
}

impl Writer<'_> {
    fn put(&mut self, text: &[u8]) {
        self.out.extend_from_slice(text);
        match text.iter().rposition(|&c| c == b'\n') {
            Some(newline) => self.column = text.len() - newline - 1,
            None => self.column += text.len(),
        }
    }

    /// Write one element of a page list, on a new line if the current one
    /// would reach `line_max`.
    fn put_page(&mut self, text: &[u8]) {
        if self.column + text.len() >= self.style.line_max {
            self.out.push(b'\n');
            self.out
                .extend_from_slice(self.style.indent_space.as_bytes());
            self.column = self.style.indent_length;
        }
        self.put(text);
    }
}

/// Write the index for entries in sorted order.
pub(crate) fn generate(entries: &[Entry], style: &Style) -> Generated {
    let mut writer = Writer {
        out: Vec::new(),
        column: 0,
        style,
    };
    let mut warnings = 0;
    if entries.is_empty() {
        // makeindex writes no file at all.
        return Generated {
            ind: writer.out,
            warnings,
        };
    }
    writer.put(style.preamble.as_bytes());

    let mut previous: Option<&Entry> = None;
    let mut start = 0;
    while start < entries.len() {
        let entry = &entries[start];
        let end = start
            + entries[start..]
                .iter()
                .take_while(|other| other.same_key(entry))
                .count();

        // The first level at which this item differs from the one before.
        let changed = match previous {
            None => 0,
            Some(previous) => (0..entry.depth())
                .find(|&level| {
                    entry.sort[level] != previous.sort[level]
                        || entry.actual[level] != previous.actual[level]
                })
                .unwrap_or(0),
        };

        if changed == 0 {
            let group = group_of(&entry.sort[0]);
            let previous_group = previous.map(|previous| group_of(&previous.sort[0]));
            if previous_group != Some(group) {
                if previous.is_some() {
                    writer.put(style.group_skip.as_bytes());
                }
                if let Some(heading) = heading(group, style) {
                    writer.put(&heading);
                }
            }
        }

        for level in changed..entry.depth() {
            // An item that follows another one of its level has a sibling
            // before it. Otherwise it is the first below its parent, which
            // has page numbers only if it is the item before.
            let has_sibling =
                level == changed && previous.is_some_and(|previous| previous.depth() > level);
            let parent_has_pages =
                level == changed && previous.is_some_and(|previous| previous.depth() == level);
            let item = match (level, has_sibling, parent_has_pages) {
                (0, _, _) => &style.item_0,
                (1, true, _) => &style.item_1,
                (1, false, true) => &style.item_01,
                (1, false, false) => &style.item_x1,
                (_, true, _) => &style.item_2,
                (_, false, true) => &style.item_12,
                (_, false, false) => &style.item_x2,
            };
            writer.put(item.as_bytes());
            writer.put(entry.display(level));
        }

        let pages = page_list(&entries[start..end], style, &mut warnings);
        if !pages.is_empty() {
            let delimiter = match entry.depth() {
                1 => &style.delim_0,
                2 => &style.delim_1,
                _ => &style.delim_2,
            };
            writer.put(delimiter.as_bytes());
            for (index, page) in pages.iter().enumerate() {
                if index > 0 {
                    writer.put(style.delim_n.as_bytes());
                }
                writer.put_page(page);
            }
            writer.put(style.delim_t.as_bytes());
        }

        previous = Some(entry);
        start = end;
    }

    writer.put(style.postamble.as_bytes());
    Generated {
        ind: writer.out,
        warnings,
    }
}

fn heading(group: Group, style: &Style) -> Option<Vec<u8>> {
    if style.headings_flag == 0 {
        return None;
    }
    let upper = style.headings_flag > 0;
    let name = match group {
        Group::Symbols if upper => style.symhead_positive.clone().into_bytes(),
        Group::Symbols => style.symhead_negative.clone().into_bytes(),
        Group::Numbers if upper => style.numhead_positive.clone().into_bytes(),
        Group::Numbers => style.numhead_negative.clone().into_bytes(),
        Group::Other(c) if upper => vec![c.to_ascii_uppercase()],
        Group::Other(c) => vec![c],
    };
    let mut heading = style.heading_prefix.clone().into_bytes();
    heading.extend(name);
    heading.extend(style.heading_suffix.as_bytes());
    Some(heading)
}

/// Pages that are printed as one element of a page list: a single page, two
/// pages that follow each other, or a range.
struct Run<'a> {
    first: &'a Page,
    last: &'a Page,
    encap: &'a [u8],
    /// Inside an explicit range that hasn't been closed.
    open: bool,
    /// An explicit range in the run has been closed or has taken in a page,
    /// so the run is printed as a range even if it has only two pages.
    explicit: bool,
}

/// Turn the entries of one item, in sorted order, into the elements of its
/// page list.
fn page_list(entries: &[Entry], style: &Style, warnings: &mut usize) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let mut run: Option<Run> = None;
    let mut previous: Option<&Entry> = None;

    // The entries come sorted by page, and as in the input for one page.
    // There, they are ordered by encapsulator, except that the range
    // operators stay where the input has them among the others: makeindex
    // gives them no place of their own.
    let mut ordered: Vec<&Entry> = Vec::with_capacity(entries.len());
    let mut rest = entries;
    while let Some(first) = rest.first() {
        let end = rest
            .iter()
            .take_while(|entry| entry.page.same_as(&first.page))
            .count();
        let (page, tail) = rest.split_at(end);
        rest = tail;

        let mut plain: Vec<&Entry> = page
            .iter()
            .filter(|entry| entry.range == RangeOp::None)
            .collect();
        plain.sort_by(|a, b| compare_keys(&a.encap, &b.encap));
        let mut plain = plain.into_iter();
        for entry in page {
            if entry.range == RangeOp::None {
                ordered.extend(plain.next());
            } else {
                ordered.push(entry);
            }
        }
    }

    for entry in ordered {
        let mut op = entry.range;
        let before = previous.replace(entry);

        if let Some(current) = run.as_mut().filter(|run| run.open) {
            if op == RangeOp::Open {
                // A range is already open: this operator is ignored.
                *warnings += 1;
                continue;
            }

            // A range can't go on to another type of numbering than that of
            // the entry before, nor to another chapter or section.
            let breaks = before.is_some_and(|before| !before.page.same_numbering(&entry.page))
                || !current.last.same_section(&entry.page);
            if breaks {
                *warnings += 1;
                list.push(flush(current, style));
                run = Some(Run {
                    first: &entry.page,
                    last: &entry.page,
                    encap: &entry.encap,
                    open: op != RangeOp::Close,
                    explicit: false,
                });
                continue;
            }

            // The range reaches at least this page. An entry inside it that
            // has its own encapsulator is also printed.
            current.last = &entry.page;
            current.explicit = true;
            if op == RangeOp::Close {
                current.open = false;
            } else if !entry.encap.is_empty() && entry.encap != current.encap {
                *warnings += 1;
                list.push(encapsulate(&entry.page.text, &entry.encap, style));
            }
            continue;
        }

        if op == RangeOp::Close {
            // There is no range to close: it is an ordinary page.
            *warnings += 1;
            op = RangeOp::None;
        }

        if let Some(current) = &mut run {
            if current.encap == entry.encap {
                let same_page = current.last.same_as(&entry.page);
                if same_page || current.last.precedes(&entry.page) {
                    if !same_page {
                        current.last = &entry.page;
                    }
                    current.open = op == RangeOp::Open;
                    continue;
                }
            } else if current.last.same_as(&entry.page) {
                // Two encapsulators for one page.
                *warnings += 1;
            }
            list.push(flush(current, style));
        }

        run = Some(Run {
            first: &entry.page,
            last: &entry.page,
            encap: &entry.encap,
            open: op == RangeOp::Open,
            explicit: false,
        });
    }

    if let Some(run) = &run {
        if run.open {
            *warnings += 1;
        }
        list.push(flush(run, style));
    }
    list
}

/// The page list element for a finished run.
fn flush(run: &Run, style: &Style) -> Vec<u8> {
    let first = &run.first.text;
    let last = &run.last.text;

    if run.first.same_as(run.last) {
        return encapsulate(first, run.encap, style);
    }

    let two_pages = run.first.precedes(run.last);
    if two_pages && !run.explicit && style.suffix_2p.is_empty() {
        // Two pages that follow each other are not a range, but they stay
        // together on a line and inside one encapsulator.
        let mut both = first.clone();
        both.extend(style.delim_n.as_bytes());
        both.extend(last);
        return encapsulate(&both, run.encap, style);
    }

    let mut range = first.clone();
    if two_pages && !style.suffix_2p.is_empty() {
        range.extend(style.suffix_2p.as_bytes());
    } else if !two_pages && !style.suffix_mp.is_empty() {
        range.extend(style.suffix_mp.as_bytes());
    } else {
        range.extend(style.delim_r.as_bytes());
        range.extend(last);
    }
    encapsulate(&range, run.encap, style)
}

/// Put the encapsulating command around a page or a range.
fn encapsulate(pages: &[u8], encap: &[u8], style: &Style) -> Vec<u8> {
    if encap.is_empty() {
        return pages.to_vec();
    }
    let mut out = style.encap_prefix.clone().into_bytes();
    out.extend(encap);
    out.extend(style.encap_infix.as_bytes());
    out.extend(pages);
    out.extend(style.encap_suffix.as_bytes());
    out
}
