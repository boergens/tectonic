// Copyright 2025-2026 the Tectonic Project
// Licensed under the MIT License.

//! A pure-Rust implementation of the `makeindex` index processor.
//!
//! This crate is independent of Tectonic's I/O stack: it takes the bytes of
//! an `.idx` file and of an optional `.ist` style file, and returns those of
//! the `.ind` file and of a transcript. The Tectonic driver decides when to
//! run it and where the files are.
//!
//! The aim is to write what makeindex 2.17 writes, byte for byte. The
//! implementation is a clean-room one: it is based on the manual of makeindex
//! and on the output of the program for inputs made for the purpose, and not
//! on its source code. See `README.md` for what is covered, and for the
//! inputs where the result differs on purpose.

mod gen;
mod page;
mod scan;
mod sort;
mod style;

use anyhow::{bail, Result};

/// The engine used to run makeindex-style index processing.
///
/// Its settings are the command-line options of makeindex that change the
/// result.
#[derive(Clone, Debug, Default)]
pub struct MakeindexEngine {
    options: Options,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Options {
    pub letter_ordering: bool,
    pub compress_blanks: bool,
    pub explicit_ranges_only: bool,
    pub german_ordering: bool,
}

/// The result of one makeindex run.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MakeindexOutcome {
    /// The generated `.ind` (or `.nls`) file contents. Empty if no entry was
    /// accepted.
    pub ind: Vec<u8>,

    /// The generated `.ilg` transcript.
    pub ilg: Vec<u8>,

    /// The number of entries accepted from the input.
    pub accepted: usize,

    /// The number of input lines that are not an entry that makeindex
    /// accepts. They are left out of the index.
    pub rejected: usize,

    /// The number of problems with the pages of an item, such as a range
    /// that is opened and never closed.
    pub warnings: usize,
}

impl MakeindexEngine {
    /// Create a new engine instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Order the entries letter by letter, where a blank doesn't count,
    /// instead of word by word. This is the `-l` option of makeindex.
    pub fn letter_ordering(&mut self, value: bool) -> &mut Self {
        self.options.letter_ordering = value;
        self
    }

    /// Take several blanks in a key as one, and none for those at its start
    /// and end. This is the `-c` option of makeindex.
    pub fn compress_blanks(&mut self, value: bool) -> &mut Self {
        self.options.compress_blanks = value;
        self
    }

    /// Make page ranges only where the entries ask for them, and not for
    /// pages that follow each other. This is the `-r` option of makeindex.
    pub fn explicit_ranges_only(&mut self, value: bool) -> &mut Self {
        self.options.explicit_ranges_only = value;
        self
    }

    /// Order the entries as German dictionaries do: lowercase before
    /// uppercase, numbers last, and the `babel` shorthands `"a`, `"o`, `"u`
    /// and `"s` as ae, oe, ue and ss. This is the `-g` option of makeindex.
    /// It needs a style file that makes another character than `"` the
    /// quote character.
    pub fn german_ordering(&mut self, value: bool) -> &mut Self {
        self.options.german_ordering = value;
        self
    }

