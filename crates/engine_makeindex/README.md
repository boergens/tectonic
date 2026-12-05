# The `tectonic_engine_makeindex` crate

This crate is a pure-Rust implementation of the `makeindex` index processor,
for [Tectonic](https://tectonic-typesetting.github.io/). It turns the entries
that a document writes to an `.idx` file into the sorted `.ind` file that the
document reads back. The `nomencl` and `glossaries` packages use the same
program for nomenclatures and glossaries.

The aim is to write what makeindex 2.17 writes, byte for byte.

It is a clean-room implementation. It is based on the manual of makeindex and
on what the program writes for inputs that were made for the purpose, and not
on its source code.

## What it covers

- The input: `\indexentry{key}{page}` lines, with levels (`!`), sort and
  actual keys (`@`), encapsulators and range operators (`|`), and the quote
  and escape characters. A line that makeindex rejects is rejected.
- The order of the entries: symbols, numbers and letters, word ordering and
  the tie-breaks of makeindex.
- Page numbers: arabic, roman and alphabetic ones in both cases, composite
  ones such as `2-3`, and the order of those types.
- Page lists: pages that follow each other become ranges, explicit ranges,
  encapsulated pages, and what makeindex does when ranges don't work out.
- Style files: all specifiers of makeindex 2.17, in its syntax. This includes
  group headings, the item commands for every transition between levels, and
  the wrapping of long page lists at `line_max`.
- The options that change the result: letter ordering (`-l`), compressed
  blanks (`-c`), explicit ranges only (`-r`) and German ordering (`-g`).

Not covered:

- A starting page number (`-p`, with the specifiers `setpage_prefix` and
  `setpage_suffix`), ordering by locale (`-L`) and Thai support (`-T`).
- The transcript. The `.ilg` file here has the counts and the numbers of the
  rejected lines, not the messages of makeindex.
- Other index processors: xindy, upmendex, `bib2gls`.

## How it is checked

`tests/reference` has inputs with the output of makeindex 2.17 for each, and
`tests/reference.rs` compares the engine with them.

Beyond that, the engine was compared with makeindex on generated inputs:
random entries from a vocabulary that covers the features above, with random
style files and options. In the last such run, of 20,000 generated inputs, 54
written by hand and 8 from real documents (an index, the documentation of a
package, and the files of `glossaries`, `nomencl` and `imakeidx`), the output
was the same for 20,051 of the 20,062. The 11 others are of the first two
kinds below. The generated inputs left out the last three kinds.

## Where it differs from makeindex

For some inputs, what makeindex writes is an accident of how the program
works, and the engine doesn't follow it:

- A range operator without its partner, on the same page as other entries of
  the item, for example `\indexentry{a|)}{3}` next to `\indexentry{a}{3}`
  with no range open. makeindex gives the operator no place among the other
  entries of the page, so the page list depends on the order in which its
  sort leaves them.
- An item after one whose range was broken off, in rare cases: makeindex
  carries part of the state of the broken range over to the next item.
- A key that is a number of ten or more digits. makeindex compares such
  numbers after they have overflowed.
- With `-c`, a quoted blank after blanks that were compressed: makeindex
  rejects such entries, and others like them later in the file, with messages
  about fields that are too long.
- With `-l`, a key that ends with a blank: makeindex compares beyond the end
  of the key.
- With `-g` and `-l` together, keys that differ only in blanks: makeindex
  doesn't order them consistently and can print one item in two places.

In all of these the engine writes what the rules for the other inputs give.
