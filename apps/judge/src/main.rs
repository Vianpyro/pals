//! Pulls jobs, runs the sandbox and writes the verdict.

use std::{
    collections::HashMap,
    env,
    error::Error,
    ffi::OsString,
    future, io, iter,
    path::{Path, PathBuf},
    pin::pin,
    process::ExitCode,
    str::FromStr,
    time::{Duration, SystemTime},
};

use content::{
    Compare, Diagnostics, Family, Release, Schedule, Suite, Suites, Visibility, VisibleCases,
    activity_exercise,
    assessment::{Case, Data, Generated, read_assessment},
    published_suites, read_manifest,
};
use contracts::{Access, Files, Id, Work};
use judge::{
    Artifact, CaseReport, Cases, ChoiceKey, Claim, Job, JobKind, Judged, Pack, Reported, Runs,
    TestReport, TestResult, Tested, Tests, Unjudgeable, Verdict, claim, enqueue_finals, fail,
    finish, finish_choice, finish_tests, fix, grade, judge_cases, judge_tests, leased, prove,
    read_choice_key, read_packs, read_schedule, read_sittings, report_build, report_case,
    report_test,
};
use publisher::Failure;

use sqlx::{Connection, PgConnection, postgres::PgConnectOptions, types::Uuid};
use tokio::time;

const POLL: Duration = Duration::from_secs(1);
const RENEWAL: Duration = Duration::from_secs(30);
const USAGE: &str = "usage: judge | judge prove [--fix] <content> <packs> <proof> | judge sittings";

enum Command {
    Work,
    Prove(Paths),
    Fix(Paths),
    Sittings,
}

struct Paths {
    content: PathBuf,
    packs: PathBuf,
    proof: PathBuf,
}

impl Paths {
    fn parse(args: &mut impl Iterator<Item = OsString>) -> Option<Self> {
        Some(Self {
            content: args.next()?.into(),
            packs: args.next()?.into(),
            proof: args.next()?.into(),
        })
    }
}

