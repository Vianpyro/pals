//! Runs a submission on every standard I/O case of an exercise (ADR-0013, ADR-0018)

use std::{io, time::Duration};

use crate::{
    Build, BuildFailure, BuildReport, CaseReport, JobKind, Outcome, Pack, Reported, Submission,
    Verdict, case_verdict, run_in_sandbox,
    sandbox::{Step, build_in_sandbox},
};
use content::{
    Compare, Visibility,
    assessment::{Case, Data},
};
use contracts::Files;

pub(crate) const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum Judged {
    /// `build` is `None` when the pack does not compile
    Ran {
        build: Option<Build>,
        verdicts: Vec<Verdict>,
    },
    /// A compilation error passes no case (ADR-0033)
    NotBuilt(BuildFailure),
}

#[derive(Debug, Clone, Copy)]
pub struct Cases<'a> {
    pub list: &'a [(Visibility, Case<Data>)],
    pub compare: Compare,
}

/// One run of a program, whose arguments follow the pack's command
#[derive(Debug, Clone, Copy)]
pub(crate) struct Run<'a> {
    pub(crate) args: &'a [String],
    pub(crate) input: &'a [u8],
}

pub async fn judge_cases(
    name: &str,
    kind: JobKind,
    pack: &Pack,
    files: &Files,
    cases: Cases<'_>,
    timeout: Duration,
    mut report: impl AsyncFnMut(Reported<CaseReport>) -> io::Result<()>,
) -> io::Result<Judged> {
    let submission = Submission::write(name, files)?;
    let build = match compile(name, pack, files, &submission).await? {
        None => None,
        Some(built) => {
            if kind.reports(Visibility::Visible) {
                report(Reported::Build(BuildReport::new(built.as_ref()))).await?;
            }
            match built {
                Ok(build) => Some(build),
                Err(failure) => return Ok(Judged::NotBuilt(failure)),
            }
        }
    };

    let mut verdicts = Vec::with_capacity(cases.list.len());
    let mut failed = false;

    for (position, (visibility, case)) in (0..).zip(cases.list) {
        if failed && !kind.runs_after_failure(*visibility) {
            verdicts.push(Verdict::NotRun);
            continue;
        }
        let case_run = Run {
            args: &[],
            input: &case.data.input,
        };
        let outcome = run(name, position, pack, &submission, case_run, timeout).await?;
        let verdict = case_verdict(&outcome, &case.data.expected, cases.compare);
        if kind.reports(*visibility) {
            report(Reported::Case(CaseReport::new(position, verdict, &outcome))).await?;
        }

        failed |= verdict != Verdict::Passed;
        verdicts.push(verdict)
    }

    Ok(Judged::Ran { build, verdicts })
}

