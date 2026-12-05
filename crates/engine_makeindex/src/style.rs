// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! Style files: the syntax of the input and the format of the output.

/// The settings of a makeindex style, with makeindex's defaults.
#[derive(Clone, Debug)]
pub(crate) struct Style {
    // How the input is written.
    pub keyword: Vec<u8>,
    pub arg_open: u8,
    pub arg_close: u8,
    pub range_open: u8,
    pub range_close: u8,
    pub level: u8,
    pub actual: u8,
    pub encap: u8,
    pub quote: u8,
    pub escape: u8,
    pub page_compositor: Vec<u8>,

    // How the output is written.
    pub preamble: Vec<u8>,
    pub postamble: Vec<u8>,
    pub group_skip: Vec<u8>,
    pub headings_flag: i64,
    pub heading_prefix: Vec<u8>,
    pub heading_suffix: Vec<u8>,
    pub symhead_positive: Vec<u8>,
    pub symhead_negative: Vec<u8>,
    pub numhead_positive: Vec<u8>,
    pub numhead_negative: Vec<u8>,
    pub item_0: Vec<u8>,
    pub item_1: Vec<u8>,
    pub item_2: Vec<u8>,
    pub item_01: Vec<u8>,
    pub item_x1: Vec<u8>,
    pub item_12: Vec<u8>,
    pub item_x2: Vec<u8>,
    pub delim_0: Vec<u8>,
    pub delim_1: Vec<u8>,
    pub delim_2: Vec<u8>,
    pub delim_n: Vec<u8>,
    pub delim_r: Vec<u8>,
    pub delim_t: Vec<u8>,
    pub encap_prefix: Vec<u8>,
    pub encap_infix: Vec<u8>,
    pub encap_suffix: Vec<u8>,
    pub page_precedence: Vec<u8>,
    pub line_max: usize,
    pub indent_space: Vec<u8>,
    pub indent_length: usize,
    pub suffix_2p: Vec<u8>,
    pub suffix_3p: Vec<u8>,
    pub suffix_mp: Vec<u8>,

    /// Whether this is the style of a style file. Without one, makeindex
    /// doesn't order the types of page numbers by `page_precedence`.
    pub from_file: bool,

    /// How many specifiers of the style file were not understood.
    pub errors: usize,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            keyword: b"\\indexentry".to_vec(),
            arg_open: b'{',
            arg_close: b'}',
            range_open: b'(',
            range_close: b')',
            level: b'!',
            actual: b'@',
            encap: b'|',
            quote: b'"',
            escape: b'\\',
            page_compositor: b"-".to_vec(),

            preamble: b"\\begin{theindex}\n".to_vec(),
            postamble: b"\n\n\\end{theindex}\n".to_vec(),
            group_skip: b"\n\n  \\indexspace\n".to_vec(),
            headings_flag: 0,
            heading_prefix: Vec::new(),
            heading_suffix: Vec::new(),
            symhead_positive: b"Symbols".to_vec(),
            symhead_negative: b"symbols".to_vec(),
            numhead_positive: b"Numbers".to_vec(),
            numhead_negative: b"numbers".to_vec(),
            item_0: b"\n  \\item ".to_vec(),
            item_1: b"\n    \\subitem ".to_vec(),
            item_2: b"\n      \\subsubitem ".to_vec(),
            item_01: b"\n    \\subitem ".to_vec(),
            item_x1: b"\n    \\subitem ".to_vec(),
            item_12: b"\n      \\subsubitem ".to_vec(),
            item_x2: b"\n      \\subsubitem ".to_vec(),
            delim_0: b", ".to_vec(),
            delim_1: b", ".to_vec(),
            delim_2: b", ".to_vec(),
            delim_n: b", ".to_vec(),
            delim_r: b"--".to_vec(),
            delim_t: Vec::new(),
            encap_prefix: b"\\".to_vec(),
            encap_infix: b"{".to_vec(),
            encap_suffix: b"}".to_vec(),
            page_precedence: b"rnaRA".to_vec(),
            line_max: 72,
            indent_space: b"\t\t".to_vec(),
            indent_length: 16,
            suffix_2p: Vec::new(),
            suffix_3p: Vec::new(),
            suffix_mp: Vec::new(),

            from_file: false,
            errors: 0,
        }
    }
}

