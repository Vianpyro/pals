//! A language as data: one directory with its `pack.toml` (ADR-0013)

use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use content::TestName;
use contracts::{FilePath, Files, Id};
use serde::Deserialize;

use crate::errors::{invalid, located};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub(crate) image: String,
    #[serde(default)]
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) stdio: StdioRunner,
    pub(crate) unit: Option<UnitRunner>,
}

/// One program, run on each case's input (ADR-0013)
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StdioRunner {
    pub(crate) source: FilePath,
    /// Runs once per job before its cases, writing into `/build`, which each run reads (ADR-0033)
    #[serde(default)]
    pub(crate) compile: Vec<String>,
    pub(crate) run: Vec<String>,
    /// The pack's `stdio/`, when it brings its own compiler
    #[serde(skip)]
    compiler: Option<PathBuf>,
}

/// Compiles the student's files alone, then links one program per test file (ADR-0045)
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRunner {
    pub(crate) compile: Vec<String>,
    pub(crate) link: Vec<String>,
    pub(crate) run: Vec<String>,
    pub(crate) link_errors: Vec<String>,
    #[serde(skip)]
    runner: PathBuf,
}

const PROGRAM: &str = "{program}";
const RUNNER: &str = "unit";
const COMPILER: &str = "stdio";
const SUITE: &str = "{suite}";

/// How a pack judges work in an exercise  (ADR-0045)
#[derive(Debug, PartialEq, Eq)]
pub enum Runs<S> {
    Cases,
    Tests(S),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unjudgeable {
    NoUnitRunner,
    NoSource,
}

impl Pack {
    pub fn stdio(&self) -> &StdioRunner {
        &self.stdio
    }

    pub fn unit(&self) -> Option<&UnitRunner> {
        self.unit.as_ref()
    }

    /// On the exercise's unit tests in this pack if it has some, else on its standard I/O cases
    pub fn runs<S>(&self, suites: Option<S>, files: &Files) -> Result<Runs<S>, Unjudgeable> {
        match suites {
            Some(suites) if self.unit.is_some() => Ok(Runs::Tests(suites)),
            Some(_) => Err(Unjudgeable::NoUnitRunner),
            // The standard I/O runner starts the pack's source (ADR-0041)
            None if files.iter().any(|file| file.path == self.stdio.source) => Ok(Runs::Cases),
            None => Err(Unjudgeable::NoSource),
        }
    }
}

impl StdioRunner {
    /// The file the runner starts
    pub fn source(&self) -> &FilePath {
        &self.source
    }

    pub fn compiles(&self) -> bool {
        !self.compile.is_empty()
    }

    pub(crate) fn compile_command(&self, files: &Files) -> Vec<String> {
        expand(&self.compile, files)
    }

    pub(crate) fn compiler(&self) -> Option<&Path> {
        self.compiler.as_deref()
    }
}

impl UnitRunner {
    pub(crate) fn compile_command(&self, files: &Files) -> Vec<String> {
        expand(&self.compile, files)
    }

    pub(crate) fn link_command(&self, suite: &str, program: &str) -> Vec<String> {
        self.link
            .iter()
            .map(|arg| match arg.as_str() {
                SUITE => suite,
                PROGRAM => program,
                arg => arg,
            })
            .map(String::from)
            .collect()
    }

    pub(crate) fn run_command(&self, program: &str, tests: &[TestName]) -> Vec<String> {
        self.run
            .iter()
            .map(|arg| match arg.as_str() {
                PROGRAM => program,
                arg => arg,
            })
            .chain(tests.iter().map(TestName::as_str))
            .map(String::from)
            .collect()
    }

    pub(crate) fn runner(&self) -> &Path {
        &self.runner
    }