/// The outcome of each run of an author's program, built once
pub(crate) async fn outputs(
    name: &str,
    pack: &Pack,
    files: &Files,
    runs: &[Run<'_>],
    timeout: Duration,
) -> io::Result<Result<Vec<Outcome>, BuildFailure>> {
    let submission = Submission::write(name, files)?;
    if let Some(Err(failure)) = compile(name, pack, files, &submission).await? {
        return Ok(Err(failure));
    }
    let mut outcomes = Vec::with_capacity(runs.len());
    for (position, one) in (0..).zip(runs) {
        outcomes.push(run(name, position, pack, &submission, *one, timeout).await?);
    }
    Ok(Ok(outcomes))
}

async fn compile(
    name: &str,
    pack: &Pack,
    files: &Files,
    submission: &Submission,
) -> io::Result<Option<Result<Build, BuildFailure>>> {
    let stdio = pack.stdio();
    if !stdio.compiles() {
        return Ok(None);
    }
    let step = Step::Compile {
        compiler: stdio.compiler(),
    };
    let command = stdio.compile_command(files);
    let container = format!("{name}-compile");
    build_in_sandbox(
        &container,
        pack,
        submission,
        step,
        &command,
        COMPILE_TIMEOUT,
    )
    .await
    .map(Some)
}

async fn run(
    name: &str,
    position: i32,
    pack: &Pack,
    submission: &Submission,
    Run { args, input }: Run<'_>,
    timeout: Duration,
) -> io::Result<Outcome> {
    let container = format!("{name}-{position}");
    let command = [&pack.stdio().run, args].concat();
    run_in_sandbox(&container, pack, submission, &command, input, timeout).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_packs;
    use content::{Family, assessment::read_assessment, read_manifest};
    use contracts::File;
    use std::{assert_matches, env, path::Path, time::Instant};

    const TIMEOUT: Duration = Duration::from_mins(1);
    const SUM: &str = "import sys; print(sum(map(int, sys.stdin.read().split())))";

    fn files(set: &[(&str, &str)]) -> Files {
        let files: Vec<File> = set
            .iter()
            .map(|(path, source)| File {
                path: path.parse().unwrap(),
                source: source.to_string(),
            })
            .collect();
        files.try_into().unwrap()
    }

    async fn on_sum(
        name: &str,
        kind: JobKind,
        code: &str,
        report: impl AsyncFnMut(Reported<CaseReport>) -> io::Result<()>,
    ) -> Vec<Verdict> {
        set_on_sum(name, kind, &files(&[("main.py", code)]), report).await
    }

    async fn set_on_sum(
        name: &str,
        kind: JobKind,
        files: &Files,
        report: impl AsyncFnMut(Reported<CaseReport>) -> io::Result<()>,
    ) -> Vec<Verdict> {
        match judged_on_sum(name, "python", kind, files, report).await {
            Judged::Ran { verdicts, .. } => verdicts,
            judged => panic!("{judged:?}"),
        }
    }

    async fn judged_on_sum(
        name: &str,
        language: &str,
        kind: JobKind,
        files: &Files,
        report: impl AsyncFnMut(Reported<CaseReport>) -> io::Result<()>,
    ) -> Judged {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let sum = root.join("examples/content/exercises/sum");
        let Family::Code(code) = read_manifest(&sum).unwrap().family;
        let cases = read_assessment(&sum, code.visible_cases)
            .unwrap()
            .into_cases()
            .into_iter()
            .map(|(visibility, case)| {
                let case = case.resolve(|name| Err(format!("{name:?} is generated")));
                (visibility, case.unwrap())
            })
            .collect::<Vec<_>>();
        let packs = read_packs(&root.join("packs/languages")).unwrap();
        let pack = &packs[&language.parse().unwrap()];
        let name = format!("judge-test-{name}");
        let judged = judge_cases(
            &name,
            kind,
            pack,
            files,
            Cases {
                list: &cases,
                compare: code.compare,
            },
            TIMEOUT,
            report,
        )
        .await
        .unwrap();
        assert!(!env::temp_dir().join(&name).exists(), "code left behind");
        judged
    }

    async fn python_on_sum(name: &str, code: &str) -> Vec<Verdict> {
        on_sum(name, JobKind::Final, code, async |_| Ok(())).await
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn check_reports_only_visible() {
        let mut reported = Vec::new();
        let verdicts = on_sum("reports-visible", JobKind::Check, SUM, async |report| {
            match report {
                Reported::Case(report) => reported.push(report),
                Reported::Build(build) => panic!("{build:?}"),
            }
            Ok(())
        })
        .await;
        assert_eq!(verdicts, [Verdict::Passed; 5]);
        let positions: Vec<i32> = reported.iter().map(|report| report.position).collect();
        assert_eq!(positions, [0, 1]);
        assert!(reported.iter().all(|report| !report.actual.is_empty()));
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn a_final_job_reports_no_case() {
        let mut reported = 0;
        let verdicts = on_sum("reports-nothing", JobKind::Final, SUM, async |_| {
            reported += 1;
            Ok(())
        })
        .await;
        assert_eq!(verdicts, [Verdict::Passed; 5]);
        assert_eq!(reported, 0);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn case_reported_before_next_runs() {
        let slow = "import time; time.sleep(1); print(0)";
        let mut ended = Vec::new();
        on_sum("reports-early", JobKind::Check, slow, async |_| {
            ended.push(Instant::now());
            Ok(())
        })
        .await;
        assert!(ended[1] - ended[0] >= Duration::from_secs(1));
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn check_stops_at_visible_failure() {
        use Verdict::{NotRun, WrongAnswer};
        let verdicts = on_sum(
            "check-visible",
            JobKind::Check,
            "print(0)",
            async |_| Ok(()),
        )
        .await;
        assert_eq!(verdicts, [WrongAnswer, WrongAnswer, NotRun, NotRun, NotRun]);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn check_stops_at_hidden_failure() {
        use Verdict::{NotRun, Passed, WrongAnswer};
        // Wraps like a 32-bit int, so it passes the visible cases but not the first hidden one
        let int32 = "import sys\n\
                     a, b = map(int, sys.stdin.read().split())\n\
                     print((a + b + 2**31) % 2**32 - 2**31)";
        let verdicts = on_sum("check-hidden", JobKind::Check, int32, async |_| Ok(())).await;
        assert_eq!(verdicts, [Passed, Passed, WrongAnswer, NotRun, NotRun]);

        let graded = python_on_sum("final-hidden", int32).await;
        assert_eq!(
            graded,
            [Passed, Passed, WrongAnswer, WrongAnswer, WrongAnswer]
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn reference_solution_passes_every_case() {
        assert_eq!(python_on_sum("reference", SUM).await, [Verdict::Passed; 5]);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn wrong_solution_fails_every_case() {
        assert_eq!(
            python_on_sum("wrong", "print(0)").await,
            [Verdict::WrongAnswer; 5]
        );
    }

    // Docker also exits with 125 for its own failures, but the program's 125 is still a crash
    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn exit_125_crashes_every_case() {
        assert_eq!(
            python_on_sum("crash-125", "import sys; sys.exit(125)").await,
            [Verdict::Crashed; 5]
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn largest_source_is_judged() {
        let code = format!("{SUM}\n{}", "#".repeat(1024 * 1024 - SUM.len() - 1));
        assert_eq!(python_on_sum("large", &code).await, [Verdict::Passed; 5]);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn entry_imports_nested_file() {
        let main = "import sys\n\
                    from lib.add import add\n\
                    print(add(*map(int, sys.stdin.read().split())))";
        let set = files(&[
            ("main.py", main),
            ("lib/add.py", "def add(a, b):\n    return a + b"),
        ]);
        let verdicts = set_on_sum("nested", JobKind::Final, &set, async |_| Ok(())).await;
        assert_eq!(verdicts, [Verdict::Passed; 5]);
    }

    const C_SUM: &str = "#include <stdio.h>\n\
                         #include \"lib/add.h\"\n\
                         int main(void) { long long a, b; scanf(\"%lld %lld\", &a, &b); printf(\"%lld\\n\", add(a, b)); }";

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn c_sources_link_once() {
        let set = files(&[
            ("main.c", C_SUM),
            ("lib/add.h", "long long add(long long a, long long b);"),
            (
                "lib/add.c",
                "#include \"add.h\"\nlong long add(long long a, long long b) { return a + b; }",
            ),
        ]);
        let judged = judged_on_sum("c-link", "c", JobKind::Final, &set, async |_| Ok(())).await;
        assert_matches!(judged, Judged::Ran { build: Some(_), verdicts } if verdicts == [Verdict::Passed; 5]);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn warnings_are_kept() {
        let main = C_SUM.replace("int main(void) {", "int main(void) { int unused;");
        let set = files(&[
            ("main.c", main.as_str()),
            ("lib/add.h", "long long add(long long a, long long b);"),
            (
                "lib/add.c",
                "long long add(long long a, long long b) { return a + b; }",
            ),
        ]);
        let judged = judged_on_sum("c-warning", "c", JobKind::Final, &set, async |_| Ok(())).await;
        let Judged::Ran {
            build: Some(Build { diagnostics }),
            verdicts,
        } = judged
        else {
            panic!("{judged:?}");
        };
        assert_eq!(verdicts, [Verdict::Passed; 5]);
        assert!(String::from_utf8_lossy(&diagnostics).contains("unused"));
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn check_reports_build_first() {
        let main = C_SUM.replace("int main(void) {", "int main(void) { int unused;");
        let set = files(&[
            ("main.c", main.as_str()),
            ("lib/add.h", "long long add(long long a, long long b);"),
            (
                "lib/add.c",
                "long long add(long long a, long long b) { return a + b; }",
            ),
        ]);
        let mut reported = Vec::new();
        judged_on_sum("c-build", "c", JobKind::Check, &set, async |report| {
            reported.push(report);
            Ok(())
        })
        .await;
        assert_matches!(
            &reported[..],
            [Reported::Build(BuildReport::Built { diagnostics, .. }), Reported::Case(_), Reported::Case(_)]
                if diagnostics.contains("unused")
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn failed_build_is_reported() {
        let set = files(&[("main.c", "int main(void) { return x; }")]);
        let mut reported = Vec::new();
        let judged = judged_on_sum("c-error", "c", JobKind::Precheck, &set, async |report| {
            reported.push(report);
            Ok(())
        })
        .await;
        assert_matches!(judged, Judged::NotBuilt(BuildFailure::Failed { .. }));
        assert_matches!(
            &reported[..],
            [Reported::Build(BuildReport::Failed { diagnostics, .. })] if diagnostics.contains("main.c")
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn java_files_compile_once() {
        let main = "import java.util.Scanner;\n\
                    import lib.Add;\n\
                    public class Somme {\n\
                        public static void main(String[] args) {\n\
                            var in = new Scanner(System.in);\n\
                            System.out.println(Add.add(in.nextLong(), in.nextLong()));\n\
                        }\n\
                    }";
        let add = "package lib;\n\
                   public class Add { public static long add(long a, long b) { return a + b; } }";
        let set = files(&[("Main.java", main), ("lib/Add.java", add)]);
        let judged = judged_on_sum("java", "java", JobKind::Final, &set, async |_| Ok(())).await;
        assert_matches!(judged, Judged::Ran { build: Some(_), verdicts } if verdicts == [Verdict::Passed; 5]);
    }
}