/// Where the value of a specifier goes.
enum Attribute<'a> {
    String(&'a mut Vec<u8>),
    Char(&'a mut u8),
    Number(&'a mut i64),
    Size(&'a mut usize),
    /// A string that is accepted and not used: the starting page number of
    /// the index can't be set here.
    Unused,
}

impl Style {
    fn attribute(&mut self, specifier: &[u8]) -> Option<Attribute<'_>> {
        use Attribute::*;
        Some(match specifier {
            b"keyword" => String(&mut self.keyword),
            b"arg_open" => Char(&mut self.arg_open),
            b"arg_close" => Char(&mut self.arg_close),
            b"range_open" => Char(&mut self.range_open),
            b"range_close" => Char(&mut self.range_close),
            b"level" => Char(&mut self.level),
            b"actual" => Char(&mut self.actual),
            b"encap" => Char(&mut self.encap),
            b"quote" => Char(&mut self.quote),
            b"escape" => Char(&mut self.escape),
            b"page_compositor" => String(&mut self.page_compositor),
            b"preamble" => String(&mut self.preamble),
            b"postamble" => String(&mut self.postamble),
            b"setpage_prefix" | b"setpage_suffix" => Unused,
            b"group_skip" => String(&mut self.group_skip),
            b"headings_flag" => Number(&mut self.headings_flag),
            b"heading_prefix" => String(&mut self.heading_prefix),
            b"heading_suffix" => String(&mut self.heading_suffix),
            b"symhead_positive" => String(&mut self.symhead_positive),
            b"symhead_negative" => String(&mut self.symhead_negative),
            b"numhead_positive" => String(&mut self.numhead_positive),
            b"numhead_negative" => String(&mut self.numhead_negative),
            b"item_0" => String(&mut self.item_0),
            b"item_1" => String(&mut self.item_1),
            b"item_2" => String(&mut self.item_2),
            b"item_01" => String(&mut self.item_01),
            b"item_x1" => String(&mut self.item_x1),
            b"item_12" => String(&mut self.item_12),
            b"item_x2" => String(&mut self.item_x2),
            b"delim_0" => String(&mut self.delim_0),
            b"delim_1" => String(&mut self.delim_1),
            b"delim_2" => String(&mut self.delim_2),
            b"delim_n" => String(&mut self.delim_n),
            b"delim_r" => String(&mut self.delim_r),
            b"delim_t" => String(&mut self.delim_t),
            b"encap_prefix" => String(&mut self.encap_prefix),
            b"encap_infix" => String(&mut self.encap_infix),
            b"encap_suffix" => String(&mut self.encap_suffix),
            b"page_precedence" => String(&mut self.page_precedence),
            b"line_max" => Size(&mut self.line_max),
            b"indent_space" => String(&mut self.indent_space),
            b"indent_length" => Size(&mut self.indent_length),
            b"suffix_2p" => String(&mut self.suffix_2p),
            b"suffix_3p" => String(&mut self.suffix_3p),
            b"suffix_mp" => String(&mut self.suffix_mp),
            _ => return None,
        })
    }

    /// Read a style file.
    ///
    /// It is a list of specifiers, each followed by its value: a string in
    /// double quotes, a character in single quotes or a number. Blanks and
    /// line ends separate them, and `%` starts a comment. A specifier that
    /// isn't known, or whose value isn't of its kind, is skipped with the
    /// rest of its line.
    pub(crate) fn parse(data: &[u8]) -> Style {
        let mut style = Style {
            from_file: true,
            ..Style::default()
        };
        let mut rest = data;

        loop {
            skip_blanks_and_comments(&mut rest);
            if rest.is_empty() {
                break;
            }
            let end = rest
                .iter()
                .position(u8::is_ascii_whitespace)
                .unwrap_or(rest.len());
            let specifier = rest[..end].to_ascii_lowercase();
            rest = &rest[end..];

            let attribute = style.attribute(&specifier);
            let done = match attribute {
                Some(attribute) => {
                    skip_blanks_and_comments(&mut rest);
                    match attribute {
                        Attribute::String(target) => {
                            take_string(&mut rest).map(|value| *target = value)
                        }
                        Attribute::Unused => take_string(&mut rest).map(|_| ()),
                        Attribute::Char(target) => {
                            take_char(&mut rest).map(|value| *target = value)
                        }
                        Attribute::Number(target) => {
                            take_number(&mut rest).map(|value| *target = value)
                        }
                        Attribute::Size(target) => take_number(&mut rest)
                            .map(|value| *target = usize::try_from(value).unwrap_or(0)),
                    }
                }
                None => None,
            };

            if done.is_none() {
                style.errors += 1;
                let line_end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
                rest = &rest[line_end..];
            }
        }

        style
    }
}

fn skip_blanks_and_comments(rest: &mut &[u8]) {
    loop {
        match rest.first() {
            Some(c) if c.is_ascii_whitespace() => *rest = &rest[1..],
            Some(b'%') => {
                let line_end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
                *rest = &rest[line_end..];
            }
            _ => break,
        }
    }
}

/// A string in double quotes. A backslash makes `n` a line end and `t` a
/// tab, and stands for nothing before any other character. The string can go
/// over several lines.
fn take_string(rest: &mut &[u8]) -> Option<Vec<u8>> {
    if rest.first() != Some(&b'"') {
        return None;
    }
    let mut value = Vec::new();
    let mut index = 1;
    loop {
        match *rest.get(index)? {
            b'"' => break,
            b'\\' => {
                index += 1;
                value.push(match *rest.get(index)? {
                    b'n' => b'\n',
                    b't' => b'\t',
                    c => c,
                });
            }
            c => value.push(c),
        }
        index += 1;
    }
    *rest = &rest[index + 1..];
    Some(value)
}

/// A character in single quotes, after a backslash if it is one itself or
/// a single quote.
fn take_char(rest: &mut &[u8]) -> Option<u8> {
    if rest.first() != Some(&b'\'') {
        return None;
    }
    let (value, end) = match *rest.get(1)? {
        b'\\' => (*rest.get(2)?, 3),
        c => (c, 2),
    };
    if rest.get(end) != Some(&b'\'') {
        return None;
    }
    *rest = &rest[end + 1..];
    Some(value)
}

fn take_number(rest: &mut &[u8]) -> Option<i64> {
    let sign = usize::from(matches!(rest.first(), Some(b'-' | b'+')));
    let digits = rest[sign..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let text = std::str::from_utf8(&rest[..sign + digits]).ok()?;
    let value = text.parse().ok()?;
    *rest = &rest[sign + digits..];
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::Style;

    #[test]
    fn strings_take_few_escapes() {
        let style = Style::parse(
            br#"
delim_0 "\{\\glossaryentrynumbers\{\relax "
postamble "\%\n"
preamble "A\xB\tC\"D
E"
"#,
        );
        assert_eq!(style.delim_0, b"{\\glossaryentrynumbers{relax ");
        assert_eq!(style.postamble, b"%\n");
        assert_eq!(style.preamble, b"AxB\tC\"D\nE");
        assert_eq!(style.errors, 0);
    }

    #[test]
    fn values_can_follow_on_the_line_or_after_it() {
        let style = Style::parse(
            b"% A comment.\nquote '%'\npreamble\n\n  \"P\"% a comment\npostamble \"Q\" group_skip \"\\n\"\n\
              ACTUAL '\\\\' Level '\\'' headings_flag -1 line_max 40\n",
        );
        assert_eq!(style.quote, b'%');
        assert_eq!(style.preamble, b"P");
        assert_eq!(style.postamble, b"Q");
        assert_eq!(style.group_skip, b"\n");
        assert_eq!(style.actual, b'\\');
        assert_eq!(style.level, b'\'');
        assert_eq!(style.headings_flag, -1);
        assert_eq!(style.line_max, 40);
        assert!(style.from_file);
        assert_eq!(style.errors, 0);
    }

    #[test]
    fn what_is_not_understood_is_skipped_with_its_line() {
        let style = Style::parse(
            b"lethead_flag 1\nunknown \"x\" delim_0 \"lost\"\ndelim_1 'x'\nlevel \"!\"\ndelim_2 \"kept\"\n",
        );
        assert_eq!(style.errors, 4);
        assert_eq!(style.delim_0, b", ");
        assert_eq!(style.delim_1, b", ");
        assert_eq!(style.level, b'!');
        assert_eq!(style.delim_2, b"kept");
    }
}