    pub(crate) fn shown(&self, diagnostics: &[u8]) -> Vec<u8> {
        let mut shown: Vec<String> = Vec::new();
        for line in String::from_utf8_lossy(diagnostics).lines() {
            for marker in &self.link_errors {
                let Some((_, after)) = line.split_once(marker.as_str()) else {
                    continue;
                };
                let error = format!("{marker}{}", quoted_name(after));
                if !shown.contains(&error) {
                    shown.push(error);
                }
            }
        }
        shown.join("\n").into_bytes()
    }
}

fn quoted_name(text: &str) -> &str {
    let word = text.split_whitespace().next().unwrap_or_default();
    word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}

/// Replaces each pattern with the files it matches, in path order (ADR-0041)
pub(crate) fn expand(args: &[String], files: &Files) -> Vec<String> {
    args.iter()
        .flat_map(|arg| match pattern(arg) {
            Some(extension) => files
                .iter()
                .map(|file| file.path.as_str())
                .filter(|path| path.ends_with(extension))
                .map(String::from)
                .collect(),
            None => vec![arg.clone()],
        })
        .collect()
}

// `**/*.c` matches every `.c` file in any directory. The judge expands it since no shell runs
fn pattern(arg: &str) -> Option<&str> {
    let extension = arg.strip_prefix("**/*")?;
    let name = extension.strip_prefix('.')?;
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())).then_some(extension)
}

fn patterns(file: &Path, args: &[String]) -> io::Result<()> {
    args.iter()
        .all(|arg| !arg.contains('*') || pattern(arg).is_some())
        .ok_or_else(|| invalid(file, "a pattern is not `**/*.<extension>`"))
}

pub fn read_packs(dir: &Path) -> io::Result<HashMap<Id, Pack>> {
    let packs = fs::read_dir(dir)
        .map_err(|error| located(dir, error))?
        .map(|entry| read_pack(&entry?.path()))
        .collect::<io::Result<HashMap<_, _>>>()?;
    (!packs.is_empty()).ok_or_else(|| invalid(dir, "no language pack"))?;
    Ok(packs)
}

fn read_pack(dir: &Path) -> io::Result<(Id, Pack)> {
    let id = dir
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|name| name.parse().ok())
        .ok_or_else(|| invalid(dir, "name is not an identifier"))?;
    let file = dir.join("pack.toml");
    let text = fs::read_to_string(&file).map_err(|error| located(&file, error))?;
    let mut pack: Pack =
        toml::from_str(&text).map_err(|error| invalid(&file, &error.to_string()))?;
    if let Some(unit) = &mut pack.unit {
        check_unit(&file, unit)?;
        unit.runner = dir.join(RUNNER);
        unit.runner
            .is_dir()
            .ok_or_else(|| invalid(&unit.runner, "not a directory"))?;
    }
    let compiler = dir.join(COMPILER);
    pack.stdio.compiler = compiler.is_dir().then_some(compiler);
    let stdio = &pack.stdio;
    (!stdio.run.is_empty()).ok_or_else(|| invalid(&file, "`stdio.run` is empty"))?;
    (!stdio.source.as_str().contains('/'))
        .ok_or_else(|| invalid(&file, "`stdio.source` is not a plain file name"))?;
    patterns(&file, &stdio.compile)?;
    Ok((id, pack))
}

