//! A command run in a gVisor container through the Docker CLI, argv only (ADR-0002, ADR-0018)

use std::{
    io,
    path::Path,
    process::{ExitStatus, Stdio},
    time::Duration,
};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, copy, sink},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::{self, Instant},
    try_join,
};

use crate::{
    Pack, Submission,
    suite::{End, Nonce},
};

/// gVisor, as registered with Docker
const RUNTIME: &str = "runsc";
const MOUNT: &str = "/submission";
pub(crate) const BUILD: &str = "/build";
const RUNNER: &str = "/runner";
pub(crate) const TESTS: &str = "/tests";

// Doesn't depend on the image's `/etc/passwd`
const SANDBOX_USER: u32 = 65534;

// Fixed limits
const MEMORY: u64 = 256 * 1024 * 1024; // 256 MiB
const CPUS: &str = "1";
const PIDS: &str = "64";

// Drop long outputs (>16 MiB)
pub(super) const MAX_OUTPUT: u64 = 16 * 1024 * 1024;

// An expected output the sandbox cuts could never match
const _: () = assert!(content::assessment::MAX_CASE_FILE <= MAX_OUTPUT);

// What a student reads of the compiler, and the largest file it may write
const MAX_DIAGNOSTICS: u64 = 64 * 1024;
const MAX_BUILD_FILE: u64 = 64 * 1024 * 1024;

/// `gate.sh`, which starts every sandbox
const GATE: &str = "/gate";
const READY: &[u8] = b"ready\n";
const START_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum Outcome {
    Exited { status: ExitStatus, stdout: Vec<u8> },
    TimedOut,
}

/// A job's build, which every run of the job reads, and what the compiler said of it
#[derive(Debug)]
pub struct Build {
    pub diagnostics: Vec<u8>,
}

#[derive(Debug)]
pub enum BuildFailure {
    Failed { diagnostics: Vec<u8> },
    TimedOut,
}

/// What a build step mounts beside the submission and the build it writes
#[derive(Clone, Copy)]
pub(crate) enum Step<'a> {
    /// The student's files, and the pack's own compiler if it has one: the student reads its diagnostics (ADR-0030)
    Compile { compiler: Option<&'a Path> },
    /// The pack's runner and the exercise's tests too, which the student never reads (ADR-0045)
    Link { runner: &'a Path, tests: &'a Path },
}

impl<'a> Step<'a> {
    fn mounts(self) -> Vec<(&'a Path, &'static str)> {
        match self {
            Self::Compile { compiler } => compiler.map(|dir| (dir, RUNNER)).into_iter().collect(),
            Self::Link { runner, tests } => vec![(runner, RUNNER), (tests, TESTS)],
        }
    }
}

/// Only a build step writes the build; a run reads it (ADR-0033)
#[derive(Clone, Copy)]
enum Stage<'a> {
    Build(Step<'a>),
    Run,
}

impl Stage<'_> {
    fn name(self) -> &'static str {
        match self {
            Self::Build(_) => "build",
            Self::Run => "run",
        }
    }
}

/// Whether a line of a suite's run ended a test, which gives the next one its own time
#[derive(Clone, Copy)]
pub(crate) enum Progress {
    TestEnded,
    Unchanged,
    /// A test ended and the judge needs no more: the run stops at once
    Enough,
}

pub async fn run_in_sandbox(
    name: &str,
    pack: &Pack,
    submission: &Submission,
    command: &[String],
    input: &[u8],
    timeout: Duration,
) -> io::Result<Outcome> {
    let mut docker = container(name, pack, submission, Stage::Run);
    docker.args(command);
    let finished = sandboxed(name, docker, input, MAX_OUTPUT, timeout);
    Ok(match finished.await? {
        Some((status, stdout)) => Outcome::Exited { status, stdout },
        None => Outcome::TimedOut,
    })
}

