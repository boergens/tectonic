// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! Page numbers: their types, their values and their order.
//!
//! makeindex puts the fields of all page numbers on one line of integers.
//! Each type of numbering has a block of that line, and the blocks come in
//! the order of the `page_precedence` style specifier. Two fields are the same
//! page, or follow one another, when their integers say so. The observable
//! behavior of makeindex 2.17 is reproduced here, including that of its
//! default blocks, which are not the ones that the default `page_precedence`
//! gives when a style file spells it out.

use std::cmp::Ordering;

/// The most fields that a composite page number such as `II-12` may have.
const MAX_FIELDS: usize = 10;

/// The size of the block of roman and of arabic numbers.
const NUMBER_BLOCK: u64 = 10_000;

/// The size of the block of alphabetic numbers.
const ALPHA_BLOCK: u64 = 26;

/// The kinds of numbering that one field of a page number can use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PageType {
    RomanLower,
    RomanUpper,
    Arabic,
    AlphaLower,
    AlphaUpper,
}

impl PageType {
    const ALL: [PageType; 5] = [
        PageType::RomanLower,
        PageType::RomanUpper,
        PageType::Arabic,
        PageType::AlphaLower,
        PageType::AlphaUpper,
    ];

    /// The letter that stands for this type in `page_precedence`.
    fn letter(self) -> u8 {
        match self {
            PageType::RomanLower => b'r',
            PageType::RomanUpper => b'R',
            PageType::Arabic => b'n',
            PageType::AlphaLower => b'a',
            PageType::AlphaUpper => b'A',
        }
    }

    fn block(self) -> u64 {
        match self {
            PageType::AlphaLower | PageType::AlphaUpper => ALPHA_BLOCK,
            _ => NUMBER_BLOCK,
        }
    }
}

/// Where the block of each page type starts.
#[derive(Clone, Debug)]
pub(crate) struct Precedence {
    /// Indexed like [`PageType::ALL`]. A type without a block is not allowed.
    starts: [Option<u64>; 5],
}

impl Precedence {
    /// The blocks that makeindex uses when no style file sets
    /// `page_precedence`: both kinds of roman numbers come first, and the
    /// lowercase letters start 26 above the arabic numbers, so that `a` is
    /// the same page as 26.
    pub fn default_blocks() -> Precedence {
        Precedence {
            starts: [
                Some(0),
                Some(10_000),
                Some(20_000),
                Some(20_026),
                Some(30_026),
            ],
        }
    }

    /// The blocks for an explicit `page_precedence` string: one block after
    /// the other in the order of its letters.
    pub fn from_style(precedence: &[u8]) -> Precedence {
        let mut starts = [None; 5];
        let mut next = 0;
        for &letter in precedence {
            let Some(index) = PageType::ALL.iter().position(|t| t.letter() == letter) else {
                continue;
            };
            if starts[index].is_none() {
                starts[index] = Some(next);
                next += PageType::ALL[index].block();
            }
        }
        Precedence { starts }
    }

    fn start(&self, page_type: PageType) -> Option<u64> {
        let index = PageType::ALL.iter().position(|&t| t == page_type).unwrap();
        self.starts[index]
    }
}

/// A page number: the integer of each of its fields, and the text to print.
#[derive(Clone, Debug)]
pub(crate) struct Page {
    /// The type of the first field. A range does not go from one type to
    /// another.
    page_type: PageType,
    numbers: Vec<u64>,
    pub text: Vec<u8>,
}

impl Page {
    /// Order two page numbers field by field. A number comes before the
    /// longer numbers that start with it.
    pub fn compare(&self, other: &Page) -> Ordering {
        self.numbers.cmp(&other.numbers)
    }

    /// Whether the two are the same page, however they are written.
    pub fn same_as(&self, other: &Page) -> bool {
        self.numbers == other.numbers
    }

    /// How many pages `other` is after this one, if it is of the same type
    /// and has the same fields but for a higher last one.
    pub fn distance_to(&self, other: &Page) -> Option<u64> {
        let (last, start) = self.numbers.split_last()?;
        let (other_last, other_start) = other.numbers.split_last()?;
        if self.page_type == other.page_type && start == other_start {
            other_last.checked_sub(*last)
        } else {
            None
        }
    }

    /// Whether `other` is the page right after this one.
    pub fn precedes(&self, other: &Page) -> bool {
        self.distance_to(other) == Some(1)
    }

    /// Whether the two use the same type of numbering.
    pub fn same_numbering(&self, other: &Page) -> bool {
        self.page_type == other.page_type
    }