// Each placeholder must be a whole argument of the one command the judge fills it in
fn check_unit(file: &Path, unit: &UnitRunner) -> io::Result<()> {
    let names = |args: &[String], placeholder: &str| args.iter().any(|arg| arg == placeholder);
    let only = |args: &[String], allowed: &[&str]| {
        args.iter()
            .all(|arg| !arg.contains('{') || allowed.contains(&arg.as_str()))
    };
    (names(&unit.link, SUITE) && names(&unit.link, PROGRAM))
        .ok_or_else(|| invalid(file, "`unit.link` does not name `{suite}` and `{program}`"))?;
    names(&unit.run, PROGRAM)
        .ok_or_else(|| invalid(file, "`unit.run` does not name `{program}`"))?;
    (only(&unit.compile, &[])
        && only(&unit.link, &[SUITE, PROGRAM])
        && only(&unit.run, &[PROGRAM]))
    .ok_or_else(|| invalid(file, "a `unit` placeholder is unknown or out of place"))?;
    (!unit.compile.is_empty()).ok_or_else(|| invalid(file, "`unit.compile` is empty"))?;
    (!unit.link_errors.is_empty() && unit.link_errors.iter().all(|marker| !marker.is_empty()))
        .ok_or_else(|| invalid(file, "`unit.link_errors` is empty or holds an empty marker"))?;
    patterns(file, &unit.compile)?;
    patterns(file, &unit.link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::TestName;
    use contracts::File;
    use std::{assert_matches, path::PathBuf};

    fn languages(name: &str, packs: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("judge-test-packs-{name}"));
        let _ = fs::remove_dir_all(&dir); // left by a previous run
        fs::create_dir_all(&dir).unwrap();
        for (pack, text) in packs {
            fs::create_dir_all(dir.join(pack).join("unit")).unwrap();
            fs::write(dir.join(pack).join("pack.toml"), text).unwrap();
        }
        dir
    }

    fn id(value: &str) -> Id {
        value.parse().unwrap()
    }

    const PY: &str = r#"
        image = "python:3.15-alpine"

        [stdio]
        source = "main.py"
        run = ["python3", "main.py"]
    "#;
    const OTHER: &str = r#"
        image = "other:1"

        [stdio]
        source = "Main"
        run = ["other"]
    "#;

    #[track_caller]
    fn assert_refused(name: &str, directory: &str, text: &str) {
        let result = read_packs(&languages(name, &[(directory, text)]));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    fn stdio(run: &str, extra: &str) -> String {
        format!("image = \"i\"\n\n[stdio]\nsource = \"m\"\nrun = {run}\n{extra}")
    }

    #[test]
    fn packs_are_named_by_directory() {
        let packs = read_packs(&languages("ok", &[("python", PY), ("other", OTHER)])).unwrap();
        assert_eq!(packs.len(), 2);
        let python = &packs[&id("python")];
        assert_eq!(python.image, "python:3.15-alpine");
        assert_eq!(python.stdio().source().as_str(), "main.py");
        assert_eq!(python.stdio().run, ["python3", "main.py"]);
        assert_eq!(packs[&id("other")].image, "other:1");
    }

    #[test]
    fn the_repository_packs_are_valid() {
        let dir = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packs/languages"
        ));
        let packs = read_packs(dir).unwrap();
        assert!(!packs[&id("python")].stdio().compiles());
        assert!(packs[&id("c")].stdio().compiles());
        assert!(packs[&id("java")].stdio().compiles());
        assert_eq!(packs[&id("c")].stdio().compiler(), None);
        let java = dir.join("java").join("stdio");
        assert_eq!(packs[&id("java")].stdio().compiler(), Some(java.as_path()));
        assert!(packs[&id("python")].unit().is_none());
        let unit = packs[&id("c")].unit().unwrap();
        assert_eq!(unit.runner(), dir.join("c").join("unit"));
    }

    #[test]
    fn a_missing_directory_is_named() {
        let dir = Path::new("/no/such/languages");
        let error = read_packs(dir).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("languages"));
    }

    #[test]
    fn no_pack_is_refused() {
        let result = read_packs(&languages("none", &[]));
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn missing_pack_toml_is_named() {
        let dir = languages("missing", &[]);
        fs::create_dir(dir.join("java")).unwrap();
        let error = read_packs(&dir).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("pack.toml"));
    }

    #[test]
    fn invalid_directory_name_is_refused() {
        let error = read_packs(&languages("not-an-id", &[("not an id", PY)])).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("not an identifier"));
    }

    #[test]
    fn an_unknown_field_is_refused() {
        assert_refused("typo", "python", &format!("{PY}\ntimout = 3"));
        assert_refused("typo-top", "python", &format!("timout = 3\n{PY}"));
    }

    #[test]
    fn stdio_runner_is_required() {
        assert_refused("no-stdio", "python", "image = \"i\"");
    }

    #[test]
    fn runner_fields_stay_in_runner() {
        let flat = "image = \"i\"\nsource = \"m\"\nrun = [\"m\"]";
        assert_refused("flat", "python", flat);
    }

    #[test]
    fn an_empty_run_is_refused() {
        assert_refused("empty-run", "python", &stdio("[]", ""));
    }

    #[test]
    fn source_escape_is_refused() {
        let text = stdio("[\"m\"]", "").replace("\"m\"\nrun", "\"../m\"\nrun");
        assert_refused("traversal", "python", &text);
    }

    const CC: &str = r#"
        image = "cc:1"
        env = { ASAN_OPTIONS = "detect_leaks=0" }

        [stdio]
        source = "main.c"
        compile = ["cc", "-o", "/build/main", "**/*.c", "-lm"]
        run = ["/build/main"]

        [unit]
        compile = ["cc", "-r", "-o", "/build/student.o", "**/*.c"]
        link = ["cc", "-o", "{program}", "/build/student.o", "{suite}", "/runner/main.c"]
        run = ["{program}"]
        link_errors = ["undefined reference to ", "multiple definition of "]
    "#;

    fn cc(name: &str) -> Pack {
        read_packs(&languages(name, &[("c", CC)]))
            .unwrap()
            .remove(&id("c"))
            .unwrap()
    }

    fn files(paths: &[&str]) -> Files {
        let files: Vec<File> = paths
            .iter()
            .map(|path| File {
                path: path.parse().unwrap(),
                source: String::new(),
            })
            .collect();
        files.try_into().unwrap()
    }

    #[test]
    fn pack_sets_its_environment() {
        assert_eq!(cc("cc-env").env["ASAN_OPTIONS"], "detect_leaks=0");
    }

    #[test]
    fn pattern_lists_sorted_sources() {
        let set = files(&["lib/b.c", "x.h", "main.c", "lib/b.h"]);
        assert_eq!(
            cc("cc-sorted").stdio().compile_command(&set),
            ["cc", "-o", "/build/main", "lib/b.c", "main.c", "-lm"]
        );
    }

    #[test]
    fn no_source_leaves_no_input() {
        assert_eq!(
            cc("cc-no-source").stdio().compile_command(&files(&["x.h"])),
            ["cc", "-o", "/build/main", "-lm"]
        );
    }

    #[test]
    fn pattern_must_name_extension() {
        for pattern in ["*.c", "src/**/*.c", "**/*", "**/*.c*", "**/a*.c"] {
            let text = stdio("[\"m\"]", &format!("compile = [\"cc\", \"{pattern}\"]"));
            assert_refused("bad-pattern", "c", &text);
        }
    }

    fn unit(compile: &str, link: &str, run: &str) -> String {
        let runner = format!("[unit]\ncompile = {compile}\nlink = {link}\nrun = {run}\n");
        stdio("[\"m\"]", &runner) + "link_errors = [\"undefined reference to \"]\n"
    }

    const COMPILE: &str = r#"["cc", "**/*.c"]"#;
    const LINK: &str = r#"["cc", "-o", "{program}", "{suite}"]"#;
    const RUN: &str = r#"["{program}"]"#;

    #[test]
    fn unit_commands_fill_placeholders() {
        let unit = cc("cc-unit").unit.unwrap();
        assert_eq!(
            unit.compile_command(&files(&["lib/b.c", "x.h", "a.c"])),
            ["cc", "-r", "-o", "/build/student.o", "a.c", "lib/b.c"]
        );
        assert_eq!(
            unit.link_command("/build/0.c", "/build/0"),
            [
                "cc",
                "-o",
                "/build/0",
                "/build/student.o",
                "/build/0.c",
                "/runner/main.c"
            ]
        );
        let tests: Vec<TestName> = ["test_a", "test_b"]
            .map(|name| name.parse().unwrap())
            .into();
        assert_eq!(
            unit.run_command("/build/0", &tests),
            ["/build/0", "test_a", "test_b"]
        );
    }

    #[test]
    fn unit_runner_reads_as_valid() {
        let text = unit(COMPILE, LINK, RUN);
        let packs = read_packs(&languages("unit-ok", &[("c", &text)])).unwrap();
        assert!(packs[&id("c")].unit().is_some());
    }

    #[test]
    fn unit_needs_runner_dir() {
        let dir = languages("no-runner", &[("c", CC)]);
        fs::remove_dir(dir.join("c").join("unit")).unwrap();
        let result = read_packs(&dir);
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);

        fs::write(dir.join("c").join("unit"), "").unwrap();
        let result = read_packs(&dir);
        assert_matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData);
    }

    #[test]
    fn link_names_suite_and_program() {
        assert_refused(
            "no-suite",
            "c",
            &unit(COMPILE, r#"["cc", "-o", "{program}"]"#, RUN),
        );
        assert_refused(
            "no-program",
            "c",
            &unit(COMPILE, r#"["cc", "{suite}"]"#, RUN),
        );
        assert_refused(
            "run-no-program",
            "c",
            &unit(COMPILE, LINK, r#"["/build/0"]"#),
        );
    }

    #[test]
    fn placeholder_must_be_known() {
        assert_refused(
            "unknown",
            "c",
            &unit(COMPILE, LINK, r#"["{program}", "{tests}"]"#),
        );
        assert_refused(
            "partial",
            "c",
            &unit(
                "[]",
                r#"["cc", "-o{program}", "{suite}", "{program}"]"#,
                RUN,
            ),
        );
        assert_refused("in-compile", "c", &unit(r#"["cc", "{suite}"]"#, LINK, RUN));
        assert_refused(
            "suite-in-run",
            "c",
            &unit(COMPILE, LINK, r#"["{program}", "{suite}"]"#),
        );
    }

    #[test]
    fn unit_needs_compile() {
        assert_refused("no-compile", "c", &unit("[]", LINK, RUN));
    }

    #[test]
    fn link_errors_need_markers() {
        let text = unit(COMPILE, LINK, RUN);
        let marker = r#"["undefined reference to "]"#;
        assert_refused("no-marker", "c", &text.replace(marker, "[]"));
        assert_refused("empty-marker", "c", &text.replace(marker, r#"[""]"#));
    }

    const LD: &str = "/usr/bin/ld: /tmp/ccA.o: in function `test_twice':\n\
                      suite-0.c:(.text+0x1a): undefined reference to `twice'\n\
                      /usr/bin/ld: /tmp/ccB.o: in function `test_double':\n\
                      suite-1.c:(.text+0x2b): undefined reference to `twice'\n\
                      suite-1.c:(.text+0x3c): undefined reference to `_scale'\n\
                      calc.c:(.text+0x0): multiple definition of `main'; \
                      /tmp/ccC.o:/tests/hidden/test_more.c:(.text+0x0): first defined here\n\
                      collect2: error: ld returned 1 exit status\n";

    #[test]
    fn link_errors_hide_tests() {
        let unit = cc("cc-link-errors").unit.unwrap();
        assert_eq!(
            String::from_utf8(unit.shown(LD.as_bytes())).unwrap(),
            "undefined reference to twice\n\
             undefined reference to _scale\n\
             multiple definition of main"
        );
    }

    #[test]
    fn unit_pattern_is_checked() {
        assert_refused("unit-pattern", "c", &unit(r#"["cc", "*.c"]"#, LINK, RUN));
    }

    #[test]
    fn unit_field_typo_is_refused() {
        let text = unit(COMPILE, LINK, RUN) + "lnk = []\n";
        assert_refused("unit-typo", "c", &text);
    }
}
