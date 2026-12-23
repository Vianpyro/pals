//! Every language pack against the same exercise (ADR-0013, V-0013)

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use content::{
    Compare, Family, Visibility,
    assessment::{Case, Data, read_assessment},
    read_manifest,
};
use contracts::{File, Files};
use judge::{BuildFailure, Cases, JobKind, Judged, Pack, Verdict, judge_cases, read_packs};

const TIMEOUT: Duration = Duration::from_secs(10);

const EXPECTED: [(&str, Verdict); 4] = [
    ("passed", Verdict::Passed),
    ("wrong-answer", Verdict::WrongAnswer),
    ("crashed", Verdict::Crashed),
    ("timed-out", Verdict::TimedOut),
];

fn programs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(dir)?.map(|entry| Ok(entry?.path())).collect()
}

async fn judged(
    name: &str,
    pack: &Pack,
    program: &Path,
    cases: &[(Visibility, Case<Data>)],
) -> io::Result<Judged> {
    let entry = File {
        path: pack.stdio().source().clone(),
        source: fs::read_to_string(program)?,
    };
    let files = Files::try_from(vec![entry])
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    judge_cases(
        name,
        JobKind::Final,
        pack,
        &files,
        Cases {
            list: cases,
            compare: Compare::Lines,
        },
        TIMEOUT,
        async |_| Ok(()),
    )
    .await
}

#[tokio::test]
#[ignore = "needs Docker with runsc"]
async fn every_pack_gives_its_verdict() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let languages = root.join("packs/languages");
    let sum = root.join("examples/content/exercises/sum");
    let Family::Code(code) = read_manifest(&sum).unwrap().family;
    let all: Vec<_> = read_assessment(&sum, code.visible_cases)
        .unwrap()
        .into_cases()
        .into_iter()
        .map(|(visibility, case)| {
            let case = case.resolve(|name| Err(format!("{name:?} is generated")));
            (visibility, case.unwrap())
        })
        .collect();

    for (id, pack) in read_packs(&languages).unwrap() {
        let conformance = languages.join(id.as_str()).join("conformance");
        for (folder, expected) in EXPECTED {
            let cases = if expected == Verdict::TimedOut {
                &all[..1]
            } else {
                &all[..]
            };
            let name = format!("judge-conformance-{}-{folder}", id.as_str());
            let programs = programs(&conformance.join(folder)).unwrap();
            assert!(!programs.is_empty(), "{id:?}: no {folder} program");
            for program in programs {
                let judged = judged(&name, &pack, &program, cases).await.unwrap();
                let Judged::Ran { build, verdicts } = judged else {
                    panic!("{}: {judged:?}", program.display());
                };
                assert_eq!(
                    verdicts,
                    vec![expected; cases.len()],
                    "{}",
                    program.display()
                );
                assert_eq!(
                    build.is_some(),
                    pack.stdio().compiles(),
                    "{}",
                    program.display()
                );
            }
        }

        if pack.stdio().compiles() {
            let name = format!("judge-conformance-{}-compile-error", id.as_str());
            let programs = programs(&conformance.join("compile-error")).unwrap();
            assert!(!programs.is_empty(), "{id:?}: no compile-error program");
            for program in programs {
                let judged = judged(&name, &pack, &program, &all).await.unwrap();
                let Judged::NotBuilt(BuildFailure::Failed { diagnostics }) = judged else {
                    panic!("{}: {judged:?}", program.display());
                };
                let diagnostics = String::from_utf8_lossy(&diagnostics);
                assert!(
                    diagnostics.contains("error"),
                    "{}: {diagnostics}",
                    program.display()
                );
            }
        }
    }
}