    /// Whether the two differ at most in their last field, as the pages of
    /// one chapter or section do.
    pub fn same_section(&self, other: &Page) -> bool {
        self.numbers.len() == other.numbers.len()
            && self.numbers[..self.numbers.len() - 1] == other.numbers[..other.numbers.len() - 1]
    }
}

/// Reads page numbers in the order of the input file.
///
/// A single letter such as `c` can be a roman numeral or an alphabetic page
/// number. For the first field, makeindex decides by the type of the first
/// field of the page number that it read just before, so this has to see the
/// pages in the same order.
pub(crate) struct PageScanner<'a> {
    precedence: &'a Precedence,
    compositor: &'a [u8],
    previous: Option<PageType>,
}

impl<'a> PageScanner<'a> {
    pub fn new(precedence: &'a Precedence, compositor: &'a [u8]) -> Self {
        PageScanner {
            precedence,
            compositor,
            previous: None,
        }
    }

    /// Parse the page argument of an index entry. `None` rejects the entry.
    pub fn scan(&mut self, argument: &[u8]) -> Option<Page> {
        // Blanks may surround the number, but not be inside it.
        let start = argument.iter().position(|c| !is_blank(*c))?;
        let end = argument.iter().rposition(|c| !is_blank(*c))? + 1;
        let text = &argument[start..end];

        // A page number that starts with a digit counts as an arabic one for
        // the next page even if it is then rejected.
        if text[0].is_ascii_digit() {
            self.previous = Some(PageType::Arabic);
        }
        if text.iter().any(|c| is_blank(*c)) {
            return None;
        }

        let mut page_type = None;
        let mut numbers = Vec::new();
        let mut rest = text;
        loop {
            let end = if self.compositor.is_empty() {
                None
            } else {
                rest.windows(self.compositor.len())
                    .position(|w| w == self.compositor)
            };
            if numbers.len() == MAX_FIELDS {
                return None;
            }
            let context = if numbers.is_empty() {
                self.previous
            } else {
                None
            };
            let (field_type, value) = scan_field(&rest[..end.unwrap_or(rest.len())], context)?;
            if numbers.is_empty() {
                self.previous = Some(field_type);
                page_type = Some(field_type);
            }
            numbers.push(self.precedence.start(field_type)? + value);
            match end {
                Some(end) => rest = &rest[end + self.compositor.len()..],
                None => break,
            }
        }

        Some(Page {
            page_type: page_type?,
            numbers,
            text: text.to_vec(),
        })
    }
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t')
}

/// Type one field and give its value within the block of its type.
fn scan_field(field: &[u8], previous: Option<PageType>) -> Option<(PageType, u64)> {
    let first = *field.first()?;
    if first.is_ascii_digit() {
        if !field.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let value = field.iter().fold(0u64, |value, digit| {
            value
                .saturating_mul(10)
                .saturating_add(u64::from(digit - b'0'))
        });
        Some((PageType::Arabic, value))
    } else if field.iter().all(u8::is_ascii_lowercase) {
        Some(scan_letters(
            field,
            previous,
            PageType::RomanLower,
            PageType::AlphaLower,
        ))
    } else if field.iter().all(u8::is_ascii_uppercase) {
        Some(scan_letters(
            field,
            previous,
            PageType::RomanUpper,
            PageType::AlphaUpper,
        ))
    } else {
        None
    }
}

/// Type a field of letters of one case. Letters that aren't all roman
/// digits are alphabetic, with the value of the first letter. Several roman
/// digits are a roman numeral. A single roman digit follows the page before
/// it if that was roman or alphabetic in the same case; otherwise `i`, `v`
/// and `x` are roman and `l`, `c`, `d` and `m` are alphabetic.
fn scan_letters(
    field: &[u8],
    previous: Option<PageType>,
    roman: PageType,
    alpha: PageType,
) -> (PageType, u64) {
    let alpha_value = u64::from(field[0].to_ascii_lowercase() - b'a');
    let Some(roman_value) = roman_value(field) else {
        return (alpha, alpha_value);
    };

    let is_roman = if field.len() > 1 || previous == Some(roman) {
        true
    } else if previous == Some(alpha) {
        false
    } else {
        matches!(field[0].to_ascii_lowercase(), b'i' | b'v' | b'x')
    };

    if is_roman {
        (roman, roman_value)
    } else {
        (alpha, alpha_value)
    }
}