pub(crate) async fn build_in_sandbox(
    name: &str,
    pack: &Pack,
    submission: &Submission,
    step: Step<'_>,
    command: &[String],
    timeout: Duration,
) -> io::Result<Result<Build, BuildFailure>> {
    let mut docker = container(name, pack, submission, Stage::Build(step));
    docker.args(command);
    let finished = sandboxed(name, docker, b"", MAX_DIAGNOSTICS, timeout);
    Ok(match finished.await? {
        Some((status, diagnostics)) if status.success() => Ok(Build { diagnostics }),
        Some((_, diagnostics)) => Err(BuildFailure::Failed { diagnostics }),
        None => Err(BuildFailure::TimedOut),
    })
}

pub(crate) async fn run_suite_in_sandbox(
    name: &str,
    pack: &Pack,
    submission: &Submission,
    command: &[String],
    nonce: &Nonce,
    timeout: Duration,
    mut read: impl AsyncFnMut(&[u8]) -> io::Result<Progress>,
) -> io::Result<End> {
    remove(name).await?; // Left by a judge killed mid-run: its name would conflict
    let mut docker = container(name, pack, submission, Stage::Run);
    docker.args(command);
    let sandbox = Sandbox::start(name, docker).await?;
    let end = follow(sandbox, nonce, timeout, &mut read).await;
    remove(name).await?;
    end
}