impl Command {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        let Some(command) = args.next() else {
            return Some(Self::Work);
        };
        let command = match command.to_str()? {
            "prove" => match args.next()? {
                flag if flag == "--fix" => Self::Fix(Paths::parse(&mut args)?),
                content => Self::Prove(Paths::parse(&mut iter::once(content).chain(&mut args))?),
            },
            "sittings" => Self::Sittings,
            _ => return None,
        };
        args.next().is_none().then_some(command)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let Some(command) = Command::parse(env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let failure = match command {
        Command::Work => work().await.err().map(|error| format!("judge: {error}")),
        Command::Prove(paths) => refused(write_proof(&paths).await),
        Command::Fix(paths) => refused(fix_then_prove(&paths).await),
        Command::Sittings => sittings()
            .await
            .err()
            .map(|error| format!("judge: {error}")),
    };
    match failure {
        None => ExitCode::SUCCESS,
        Some(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn refused(proved: Result<(), Failure>) -> Option<String> {
    match proved {
        Ok(()) => None,
        Err(Failure::Invalid(found)) => Some(found.to_string()),
        Err(Failure::Io(error)) => Some(format!("judge: {error}")),
    }
}

async fn write_proof(paths: &Paths) -> Result<(), Failure> {
    let artifact = Artifact::create(&paths.proof)?;
    let validated = publisher::validate(&paths.content)?;
    let proof = prove(
        &validated,
        &read_packs(&paths.packs)?,
        &paths.packs,
        &artifact,
    )
    .await?;
    Ok(artifact.finish(&proof)?)
}

async fn fix_then_prove(paths: &Paths) -> Result<(), Failure> {
    let mut found = fix(&paths.content, &read_packs(&paths.packs)?).await?;
    match write_proof(paths).await {
        Err(Failure::Invalid(more)) => found.extend(more),
        proved => proved?,
    }
    Ok(Diagnostics::check(found)?)
}

// One line per graded sitting a student may still work in; the deployment proves only when none is
async fn sittings() -> Result<(), Box<dyn Error>> {
    let database = env::var("DATABASE_URL")?;
    let courses = env::var_os("COURSES").ok_or("COURSES is not set")?;
    let mut connection = PgConnection::connect(&database).await?;
    let now = SystemTime::now();
    for sittings in read_sittings(&mut connection).await? {
        for pin in sittings.open(courses.as_ref(), now)? {
            println!("{} {} {pin}", sittings.space, sittings.activity);
        }
    }
    Ok(())
}

async fn work() -> Result<(), Box<dyn Error>> {
    let worker = Worker {
        database: env::var("DATABASE_URL")?.parse()?,
        content: env::var_os("CONTENT").ok_or("CONTENT is not set")?.into(),
        courses: env::var_os("COURSES").ok_or("COURSES is not set")?.into(),
        packs: read_packs(env::var_os("PACKS").ok_or("PACKS is not set")?.as_ref())?,
    };
    let mut stop = stop_signal()?;
    worker
        .serve(async move {
            stop.recv().await;
        })
        .await
}

/// A judge's queue, the content and releases it reads, and the packs it runs
struct Worker {
    database: PgConnectOptions,
    content: PathBuf,
    courses: PathBuf,
    packs: HashMap<Id, Pack>,
}

impl Worker {
    /// Judges one job after another until `stop` resolves, checked between jobs
    async fn serve(&self, stop: impl Future<Output = ()>) -> Result<(), Box<dyn Error>> {
        let mut connection = PgConnection::connect_with(&self.database).await?;
        let mut lease = PgConnection::connect_with(&self.database).await?;
        let mut stop = pin!(stop);

        loop {
            tokio::select! {
                biased;
                () = &mut stop => return Ok(()),
                () = future::ready(()) => {}
            }

            let Some(job) = claim(&mut connection).await? else {
                if enqueue_finals(&mut connection, &self.courses).await? == 0 {
                    time::sleep(POLL).await;
                }
                continue;
            };

            // A database error stops the judge, and the job is reclaimed once its lease expires
            let schedule =
                read_schedule(&mut connection, &job.space, &job.activity, job.author).await?;

            // A job that cannot be judged is failed, so it is never reclaimed
            let exercise = match exercise(&self.content, &self.courses, &job, &schedule) {
                Ok(exercise) => exercise,
                Err(error) => {
                    reject(&mut connection, job.id, error).await?;
                    continue;
                }
            };

            let work = match read_work(&job) {
                Ok(work) => work,
                Err(error) => {
                    reject(&mut connection, job.id, error).await?;
                    continue;
                }
            };

            match read_choice_key(&exercise.assessment()) {
                Ok(key) => {
                    match choice_score(&key, &work) {
                        Ok(score) => {
                            if let Claim::Lost =
                                finish_choice(&mut connection, job.id, score).await?
                            {
                                eprintln!("judge: job {} was no longer running", job.id);
                            }
                        }
                        Err(error) => reject(&mut connection, job.id, error).await?,
                    }
                    continue;
                }
                // Without a choice key the exercise is judged as code
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    reject(&mut connection, job.id, error).await?;
                    continue;
                }
            }

            let Prepared {
                pack,
                files,
                time,
                plan,
            } = match prepare(&self.packs, &exercise, job.kind, &work) {
                Ok(prepared) => prepared,
                Err(error) => {
                    reject(&mut connection, job.id, error).await?;
                    continue;
                }
            };

            // A sandbox failure stops the judge rather than failing every job it claims
            let finished = match plan {
                Plan::Cases { cases, compare } => {
                    let cases = Cases {
                        list: &cases,
                        compare,
                    };
                    let judged = judge(&job, pack, files, time, cases, async |reported| {
                        match reported {
                            Reported::Build(build) => {
                                report_build(&mut connection, job.id, &build).await
                            }
                            Reported::Case(case) => {
                                report_case(&mut connection, job.id, &case).await
                            }
                        }
                        .map_err(io::Error::other)?;
                        Ok(())
                    });
                    let verdicts = leased(&mut lease, job.id, RENEWAL, judged).await??;

                    finish(&mut connection, job.id, &verdicts).await?
                }
                Plan::Tests { dir, suites } => {
                    let tests = Tests {
                        dir: &dir,
                        suites: &suites,
                    };
                    let tested = unit_tests(&job, pack, files, time, tests, async |reported| {
                        match reported {
                            Reported::Build(build) => {
                                report_build(&mut connection, job.id, &build).await
                            }
                            Reported::Case((position, test)) => {
                                report_test(&mut connection, job.id, position, test).await
                            }
                        }
                        .map_err(io::Error::other)?;
                        Ok(())
                    });
                    let reports = leased(&mut lease, job.id, RENEWAL, tested).await??;
                    finish_tests(&mut connection, job.id, &reports).await?
                }
            };
            if let Claim::Lost = finished {
                eprintln!("judge: job {} was no longer running", job.id);
            }
        }
    }
}

#[cfg(unix)]
fn stop_signal() -> io::Result<tokio::signal::unix::Signal> {
    use tokio::signal::unix::{SignalKind, signal};
    signal(SignalKind::terminate())
}

#[cfg(windows)]
fn stop_signal() -> io::Result<tokio::signal::windows::CtrlC> {
    tokio::signal::windows::ctrl_c()
}

fn read_work(job: &Job) -> io::Result<Work> {
    serde_json::from_str(&job.work)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// How a job is judged: on the unit tests of the work's pack if the release has some, else on the
/// standard I/O cases (ADR-0045)
#[derive(Debug)]
enum Plan {
    Cases {
        cases: Vec<(Visibility, Case<Data>)>,
        compare: Compare,
    },
    Tests {
        dir: PathBuf,
        suites: Suites,
    },
}

/// What judging a job needs, read before any sandbox starts
#[derive(Debug)]
struct Prepared<'p, 'w> {
    pack: &'p Pack,
    files: &'w Files,
    time: Duration,
    plan: Plan,
}

fn prepare<'p, 'w>(
    packs: &'p HashMap<Id, Pack>,
    exercise: &Exercise,
    kind: JobKind,
    work: &'w Work,
) -> io::Result<Prepared<'p, 'w>> {
    let Work::Code {
        language_pack,
        files,
    } = work
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a choice for a code exercise",
        ));
    };

    let pack = packs.get(language_pack).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            format!("language pack {}", language_pack.as_str()),
        )
    })?;

    let Family::Code(code) = read_manifest(&exercise.authored())?.family;
    let suites = published_suites(&exercise.released)?.remove(language_pack);
    let plan = match pack.runs(suites, files) {
        Ok(Runs::Tests(suites)) => {
            let suites = suites
                .retain(|suite| kind.runs(suite.visibility()))
                .map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("no test for a {kind:?} job"),
                    )
                })?;
            Plan::Tests {
                dir: exercise.assessment().join(language_pack.as_str()),
                suites,
            }
        }
        Ok(Runs::Cases) => Plan::Cases {
            cases: stdio_cases(exercise, code.visible_cases, kind)?,
            compare: code.compare,
        },
        Err(Unjudgeable::NoUnitRunner) => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("unit tests in language pack {}", language_pack.as_str()),
            ));
        }
        Err(Unjudgeable::NoSource) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("no {}", pack.stdio().source().as_str()),
            ));
        }
    };
    Ok(Prepared {
        pack,
        files,
        time: code.time.get(),
        plan,
    })
}

