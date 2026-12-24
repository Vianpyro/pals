use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
};

use content::{COURSE, Diagnostics, MANIFEST, assessment::Generated};

use crate::{Admitted, Failure, PackDigest, Proof, Validated};

pub(crate) fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("publisher-test-{name}"));
    let _ = fs::remove_dir_all(&dir); // left by a previous run
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn content_with_sum(name: &str) -> PathBuf {
    let content = temp_dir(name);
    let exercise = content.join("exercises/sum");
    let hidden = exercise.join("assessment/hidden");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(content.join(COURSE), "locale = \"fr\"\n").unwrap();
    fs::write(exercise.join("statement.md"), "# Somme").unwrap();
    fs::write(exercise.join(MANIFEST), "title = \"Somme\"\n[code]\n").unwrap();
    fs::write(hidden.join("cases.toml"), "[[case]]\nname = \"big\"\n").unwrap();
    fs::write(hidden.join("big.in"), "1 2").unwrap();
    fs::write(hidden.join("big.out"), "3").unwrap();
    let solution = exercise.join("solution/python");
    fs::create_dir_all(&solution).unwrap();
    fs::write(solution.join("main.py"), "print(3)\n").unwrap();
    content
}

/// `sum`, whose graded visible case `large` is generated
pub(crate) fn content_with_generated(name: &str) -> PathBuf {
    let content = content_with_sum(name);
    let sum = content.join("exercises/sum");
    let manifest = "title = \"Somme\"\n[code]\nvisible_cases = \"graded\"\n";
    let list =
        "[[case]]\nname = \"large\"\ntitle = \"Grand\"\ngenerate = { by = \"big\", seed = 7 }\n";
    for (path, text) in [
        (MANIFEST, manifest),
        ("assessment/visible/cases.toml", list),
        ("generators/big/python/main.py", "print(1)\n"),
    ] {
        let file = sum.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fs::create_dir_all(content.join("activities")).unwrap();
    content
}

pub(crate) fn admitted(validated: Validated) -> Admitted {
    let proof = Proof::new(&validated, |_| PackDigest::of(b"pack"), BTreeMap::new());
    let nothing = Generated::at(Path::new("nothing-generated"));
    proof.admit(validated, &nothing).unwrap()
}

#[track_caller]
pub(crate) fn assert_invalid<T: fmt::Debug>(result: Result<T, Failure>) -> Diagnostics {
    match result {
        Err(Failure::Invalid(found)) => found,
        other => panic!("expected invalid content, got {other:?}"),
    }
}