/// A started sandbox, whose program waits for tyhe judge's signal
struct Sandbox {
    child: Child,
    stdin: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Sandbox {
    async fn start(name: &str, mut docker: Command) -> io::Result<Self> {
        remove(name).await?;
        let mut child = docker
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let not_piped = || io::Error::other("a sandbox stream is not piped");
        let stdin = child.stdin.take().ok_or_else(not_piped)?;
        let mut output = BufReader::new(child.stdout.take().ok_or_else(not_piped)?);

        let mut line = Vec::new();
        let said = time::timeout(START_TIMEOUT, output.read_until(b'\n', &mut line)).await;
        if said.is_err() || line != READY {
            remove(name).await?;
            return Err(io::Error::other(format!(
                "{name}: the sandbox never started"
            )));
        }
        Ok(Self {
            child,
            stdin,
            output,
        })
    }
}

/// The judge's signal, the the program's whole input
async fn signal(mut stdin: ChildStdin, input: &[u8]) -> io::Result<()> {
    let written = async {
        stdin.write_all(b"\n").await?;
        stdin.write_all(input).await
    };
    match written.await {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

async fn follow(
    sandbox: Sandbox,
    nonce: &Nonce,
    timeout: Duration,
    read: &mut impl AsyncFnMut(&[u8]) -> io::Result<Progress>,
) -> io::Result<End> {
    let Sandbox {
        mut child,
        stdin,
        mut output,
    } = sandbox;
    // A nonce fits the pipe's buffer: written whole before any output is read
    signal(stdin, format!("{}\n", nonce.as_str()).as_bytes()).await?;

    let mut kept = (&mut output).take(MAX_OUTPUT);
    let mut deadline = Instant::now() + timeout;
    let mut line = Vec::new();
    loop {
        line.clear();
        let Ok(read_line) = time::timeout_at(deadline, kept.read_until(b'\n', &mut line)).await
        else {
            return Ok(End::TimedOut);
        };
        read_line?;
        if line.pop_if(|byte| *byte == b'\n').is_none() {
            break;
        }
        match read(&line).await? {
            Progress::TestEnded => deadline = Instant::now() + timeout,
            Progress::Unchanged => {}
            Progress::Enough => return Ok(End::Stopped),
        }
    }

    let exit = async {
        copy(&mut output, &mut sink()).await?;
        child.wait().await
    };
    match time::timeout_at(deadline, exit).await {
        Ok(status) => status.map(|_| End::Exited),
        Err(_) => Ok(End::TimedOut),
    }
}

/// The exit and the first `limit` bytes of output, or `None` when the time ran out
async fn sandboxed(
    name: &str,
    docker: Command,
    input: &[u8],
    limit: u64,
    timeout: Duration,
) -> io::Result<Option<(ExitStatus, Vec<u8>)>> {
    let Sandbox {
        mut child,
        stdin,
        mut output,
    } = Sandbox::start(name, docker).await?;
    let finished = time::timeout(timeout, async {
        let read = async {
            let mut kept = Vec::new();
            (&mut output).take(limit).read_to_end(&mut kept).await?;
            copy(&mut output, &mut sink()).await?;
            Ok::<_, io::Error>(kept)
        };
        let ((), kept) = try_join!(signal(stdin, input), read)?;
        Ok((child.wait().await?, kept))
    })
    .await;
    remove(name).await?;
    finished.ok().transpose()
}

fn container(name: &str, pack: &Pack, submission: &Submission, stage: Stage<'_>) -> Command {
    let memory = MEMORY.to_string();
    let mut docker = Command::new("docker");
    let build = submission.build().display();
    docker
        .args(["run", "--interactive"])
        .args(["--name", name, "--runtime", RUNTIME])
        .args(["--pull", "never"])
        .args(["--log-driver", "none", "--network", "none"]) // Docker would keep the program's output on the host and logs would be lost otherwise
        .arg("--read-only")
        .args(["--memory", &memory]) // Hard limit on RAM available to the sandbox
        .args(["--memory-swap", &memory]) // No additional swap beyond the RAM limit
        .args(["--cpus", CPUS]) // Limits CPU time so CPU-bound programs cannot monopolize the whole CPU
        .args(["--pids-limit", PIDS]) // Prevents fork/thread bombs
        .args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"])
        .arg("--user")
        .arg(format!("{SANDBOX_USER}:{SANDBOX_USER}"))
        .arg("--mount")
        .arg(format!(
            "type=bind,src={},dst={MOUNT},readonly",
            submission.dir().display()
        ))
        .arg("--mount")
        .arg(format!(
            "type=bind,src={},dst={GATE},readonly",
            submission.gate().display()
        ));

    match stage {
        // A build step writes the build and its temporary files, each file bounded
        Stage::Build(step) => {
            docker
                .arg("--mount")
                .arg(format!("type=bind,src={build},dst={BUILD}"))
                .args(["--tmpfs", "/tmp"])
                .arg("--ulimit")
                .arg(format!("fsize={MAX_BUILD_FILE}"));
            for (src, dst) in step.mounts() {
                docker.arg("--mount").arg(format!(
                    "type=bind,src={},dst={dst},readonly",
                    src.display()
                ));
            }
        }
        Stage::Run => {
            docker
                .arg("--mount")
                .arg(format!("type=bind,src={build},dst={BUILD},readonly"));
        }
    };

    for (variable, value) in &pack.env {
        docker.arg("--env").arg(format!("{variable}={value}"));
    }

    docker
        .args(["--workdir", MOUNT])
        .arg(&pack.image)
        .args([GATE, stage.name()]);
    docker
}

async fn remove(name: &str) -> io::Result<()> {
    Command::new("docker")
        .args(["rm", "--force", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_packs;
    use contracts::{File, Files};
    use std::{
        assert_matches, env, fs,
        path::{Path, PathBuf},
    };

    fn entry(pack: &Pack, code: &str) -> Files {
        let file = File {
            path: pack.stdio().source().clone(),
            source: code.to_string(),
        };
        vec![file].try_into().unwrap()
    }

    const START: Duration = Duration::from_mins(1);
    const DEADLINE: Duration = Duration::from_secs(5);

    fn test_container(name: &str) -> String {
        format!("judge-test-{name}")
    }

    // The deployed pack: its pinned image is the one the judge runs
    fn python_pack() -> Pack {
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/languages");
        let mut packs = read_packs(&packs).unwrap();
        packs.remove(&"python".parse().unwrap()).unwrap()
    }

    async fn sandboxed(
        name: &str,
        pack: &Pack,
        code: &str,
        input: &[u8],
        timeout: Duration,
    ) -> io::Result<Outcome> {
        let name = test_container(name);
        let submission = Submission::write(&name, &entry(pack, code)).unwrap();
        run_in_sandbox(&name, pack, &submission, &pack.stdio().run, input, timeout).await
    }

    async fn python(name: &str, code: &str, input: &[u8], timeout: Duration) -> Outcome {
        sandboxed(name, &python_pack(), code, input, timeout)
            .await
            .unwrap()
    }

    // A pack Docker cannot start: the code never runs
    async fn broken(name: &str, pack: Pack) -> io::Result<Outcome> {
        sandboxed(name, &pack, "print(1)", b"", START).await
    }

    async fn exists(name: &str) -> bool {
        Command::new("docker")
            .args(["container", "inspect"])
            .arg(test_container(name))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap()
            .success()
    }

    #[track_caller]
    fn assert_failed(outcome: Outcome) {
        assert_matches!(outcome, Outcome::Exited { status, .. } if !status.success());
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn command_runs_as_nobody() {
        let ids = format!("{SANDBOX_USER} {SANDBOX_USER}\n");
        assert_matches!(
            python("nobody", "import os; print(os.getuid(), os.getgid())", b"", START).await,
            Outcome::Exited { status, stdout } if status.success() && stdout == ids.as_bytes()
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn network_is_unreachable() {
        let connect = "import socket; socket.create_connection(('1.1.1.1', 53), timeout=5)";
        assert_failed(python("network", connect, b"", START).await);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn filesystem_is_read_only() {
        let write = "open('/var/tmp/escape', 'w')";
        assert_failed(python("read-only", write, b"", START).await);
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn submission_is_mounted_read_only() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let name = test_container("read-only-mount");
        let pack = python_pack();
        let submission = Submission::write(&name, &entry(&pack, "open('written', 'w')")).unwrap();
        fs::set_permissions(submission.dir(), fs::Permissions::from_mode(0o777)).unwrap();
        let outcome = run_in_sandbox(&name, &pack, &submission, &pack.stdio().run, b"", START)
            .await
            .unwrap();
        assert_failed(outcome);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn run_cannot_write_build() {
        assert_failed(python("build-read-only", "open('/build/x', 'w')", b"", START).await);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn memory_is_limited() {
        let flood = format!("b'A' * {}", 2 * MEMORY);
        assert_failed(python("memory", &flood, b"", START).await);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn stdout_is_bounded() {
        let flood = format!("import sys; sys.stdout.write('A' * {})", 2 * MAX_OUTPUT);
        assert_matches!(
            python("flood", &flood, b"", START).await,
            Outcome::Exited { status, stdout } if status.success() && stdout.len() as u64 == MAX_OUTPUT
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn endless_command_is_cleaned_up() {
        let outcome = python("endless", "while True: pass", b"", DEADLINE).await;
        assert_matches!(outcome, Outcome::TimedOut);
        assert!(!exists("endless").await, "the container is still there");
    }

    // Docker uses these codes for its own failures: the program may still exit with them
    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn program_keeps_docker_exit_codes() {
        for code in [125, 126, 127] {
            let name = format!("exit-{code}");
            let exit = format!("import sys; sys.exit({code})");
            assert_matches!(
                python(&name, &exit, b"", START).await,
                Outcome::Exited { status, .. } if status.code() == Some(code)
            );
            assert!(!exists(&name).await, "the container is still there");
        }
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn missing_image_is_an_error() {
        let pack = Pack {
            image: "judge-test/missing:never".into(),
            ..python_pack()
        };
        assert!(broken("missing-image", pack).await.is_err());
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn missing_command_is_an_error() {
        let mut pack = python_pack();
        pack.stdio.run = vec!["missing-command".into()];
        assert!(broken("missing-command", pack).await.is_err());
        assert!(
            !exists("missing-command").await,
            "the container is still there"
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn non_executable_command_is_an_error() {
        let mut pack = python_pack();
        pack.stdio.run = vec!["/etc/passwd".into()];
        assert!(broken("non-executable", pack).await.is_err());
        assert!(
            !exists("non-executable").await,
            "the container is still there"
        );
    }

    // Left by a judge killed mid-case: its name would conflict and Docker would exit with 125
    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn leftover_container_is_replaced() {
        remove(&test_container("leftover")).await.unwrap(); // left by a previous failed run
        let created = Command::new("docker")
            .args(["create", "--name"])
            .arg(test_container("leftover"))
            .args([&python_pack().image, "true"])
            .stdout(Stdio::null())
            .status()
            .await
            .unwrap();
        assert!(created.success());
        assert_matches!(
            python("leftover", "print(1)", b"", START).await,
            Outcome::Exited { status, stdout } if status.success() && stdout == b"1\n"
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn start_is_not_timed() {
        let code = "import time\n\
                    time.sleep(3)\n\
                    print('ready', flush=True)\n\
                    input()\n\
                    print(input())";
        let pack = python_pack();
        let name = test_container("slow-start");
        let submission = Submission::write(&name, &entry(&pack, code)).unwrap();
        let mut slow = Command::new("docker");
        slow.args(["run", "--interactive", "--name", &name, "--mount"])
            .arg(format!(
                "type=bind,src={},dst={MOUNT}",
                submission.dir().display()
            ))
            .args(["--workdir", MOUNT, &pack.image])
            .args(&pack.stdio().run);
        let timeout = Duration::from_secs(2);
        let finished = super::sandboxed(&name, slow, b"in\n", MAX_OUTPUT, timeout).await;
        assert_matches!(
            finished.unwrap(),
            Some((status, output)) if status.success() && output == b"in\n"
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn program_waits_for_signal() {
        let pack = python_pack();
        let name = test_container("signal");
        let submission = Submission::write(&name, &entry(&pack, "print(1)")).unwrap();
        let mut docker = container(&name, &pack, &submission, Stage::Run);
        docker.args(&pack.stdio().run);
        let mut sandbox = Sandbox::start(&name, docker).await.unwrap();
        let mut early = [0];
        let read = time::timeout(Duration::from_secs(1), sandbox.output.read(&mut early));
        assert!(read.await.is_err(), "the program started on its own");
        remove(&name).await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn stderr_is_dropped() {
        let code = "import sys; print(2, file=sys.stderr); print(1)";
        assert_matches!(
            python("stderr", code, b"", START).await,
            Outcome::Exited { status, stdout } if status.success() && stdout == b"1\n"
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn input_reaches_stdin() {
        let sum = "import sys; print(sum(map(int, sys.stdin.read().split())))";
        assert_matches!(
            python("stdin", sum, b"3 5\n", START).await,
            Outcome::Exited { status, stdout } if status.success() && stdout == b"8\n"
        );
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn unread_input_is_not_an_error() {
        let input = vec![b'A'; 2 * MAX_OUTPUT as usize];
        assert_matches!(
            python("unread", "pass", &input, START).await,
            Outcome::Exited { status, .. } if status.success()
        );
    }

    // The pack's runner and the exercise's tests, each holding one file
    fn mounts(name: &str) -> (PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!("{}-mounts", test_container(name)));
        let _ = fs::remove_dir_all(&root); // left by a previous run
        let (runner, tests) = (root.join("runner"), root.join("tests"));
        for (dir, text) in [(&runner, "r"), (&tests, "t")] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("file"), text).unwrap();
        }
        (runner, tests)
    }

    async fn built(name: &str, step: Step<'_>, script: &str) -> Result<Build, BuildFailure> {
        let name = test_container(name);
        let pack = python_pack();
        let submission = Submission::write(&name, &entry(&pack, "")).unwrap();
        let command = ["sh", "-c", script].map(String::from);
        build_in_sandbox(&name, &pack, &submission, step, &command, START)
            .await
            .unwrap()
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn link_reads_runner_and_tests() {
        let (runner, tests) = mounts("link-reads");
        let step = Step::Link {
            runner: &runner,
            tests: &tests,
        };
        let script = "test \"$(cat /runner/file /tests/file)\" = rt && touch /build/program";
        assert_matches!(built("link-reads", step, script).await, Ok(_));
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn link_cannot_write_mounts() {
        let (runner, tests) = mounts("link-read-only");
        let step = Step::Link {
            runner: &runner,
            tests: &tests,
        };
        for dir in ["/runner", "/tests"] {
            let script = format!("touch {dir}/written");
            assert_matches!(
                built("link-read-only", step, &script).await,
                Err(BuildFailure::Failed { .. })
            );
        }
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn build_keeps_only_stderr() {
        let step = Step::Compile { compiler: None };
        let built = built("build-stderr", step, "echo out; echo err >&2").await;
        assert_matches!(built, Ok(Build { diagnostics }) if diagnostics == b"err\n");
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn compile_reads_pack_compiler() {
        let (runner, _) = mounts("compile-reads");
        let step = Step::Compile {
            compiler: Some(&runner),
        };
        let script = "test \"$(cat /runner/file)\" = r && ! test -e /tests && ! touch /runner/new";
        assert_matches!(built("compile-reads", step, script).await, Ok(_));
    }

    // The student reads the compiler's diagnostics, which could quote an included hidden test
    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn compile_mounts_no_tests() {
        let step = Step::Compile { compiler: None };
        for dir in ["/runner", "/tests"] {
            let script = format!("test -e {dir}");
            assert_matches!(
                built("compile-no-tests", step, &script).await,
                Err(BuildFailure::Failed { .. })
            );
        }
    }

    // A suite's run: each line it gave the reader, with its nonce shown as `<nonce>`
    async fn followed(
        name: &str,
        code: &str,
        timeout: Duration,
        progress: Progress,
    ) -> (Vec<String>, End) {
        let container = test_container(name);
        let pack = python_pack();
        let submission = Submission::write(&container, &entry(&pack, code)).unwrap();
        let nonce = Nonce::new().unwrap();
        let mut lines = Vec::new();
        let command = &pack.stdio().run;
        let end = run_suite_in_sandbox(
            &container,
            &pack,
            &submission,
            command,
            &nonce,
            timeout,
            async |line: &[u8]| {
                let line = String::from_utf8_lossy(line);
                lines.push(line.replace(nonce.as_str(), "<nonce>"));
                Ok(progress)
            },
        )
        .await
        .unwrap();
        assert!(!exists(name).await, "the container is still there");
        (lines, end)
    }

    const EVERY_SECOND: &str = "import time\n\
                                for _ in range(6):\n    \
                                    time.sleep(1)\n    \
                                    print('a', flush=True)";

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn suite_reads_nonce_then_lines() {
        let code = "import time\n\
                    print(input(), flush=True)\n\
                    print('a', flush=True)\n\
                    time.sleep(60)";
        let (lines, end) = followed("suite-lines", code, DEADLINE, Progress::TestEnded).await;
        assert_eq!(lines, ["<nonce>", "a"]);
        assert_matches!(end, End::TimedOut);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn test_end_resets_deadline() {
        let timeout = Duration::from_secs(4);
        let (lines, end) =
            followed("suite-progress", EVERY_SECOND, timeout, Progress::TestEnded).await;
        assert_eq!(lines.len(), 6);
        assert_matches!(end, End::Exited);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn other_lines_keep_deadline() {
        let timeout = Duration::from_secs(4);
        let (lines, end) = followed(
            "suite-no-progress",
            EVERY_SECOND,
            timeout,
            Progress::Unchanged,
        )
        .await;
        assert!(lines.len() < 6, "{lines:?}");
        assert_matches!(end, End::TimedOut);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn enough_stops_run_at_once() {
        let code = "import time\n\
                    print('a', flush=True)\n\
                    time.sleep(120)";
        let start = Instant::now();
        let (lines, end) = followed("suite-enough", code, START, Progress::Enough).await;
        assert_eq!(lines, ["a"]);
        assert_matches!(end, End::Stopped);
        assert!(start.elapsed() < START, "{:?}", start.elapsed());
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn cut_line_is_not_a_line() {
        let code = "import sys; sys.stdout.write('a\\nb')";
        let (lines, end) = followed("suite-cut", code, START, Progress::TestEnded).await;
        assert_eq!(lines, ["a"]);
        assert_matches!(end, End::Exited);
    }

    #[tokio::test]
    #[ignore = "needs Docker with runsc"]
    async fn suite_output_is_bounded() {
        let flood = format!("import sys; sys.stdout.write('A' * {})", 2 * MAX_OUTPUT);
        let (lines, end) = followed("suite-flood", &flood, START, Progress::TestEnded).await;
        assert!(lines.is_empty());
        assert_matches!(end, End::Exited);
    }
}