fn stdio_cases(
    exercise: &Exercise,
    mode: VisibleCases,
    kind: JobKind,
) -> io::Result<Vec<(Visibility, Case<Data>)>> {
    let cases = read_assessment(&exercise.authored(), mode)?
        .into_cases()
        .into_iter()
        .filter(|(visibility, _)| kind.runs(*visibility))
        .map(|(visibility, case)| {
            let generated = Generated::within(&exercise.content, visibility);
            let case = case.resolve(|name| generated.read(&exercise.id, name))?;
            Ok((visibility, case))
        })
        .collect::<io::Result<Vec<_>>>()?;
    (!cases.is_empty()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("no case for a {kind:?} job"),
        )
    })?;
    Ok(cases)
}

fn choice_score(key: &ChoiceKey, work: &Work) -> io::Result<u8> {
    let Work::Choice { selected } = work else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "code for a choice item",
        ));
    };
    grade(key, selected)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{error:?}")))
}

/// An exercise open to the job, as published and as authored in the same release
#[derive(Debug)]
struct Exercise {
    id: Id,
    released: PathBuf,
    /// The content of the release, with what `judge prove` generated for it
    content: PathBuf,
}

impl Exercise {
    fn authored(&self) -> PathBuf {
        self.content.join("exercises").join(self.id.as_str())
    }

    fn assessment(&self) -> PathBuf {
        self.authored().join("assessment")
    }
}

fn exercise(
    content: &Path,
    courses: &Path,
    job: &Job,
    schedule: &Schedule,
) -> io::Result<Exercise> {
    let space: Id = parse(&job.space)?;
    let course: Id = parse(&job.course)?;
    let activity: Id = parse(&job.activity)?;
    let exercise: Id = parse(&job.exercise)?;

    let seat = schedule
        .seat(&space, &activity, job.author)
        .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "no sitting"))?;
    let release = Release::at(&courses.join(course.as_str()), parse(&job.release)?);
    let released = activity_exercise(
        &release,
        &exercise,
        seat,
        schedule,
        Access::Write,
        job.enqueued_at.into(),
    )?;

    Ok(Exercise {
        id: exercise,
        released,
        content: content
            .join(course.as_str())
            .join(release.revision().as_str()),
    })
}

