// Copyright 2026 the Tectonic Project
// Licensed under the MIT License.

//! Compare the engine with what makeindex itself writes for the same input.
//! See `reference/README.md`.

use std::{fs, path::Path};
use tectonic_engine_makeindex::MakeindexEngine;

#[test]
fn output_is_that_of_makeindex() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let mut cases = 0;
    let mut failures = Vec::new();

    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("idx") {
            continue;
        }
        cases += 1;

        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let idx = fs::read(&path).unwrap();
        let style = fs::read(path.with_extension("ist")).ok();
        let options = fs::read_to_string(path.with_extension("opt")).unwrap_or_default();
        let has = |flag: &str| options.split_whitespace().any(|option| option == flag);
        let expected = fs::read(path.with_extension("ind")).unwrap();

        let outcome = MakeindexEngine::new()
            .letter_ordering(has("-l"))
            .compress_blanks(has("-c"))
            .explicit_ranges_only(has("-r"))
            .german_ordering(has("-g"))
            .process(&idx, style.as_deref())
            .unwrap();

        if outcome.ind != expected {
            let ours = String::from_utf8_lossy(&outcome.ind).into_owned();
            let theirs = String::from_utf8_lossy(&expected).into_owned();
            let line = ours
                .lines()
                .zip(theirs.lines())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| ours.lines().count().min(theirs.lines().count()));
            failures.push(format!(
                "{name}: line {} is {:?}, makeindex has {:?}",
                line + 1,
                ours.lines().nth(line),
                theirs.lines().nth(line)
            ));
        }
    }

    assert!(cases >= 15, "only {cases} cases found in {}", dir.display());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