/// The value of a roman numeral: a digit that is smaller than the one after
/// it is subtracted, and the string needs no other form (`iiii` is 4).
fn roman_value(numeral: &[u8]) -> Option<u64> {
    let digit = |c: u8| {
        Some(match c.to_ascii_lowercase() {
            b'i' => 1,
            b'v' => 5,
            b'x' => 10,
            b'l' => 50,
            b'c' => 100,
            b'd' => 500,
            b'm' => 1000,
            _ => return None,
        })
    };

    let mut total = 0i64;
    for (index, &c) in numeral.iter().enumerate() {
        let value: i64 = digit(c)?;
        let next = numeral.get(index + 1).and_then(|&c| digit(c));
        if next.is_some_and(|next| value < next) {
            total -= value;
        } else {
            total += value;
        }
    }
    Some(total.max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_all(precedence: &Precedence, pages: &[&str]) -> Vec<Option<Page>> {
        let mut scanner = PageScanner::new(precedence, b"-");
        pages
            .iter()
            .map(|page| scanner.scan(page.as_bytes()))
            .collect()
    }

    fn sorted(precedence: &Precedence, pages: &[&str]) -> Vec<String> {
        let mut pages: Vec<Page> = scan_all(precedence, pages).into_iter().flatten().collect();
        pages.sort_by(|a, b| a.compare(b));
        pages
            .iter()
            .map(|page| String::from_utf8(page.text.clone()).unwrap())
            .collect()
    }

    #[test]
    fn roman_numerals_subtract_smaller_digits() {
        assert_eq!(roman_value(b"iv"), Some(4));
        assert_eq!(roman_value(b"iiii"), Some(4));
        assert_eq!(roman_value(b"iix"), Some(10));
        assert_eq!(roman_value(b"MCMXCIX"), Some(1999));
        assert_eq!(roman_value(b"ib"), None);
    }

    #[test]
    fn a_single_letter_follows_the_page_before_it() {
        let blocks = Precedence::default_blocks();
        let types = |pages: &[&str]| -> Vec<PageType> {
            scan_all(&blocks, pages)
                .into_iter()
                .map(|page| page.unwrap().page_type)
                .collect()
        };
        use PageType::*;

        assert_eq!(
            types(&["7", "i", "c", "ii", "c", "b", "i"]),
            [Arabic, RomanLower, RomanLower, RomanLower, RomanLower, AlphaLower, AlphaLower]
        );
        assert_eq!(
            types(&["7", "c", "i", "II", "C", "B", "X", "cc"]),
            [
                Arabic, AlphaLower, AlphaLower, RomanUpper, RomanUpper, AlphaUpper, AlphaUpper,
                RomanLower
            ]
        );
        // The first field of a composite number is what counts, and a
        // rejected number that starts with a digit counts as arabic.
        assert_eq!(
            types(&["i-1", "c", "1-i", "c"])[1..],
            [RomanLower, Arabic, AlphaLower]
        );
        let pages = scan_all(&blocks, &["ii", "1.5", "c"]);
        assert!(pages[1].is_none());
        assert_eq!(pages[2].as_ref().unwrap().page_type, AlphaLower);
    }

    #[test]
    fn default_blocks_put_roman_first_and_letters_among_arabic() {
        let blocks = Precedence::default_blocks();
        assert_eq!(
            sorted(
                &blocks,
                &["2", "b", "B", "II", "ii", "1-1", "1", "1-i", "100"]
            ),
            ["ii", "II", "1", "1-i", "1-1", "2", "b", "100", "B"]
        );
        let pages = scan_all(&blocks, &["a", "26", "25", "27", "012", "12"]);
        let page = |index: usize| pages[index].as_ref().unwrap();
        assert!(page(0).same_as(page(1)));
        assert!(page(2).precedes(page(1)) && !page(2).precedes(page(0)));
        assert!(page(4).same_as(page(5)));
    }

    #[test]
    fn explicit_precedence_orders_the_blocks() {
        let blocks = Precedence::from_style(b"rnaRA");
        assert_eq!(
            sorted(&blocks, &["2", "b", "B", "II", "ii", "100"]),
            ["ii", "2", "100", "b", "II", "B"]
        );
        // A type that the style leaves out is not a page number.
        let blocks = Precedence::from_style(b"rn");
        assert_eq!(sorted(&blocks, &["2", "b", "II", "ii"]), ["ii", "2"]);
    }

    #[test]
    fn malformed_pages_are_rejected() {
        let blocks = Precedence::default_blocks();
        let pages = [
            "",
            "1.5",
            "12a",
            "3-",
            "-3",
            "Iv",
            "1 2",
            "1-2-3-4-5-6-7-8-9-10-11",
        ];
        assert!(scan_all(&blocks, &pages).iter().all(Option::is_none));
        let pages = scan_all(&blocks, &[" 26 ", "1-2-3-4-5-6-7-8-9-10"]);
        assert_eq!(pages[0].as_ref().unwrap().text, b"26");
        assert!(pages[1].is_some());
    }
}