fn parse<T: FromStr>(value: &str) -> io::Result<T>
where
    T::Err: Into<Box<dyn Error + Send + Sync>>,
{
    value
        .parse()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

async fn judge(
    job: &Job,
    pack: &Pack,
    files: &Files,
    time: Duration,
    cases: Cases<'_>,
    report: impl AsyncFnMut(Reported<CaseReport>) -> io::Result<()>,
) -> io::Result<Vec<Verdict>> {
    let name = format!("judge-{}", job.id);
    Ok(
        match judge_cases(&name, job.kind, pack, files, cases, time, report).await? {
            Judged::Ran { verdicts, .. } => verdicts,
            // A compilation error passes no case (ADR-0033)
            Judged::NotBuilt(_) => vec![Verdict::NotRun; cases.list.len()],
        },
    )
}

async fn unit_tests(
    job: &Job,
    pack: &Pack,
    files: &Files,
    time: Duration,
    tests: Tests<'_>,
    report: impl AsyncFnMut(Reported<(i32, &TestReport)>) -> io::Result<()>,
) -> io::Result<Vec<TestReport>> {
    let name = format!("judge-{}", job.id);
    Ok(
        match judge_tests(&name, job.kind, pack, files, tests, time, report).await? {
            Tested::Ran { reports, .. } => reports,
            // A failed compilation or link passes no test (ADR-0045)
            Tested::NotBuilt(_) => tests
                .suites
                .as_slice()
                .iter()
                .flat_map(Suite::tests)
                .map(|name| TestReport {
                    name: name.clone(),
                    result: TestResult::NotRun,
                })
                .collect(),
        },
    )
}

async fn reject(connection: &mut PgConnection, job: Uuid, error: io::Error) -> sqlx::Result<()> {
    eprintln!("judge: job {job}: {error}");
    if let Claim::Lost = fail(connection, job).await? {
        eprintln!("judge: job {job}: was no longer running");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::{MANIFEST, Suite, Window};
    use judge::Selection;
    use serde_json::{Value, json};
    use sqlx::{PgPool, postgres::PgPoolOptions, types::time::OffsetDateTime};
    use std::{assert_matches, fs, task::Poll, time::UNIX_EPOCH};

    fn parsed(args: &[&str]) -> Option<Command> {
        Command::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_argument_works() {
        assert!(matches!(parsed(&[]), Some(Command::Work)));
    }

    #[test]
    fn prove_takes_three_paths() {
        assert!(matches!(
            parsed(&["prove", "content", "packs", "proof.json"]),
            Some(Command::Prove(_))
        ));
        assert!(parsed(&["prove", "content", "packs"]).is_none());
        assert!(parsed(&["prove", "content", "packs", "proof.json", "more"]).is_none());
        assert!(parsed(&["work"]).is_none());
    }

    #[test]
    fn fix_takes_three_paths() {
        assert!(matches!(
            parsed(&["prove", "--fix", "content", "packs", "proof.json"]),
            Some(Command::Fix(_))
        ));
        assert!(parsed(&["prove", "--fix", "content", "packs"]).is_none());
        assert!(parsed(&["prove", "--fix"]).is_none());
    }
    #[test]
    fn sittings_takes_nothing() {
        assert!(matches!(parsed(&["sittings"]), Some(Command::Sittings)));
        assert!(parsed(&["sittings", "log200"]).is_none());
    }

    fn examples() -> &'static Path {
        Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/content"
        ))
    }

    fn declare_case(assessment: &Path, visibility: Visibility) {
        let name = visibility.dir();
        let dir = assessment.join(name);
        fs::create_dir_all(&dir).unwrap();
        let list = format!("[[case]]\nname = \"{name}\"\ntitle = \"{name}\"\n");
        fs::write(dir.join("cases.toml"), list).unwrap();
        fs::write(dir.join(format!("{name}.in")), "1 2").unwrap();
        fs::write(dir.join(format!("{name}.out")), "3").unwrap();
    }

    // sum published in this release of log200, with one hidden case in its content
    fn add_release(content: &Path, courses: &Path, revision: &str) {
        let exercise = content.join("log200").join(revision).join("exercises/sum");
        declare_case(&exercise.join("assessment"), Visibility::Hidden);
        let manifest = "title = \"Sum\"\n[code]\nvisible_cases = \"graded\"\n";
        fs::write(exercise.join(MANIFEST), manifest).unwrap();

        let release = courses.join("log200/releases").join(revision);
        fs::create_dir_all(release.join("exercises/sum")).unwrap();
        fs::create_dir_all(release.join("activities")).unwrap();
        let practice = "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n";
        fs::write(release.join("activities/sum.toml"), practice).unwrap();
        fs::write(courses.join("log200/current"), revision).unwrap();
    }

    fn log200(name: &str) -> (PathBuf, PathBuf) {
        let root = env::temp_dir().join("judge-tests").join(name);
        let _ = fs::remove_dir_all(&root); // left by a previous run
        let (content, courses) = (root.join("content"), root.join("courses"));
        add_release(&content, &courses, "abc123");
        (content, courses)
    }

    fn packs() -> HashMap<Id, Pack> {
        read_packs(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packs/languages"
        )))
        .unwrap()
    }

    // Submitted 30 s after the epoch
    fn queued(exercise: &str, work: Value) -> Job {
        Job {
            id: Uuid::default(),
            contract: 1,
            kind: JobKind::Check,
            space: "log200".to_string(),
            course: "log200".to_string(),
            activity: "sum".to_string(),
            exercise: exercise.into(),
            author: Uuid::default().into(),
            work: work.to_string(),
            enqueued_at: OffsetDateTime::UNIX_EPOCH + Duration::from_secs(30),
            release: "abc123".to_string(),
        }
    }

    fn job(language_pack: &str, exercise: &str, source: &str) -> Job {
        let files = json!([{"path": "main.py", "source": source}]);
        queued(
            exercise,
            json!({"type": "code", "language_pack": language_pack, "files": files}),
        )
    }

    // Opens at the epoch
    fn closing_after(seconds: u64) -> Schedule {
        Schedule {
            space: Some(Window {
                opens_at: UNIX_EPOCH,
                closes_at: Some(UNIX_EPOCH + Duration::from_secs(seconds)),
            }),
            ..Default::default()
        }
    }

    fn prepare_job(
        packs: &HashMap<Id, Pack>,
        content: &Path,
        courses: &Path,
        job: &Job,
        schedule: &Schedule,
    ) -> io::Result<Plan> {
        let exercise = exercise(content, courses, job, schedule)?;
        let work = read_work(job)?;
        Ok(prepare(packs, &exercise, job.kind, &work)?.plan)
    }

    fn cases(plan: Plan) -> Vec<(Visibility, Case<Data>)> {
        let Plan::Cases { cases, .. } = plan else {
            panic!("{plan:?}");
        };
        cases
    }

    const C_TESTS: &str = r#"{"c":[
        {"visibility":"visible","file":"test_a.c","tests":["test_a"]},
        {"visibility":"hidden","file":"test_b.c","tests":["test_b"]}
    ]}"#;

    fn publish_tests(courses: &Path, suites: &str) {
        let exercise = courses.join("log200/releases/abc123/exercises/sum");
        fs::write(exercise.join(content::SUITES), suites).unwrap();
    }

    // No `main.c`: a student writes only the functions the tests call
    fn c_job(kind: JobKind) -> Job {
        let files = json!([{"path": "strutils.c", "source": ""}]);
        let work = json!({"type": "code", "language_pack": "c", "files": files});
        Job {
            kind,
            ..queued("sum", work)
        }
    }

    fn tested(plan: Plan) -> (PathBuf, Vec<String>) {
        let Plan::Tests { dir, suites } = plan else {
            panic!("{plan:?}");
        };
        (dir, suites.as_slice().iter().map(Suite::path).collect())
    }

    #[test]
    fn published_tests_are_judged() {
        let (content, courses) = log200("tests-judged");
        publish_tests(&courses, C_TESTS);
        let job = c_job(JobKind::Check);
        let plan = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_eq!(
            tested(plan.unwrap()),
            (
                content.join("log200/abc123/exercises/sum/assessment/c"),
                vec!["visible/test_a.c".to_owned(), "hidden/test_b.c".to_owned()]
            )
        );
    }

    #[test]
    fn precheck_runs_visible_tests() {
        let (content, courses) = log200("tests-precheck");
        publish_tests(&courses, C_TESTS);
        let job = c_job(JobKind::Precheck);
        let plan = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_eq!(tested(plan.unwrap()).1, ["visible/test_a.c"]);
    }

    #[test]
    fn precheck_needs_a_visible_test() {
        let (content, courses) = log200("tests-hidden-only");
        let hidden = r#"{"c":[{"visibility":"hidden","file":"test_b.c","tests":["test_b"]}]}"#;
        publish_tests(&courses, hidden);
        let job = c_job(JobKind::Precheck);
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn other_pack_runs_cases() {
        let (content, courses) = log200("tests-other-pack");
        publish_tests(&courses, C_TESTS);
        let job = job("python", "sum", "");
        let plan = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_eq!(cases(plan.unwrap()).len(), 1);
    }

    #[test]
    fn tests_need_unit_runner() {
        let (content, courses) = log200("tests-no-runner");
        let python =
            r#"{"python":[{"visibility":"visible","file":"test_a.py","tests":["test_a"]}]}"#;
        publish_tests(&courses, python);
        let job = job("python", "sum", "");
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::Unsupported);
    }

    fn write_choice(content: &Path, key: &str) {
        let assessment = content.join("log200/abc123/exercises/sum/assessment");
        fs::write(assessment.join("choice.toml"), key).unwrap();
    }

    fn choice(selection: Selection, weights: &[i32]) -> ChoiceKey {
        ChoiceKey {
            selection,
            weights: weights.to_vec(),
        }
    }

    fn picked(selected: &[usize]) -> Work {
        Work::Choice {
            selected: selected.to_vec(),
        }
    }

    fn final_answer() -> Job {
        let mut job = queued("sum", json!({"type": "choice", "selected": [1]}));
        job.kind = JobKind::Final;
        job
    }

    #[test]
    fn picks_are_graded() {
        let key = choice(Selection::Multiple, &[50, 50, -100]);
        assert_eq!(choice_score(&key, &picked(&[0])).unwrap(), 50);
    }

    #[test]
    fn bad_choice_is_invalid_data() {
        let key = choice(Selection::Single, &[0, 100]);
        for selected in [&[5][..], &[0, 1], &[1, 1]] {
            assert_matches!(
                choice_score(&key, &picked(selected)),
                Err(error) if error.kind() == io::ErrorKind::InvalidData,
                "{selected:?}"
            );
        }
    }

    #[test]
    fn code_cannot_answer_choice() {
        let key = choice(Selection::Single, &[0, 100]);
        let code = read_work(&job("python", "sum", "print(1)")).unwrap();
        assert_matches!(
            choice_score(&key, &code),
            Err(error) if error.kind() == io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn queued_work_is_checked() {
        for work in [
            json!({}),
            json!({"type": "code", "language_pack": "python", "source": "print(0)"}),
            json!({"type": "code", "language_pack": "python", "files": [{"path": "../x", "source": ""}]}),
        ] {
            assert_matches!(
                read_work(&queued("sum", work)),
                Err(error) if error.kind() == io::ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn choice_cannot_be_judged() {
        let (content, courses) = log200("choice-judged");
        let result = prepare_job(
            &packs(),
            &content,
            &courses,
            &final_answer(),
            &closing_after(60),
        );
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn entry_file_is_required() {
        let (content, courses) = log200("entry-required");
        let files = json!([{"path": "lib.py", "source": "print(3)"}]);
        let job = queued(
            "sum",
            json!({"type": "code", "language_pack": "python", "files": files}),
        );
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn undrawn_exercise_is_denied() {
        let (content, courses) = log200("undrawn");
        let job = job("python", "product", "print(3)");
        let result = exercise(&content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn closed_choice_item_is_denied() {
        let (content, courses) = log200("choice-after-closing");
        let result = exercise(&content, &courses, &final_answer(), &closing_after(10));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn submitted_before_close_is_judged() {
        let (content, courses) = log200("submitted-before-closing");
        let packs = packs();
        let plan = prepare_job(
            &packs,
            &content,
            &courses,
            &job("python", "sum", ""),
            &closing_after(60),
        )
        .unwrap();
        assert_eq!(cases(plan).len(), 1);
    }

    #[test]
    fn precheck_keeps_only_visible() {
        let (content, courses) = log200("precheck-visible");
        let assessment = content.join("log200/abc123/exercises/sum/assessment");
        declare_case(&assessment, Visibility::Visible);
        let mut job = job("python", "sum", "");
        job.kind = JobKind::Precheck;
        let packs = packs();
        let plan = prepare_job(&packs, &content, &courses, &job, &closing_after(60)).unwrap();
        let kinds: Vec<Visibility> = cases(plan)
            .into_iter()
            .map(|(visibility, _)| visibility)
            .collect();
        assert_eq!(kinds, [Visibility::Visible]);
    }

    #[test]
    fn precheck_needs_a_visible_case() {
        let (content, courses) = log200("precheck-hidden-only");
        let mut job = job("python", "sum", "");
        job.kind = JobKind::Precheck;
        let packs = packs();
        let result = prepare_job(&packs, &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn unvalidated_example_refused() {
        let (content, courses) = log200("unvalidated-example");
        let exercise = content.join("log200/abc123/exercises/sum");
        declare_case(&exercise.join("assessment"), Visibility::Visible);
        fs::write(exercise.join(MANIFEST), "title = \"Sum\"\n[code]\n").unwrap();
        let job = job("python", "sum", "");
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(
            result,
            Err(error) if error.kind() == io::ErrorKind::InvalidData
                && error.to_string().contains("no hidden case validates")
        );
    }

    #[test]
    fn submitted_after_close_is_denied() {
        let (content, courses) = log200("submitted-after-closing");
        let packs = packs();
        let result = prepare_job(
            &packs,
            &content,
            &courses,
            &job("python", "sum", ""),
            &closing_after(10),
        );
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn unknown_language_pack_is_unsupported() {
        let (content, courses) = log200("unknown-pack");
        let packs = packs();
        let result = prepare_job(
            &packs,
            &content,
            &courses,
            &job("invalid", "sum", ""),
            &closing_after(60),
        );
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::Unsupported);
    }

    #[test]
    fn unpublished_activity_not_found() {
        let (content, courses) = log200("unpublished");
        let job = Job {
            activity: "missing".to_string(),
            ..job("python", "sum", "")
        };
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::NotFound);
    }

    #[test]
    fn another_courses_cases_are_never_read() {
        let (content, courses) = log200("another-course");
        let mut job = job("python", "sum", "");
        job.course = "log201".to_string();
        let packs = packs();
        let result = prepare_job(&packs, &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::NotFound);
    }

    #[test]
    fn job_keeps_its_release() {
        let (content, courses) = log200("release-tests");
        add_release(&content, &courses, "def456");
        let hidden = content.join("log200/def456/exercises/sum/assessment/hidden");
        fs::write(hidden.join("hidden.out"), "4").unwrap();

        for (release, expected) in [("def456", "4"), ("abc123", "3")] {
            let job = Job {
                release: release.to_string(),
                ..job("python", "sum", "")
            };
            let plan = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
            let cases = cases(plan.unwrap());
            assert_eq!(cases[0].1.data.expected, expected.as_bytes());
        }
    }

    #[test]
    fn generated_case_reads_its_data() {
        let (content, courses) = log200("generated-case");
        let sum = content.join("log200/abc123/exercises/sum");
        let hidden = sum.join("assessment/hidden");
        fs::remove_dir_all(&hidden).unwrap();
        fs::create_dir_all(&hidden).unwrap();
        let list = "[[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
        fs::write(hidden.join("cases.toml"), list).unwrap();
        fs::create_dir_all(sum.join("generators/big")).unwrap();
        let job = job("python", "sum", "");
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::NotFound);

        let data = content.join("log200/abc123/generated/hidden/sum");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("large.in"), "1 2").unwrap();
        fs::write(data.join("large.out"), "3").unwrap();
        let plan = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        let cases = cases(plan.unwrap());
        assert_eq!(cases[0].0, Visibility::Hidden);
        assert_eq!(cases[0].1.data.input, b"1 2");
        assert_eq!(cases[0].1.data.expected, b"3");
    }

    #[test]
    fn release_must_be_a_hash() {
        let (content, courses) = log200("release-hash");
        let job = Job {
            release: "../abc123".to_string(),
            ..job("python", "sum", "")
        };
        let result = prepare_job(&packs(), &content, &courses, &job, &closing_after(60));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    fn set_time(content: &Path, time_ms: u32) {
        let manifest = format!("title = \"Sum\"\n[code]\ntime_ms = {time_ms}\n");
        fs::write(
            content.join("log200/abc123/exercises/sum").join(MANIFEST),
            manifest,
        )
        .unwrap();
    }

    #[test]
    fn every_plan_has_its_time() {
        let (content, courses) = log200("time-limit");
        let packs = packs();
        let time = |job: &Job| {
            let exercise = exercise(&content, &courses, job, &closing_after(60)).unwrap();
            let work = read_work(job).unwrap();
            prepare(&packs, &exercise, job.kind, &work).unwrap().time
        };
        assert_eq!(time(&job("python", "sum", "")), Duration::from_secs(10));
        set_time(&content, 1500);
        assert_eq!(time(&job("python", "sum", "")), Duration::from_millis(1500));
        publish_tests(&courses, C_TESTS);
        assert_eq!(time(&c_job(JobKind::Check)), Duration::from_millis(1500));
    }

    async fn verdicts(id: u128, exercise: &Exercise, source: &str) -> Vec<Verdict> {
        let job = Job {
            id: Uuid::from_u128(id),
            ..job("python", "sum", source)
        };
        let work = read_work(&job).unwrap();
        let packs = packs();
        let Prepared {
            pack,
            files,
            time,
            plan,
        } = prepare(&packs, exercise, job.kind, &work).unwrap();
        let Plan::Cases { cases, compare } = plan else {
            panic!("{plan:?}");
        };
        let cases = Cases {
            list: &cases,
            compare,
        };
        judge(&job, pack, files, time, cases, async |_| Ok(()))
            .await
            .unwrap()
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn reference_passes_sum() {
        let sum = "import sys; print(sum(map(int, sys.stdin.read().split())))";
        let exercise = Exercise {
            id: "sum".parse().unwrap(),
            released: examples().join("exercises/sum"),
            content: examples().to_path_buf(),
        };
        assert_eq!(verdicts(1, &exercise, sum).await, [Verdict::Passed; 5]);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn slow_program_times_out() {
        let (content, courses) = log200("slow-program");
        let slow = "import time; time.sleep(2); print(3)";
        let job = job("python", "sum", slow);
        let exercise = exercise(&content, &courses, &job, &closing_after(60)).unwrap();
        assert_eq!(verdicts(2, &exercise, slow).await, [Verdict::Passed]);
        set_time(&content, 1000);
        assert_eq!(verdicts(2, &exercise, slow).await, [Verdict::TimedOut]);
    }

    fn sum_in_python() -> Value {
        let source = "import sys; print(sum(map(int, sys.stdin.read().split())))";
        json!({"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": source}]})
    }

    async fn enqueue(pool: &PgPool, release: &str, work: Value) -> Uuid {
        sqlx::query(
            "INSERT INTO schedules (space, activity, opens_at) VALUES ('log200', 'sum', now() - interval '1 day')",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query_scalar(
            "INSERT INTO jobs (contract, release, space, activity, exercise, work, author) \
             VALUES (1, $1, 'log200', 'sum', 'sum', $2, '00000000-0000-0000-0000-000000000001') RETURNING id",
        )
        .bind(release)
        .bind(work)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn settled(pool: &PgPool, job: Uuid) -> (String, Value) {
        loop {
            let (state, result): (String, Option<Value>) =
                sqlx::query_as("SELECT state::text, result FROM jobs WHERE id = $1")
                    .bind(job)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            if state != "waiting" && state != "running" {
                return (state, result.unwrap_or_default());
            }
            time::sleep(Duration::from_millis(100)).await;
        }
    }

    // The state and the result a worker leaves on a job of `sum`
    async fn served(
        options: PgPoolOptions,
        database: PgConnectOptions,
        (content, courses): (PathBuf, PathBuf),
        release: &str,
        work: Value,
    ) -> (String, Value) {
        let pool = options.connect_with(database.clone()).await.unwrap();
        let job = enqueue(&pool, release, work).await;
        let worker = Worker {
            database,
            content,
            courses,
            packs: packs(),
        };
        tokio::select! {
            served = worker.serve(future::pending()) => panic!("{served:?}"),
            settled = time::timeout(Duration::from_mins(1), settled(&pool, job)) => settled.unwrap(),
        }
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and Docker with runsc"]
    async fn worker_judges_queued_job(options: PgPoolOptions, database: PgConnectOptions) {
        let log200 = log200("worker");
        let (state, result) = served(options, database, log200, "abc123", sum_in_python()).await;
        assert_eq!(state, "done");
        assert_eq!(result["cases"], json!(["passed"]));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and Docker with runsc"]
    async fn worker_runs_unit_tests(options: PgPoolOptions, database: PgConnectOptions) {
        let (content, courses) = log200("worker-tests");
        publish_tests(&courses, C_TESTS);
        let suites = content.join("log200/abc123/exercises/sum/assessment/c");
        for (suite, test, expected) in [("visible", "test_a", 3), ("hidden", "test_b", 4)] {
            fs::create_dir_all(suites.join(suite)).unwrap();
            let source = format!(
                "#include \"unity.h\"\nint sum(int a, int b);\nvoid setUp(void) {{}}\nvoid tearDown(void) {{}}\n\
                 void {test}(void) {{ TEST_ASSERT_EQUAL_INT({expected}, sum(1, 2)); }}\n"
            );
            fs::write(suites.join(suite).join(format!("{test}.c")), source).unwrap();
        }
        let sum = "int sum(int a, int b) { return a + b; }\n";
        let work = json!({"type": "code", "language_pack": "c", "files": [{"path": "sum.c", "source": sum}]});
        let log200 = (content, courses);
        let (state, result) = served(options, database, log200, "abc123", work).await;
        assert_eq!(state, "done");
        assert_eq!(result["cases"], json!(["passed", "failed"]));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn worker_scores_a_choice(options: PgPoolOptions, database: PgConnectOptions) {
        let (content, courses) = log200("worker-choice");
        write_choice(
            &content,
            "selection = \"multiple\"\nweights = [50, 50, -100]",
        );
        let work = json!({"type": "choice", "selected": [1]});
        let log200 = (content, courses);
        let (state, result) = served(options, database, log200, "abc123", work).await;
        assert_eq!(state, "done");
        assert_eq!(result["score"], json!(50));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn broken_key_fails_job(options: PgPoolOptions, database: PgConnectOptions) {
        let (content, courses) = log200("worker-broken-key");
        write_choice(&content, "weights = []");
        let log200 = (content, courses);
        let (state, _) = served(options, database, log200, "abc123", sum_in_python()).await;
        assert_eq!(state, "failed");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn worker_fails_unknown_release(options: PgPoolOptions, database: PgConnectOptions) {
        let log200 = log200("worker-unknown");
        let (state, _) = served(options, database, log200, "def456", sum_in_python()).await;
        assert_eq!(state, "failed");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn idle_worker_waits(_: PgPoolOptions, database: PgConnectOptions) {
        let (content, courses) = log200("worker-idle");
        let worker = Worker {
            database,
            content,
            courses,
            packs: packs(),
        };
        let mut rounds = 0;
        let count = future::poll_fn(|_| {
            rounds += 1;
            Poll::Pending
        });
        let served = time::timeout(POLL * 3 / 2, worker.serve(count)).await;
        assert!(served.is_err(), "{served:?}");
        assert!(rounds <= 2, "{rounds}");
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn worker_stops_when_told(_: PgPoolOptions, database: PgConnectOptions) {
        let (content, courses) = log200("worker-stop");
        let worker = Worker {
            database,
            content,
            courses,
            packs: packs(),
        };
        worker.serve(future::ready(())).await.unwrap();
    }
}