    /// Process an `.idx` file.
    ///
    /// `style` is the optional contents of an `.ist` file. If it is `None`,
    /// makeindex's default LaTeX style is used.
    pub fn process(&self, idx: &[u8], style: Option<&[u8]>) -> Result<MakeindexOutcome> {
        let style = style.map(style::Style::parse).unwrap_or_default();
        if self.options.german_ordering && style.quote == b'"' {
            bail!("for German ordering, the style file must change the quote character from '\"'");
        }

        let mut scanned = scan::scan(idx, &style, &self.options);
        sort::sort_entries(&mut scanned.entries, sort::Order::of(&self.options));
        let accepted = scanned.entries.len();
        let generated = gen::generate(&scanned.entries, &style, &self.options);

        let mut ilg = String::from("This is makeindex, version 2.17 [tectonic].\n");
        if style.from_file {
            ilg += &format!(
                "Scanning style file ... done ({} specifiers not understood).\n",
                style.errors
            );
        }
        for line in &scanned.rejected {
            ilg += &format!("!! Input index error (line = {line}): not an entry.\n");
        }
        ilg += &format!(
            "Scanning input file ... done ({accepted} entries accepted, {} rejected).\n\
             Sorting entries ... done.\n\
             Generating output file ... done ({} warnings).\n",
            scanned.rejected.len(),
            generated.warnings
        );

        Ok(MakeindexOutcome {
            ind: generated.ind,
            ilg: ilg.into_bytes(),
            accepted,
            rejected: scanned.rejected.len(),
            warnings: generated.warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::MakeindexEngine;

    fn index(engine: &MakeindexEngine, idx: &str, style: Option<&str>) -> String {
        let outcome = engine.process(idx.as_bytes(), style.map(str::as_bytes));
        String::from_utf8(outcome.unwrap().ind).unwrap()
    }

    #[test]
    fn counts_what_it_reads() {
        let input = b"\\indexentry{alpha}{1}\nnot an entry\n\\indexentry{alpha!beta|(}{3}\n\n";
        let outcome = MakeindexEngine::new().process(input, None).unwrap();
        let text = String::from_utf8(outcome.ind).unwrap();

        assert_eq!(
            text,
            "\\begin{theindex}\n\n  \\item alpha, 1\n    \\subitem beta, 3\n\n\\end{theindex}\n"
        );
        assert_eq!(
            (outcome.accepted, outcome.rejected, outcome.warnings),
            (2, 1, 1)
        );
        assert!(String::from_utf8(outcome.ilg)
            .unwrap()
            .contains("(line = 2)"));
    }

    #[test]
    fn no_entries_no_index() {
        let outcome = MakeindexEngine::new().process(b"\n", None).unwrap();
        assert!(outcome.ind.is_empty());
        assert_eq!((outcome.accepted, outcome.rejected), (0, 0));
    }

    #[test]
    fn options_change_the_result() {
        let style = "preamble \"\" postamble \"\\n\" group_skip \"\" item_0 \"\\n\"";
        let idx = "\\indexentry{sea  lion}{1}\n\\indexentry{sea lion}{2}\n\\indexentry{seal}{3}\n\
                   \\indexentry{seal}{4}\n\\indexentry{seal}{5}\n";
        let mut engine = MakeindexEngine::new();

        assert_eq!(
            index(&engine, idx, Some(style)),
            "\nsea  lion, 1\nsea lion, 2\nseal, 3--5\n"
        );

        engine.letter_ordering(true);
        assert_eq!(
            index(&engine, idx, Some(style)),
            "\nsea  lion, 1\nseal, 3--5\nsea lion, 2\n"
        );

        engine.letter_ordering(false).compress_blanks(true);
        assert_eq!(
            index(&engine, idx, Some(style)),
            "\nsea lion, 1, 2\nseal, 3--5\n"
        );

        engine.explicit_ranges_only(true);
        assert_eq!(
            index(&engine, idx, Some(style)),
            "\nsea lion, 1, 2\nseal, 3, 4, 5\n"
        );
    }

    #[test]
    fn german_ordering_needs_another_quote_character() {
        let idx = "\\indexentry{Mueller}{1}\n\\indexentry{M\"uller}{2}\n\\indexentry{Muller}{3}\n\
                   \\indexentry{mueller}{4}\n\\indexentry{7}{5}\n";
        let mut engine = MakeindexEngine::new();
        engine.german_ordering(true);

        assert!(engine.process(idx.as_bytes(), None).is_err());

        let style = "quote '+' preamble \"\" postamble \"\\n\" group_skip \"\" item_0 \"\\n\"";
        assert_eq!(
            index(&engine, idx, Some(style)),
            "\nmueller, 4\nMueller, 1\nM\"uller, 2\nMuller, 3\n7, 5\n"
        );
    }
}
