# Reference outputs of makeindex

Each case here is an input file `<name>.idx`, with a style file `<name>.ist`
and makeindex options in `<name>.opt` where the case needs them. `<name>.ind`
is what makeindex 2.17 (TeX Live 2025) writes for it:

```sh
makeindex -q $(cat <name>.opt) [-s <name>.ist] -o <name>.ind -t transcript <name>.idx
```

The test `reference.rs` checks that the engine writes the same bytes.

The inputs and style files were written for these tests. To add a case, write
its input, make the `.ind` file with makeindex, and look it over before you
commit it: where the engine and makeindex disagree, one of them has to change,
and it is not always the engine. The README of the crate lists the inputs for
which makeindex's own result is an accident.
