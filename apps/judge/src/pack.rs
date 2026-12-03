//! A language as data: one directory with its `pack.toml` (ADR-0013)

use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsStr,
    fs, io,
    path::Path,
};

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
}

/// The standard I/O runner: one program, run on each case's input (ADR-0013)
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StdioRunner {
    pub(crate) source: FilePath,
    /// Run once per job before its cases, writing into `/build`, which each run reads (ADR-0033)
    #[serde(default)]
    pub(crate) compile: Vec<String>,
    pub(crate) run: Vec<String>,
}

impl Pack {
    pub fn stdio(&self) -> &StdioRunner {
        &self.stdio
    }
}

impl StdioRunner {
    /// The file the standard I/O runner starts
    pub fn source(&self) -> &FilePath {
        &self.source
    }

    pub fn compiles(&self) -> bool {
        !self.compile.is_empty()
    }

    /// The compile command, each pattern replaced by the files it names in path order (ADR-0041)
    pub(crate) fn compile_command(&self, files: &Files) -> Vec<String> {
        self.compile
            .iter()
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
}

// `**/*.c` names every `.c` file, whatever its directory: the judge expands it, never a shell
fn pattern(arg: &str) -> Option<&str> {
    let extension = arg.strip_prefix("**/*")?;
    let name = extension.strip_prefix('.')?;
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())).then_some(extension)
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
    let pack: Pack = toml::from_str(&text).map_err(|error| invalid(&file, &error.to_string()))?;
    let stdio = &pack.stdio;
    (!stdio.run.is_empty()).ok_or_else(|| invalid(&file, "`stdio.run` is empty"))?;
    (!stdio.source.as_str().contains('/'))
        .ok_or_else(|| invalid(&file, "`stdio.source` is not a plain file name"))?;
    stdio
        .compile
        .iter()
        .all(|arg| !arg.contains('*') || pattern(arg).is_some())
        .ok_or_else(|| invalid(&file, "a `compile` pattern is not `**/*.<extension>`"))?;
    Ok((id, pack))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::File;
    use std::{assert_matches, path::PathBuf};

    fn languages(name: &str, packs: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("judge-test-packs-{name}"));
        let _ = fs::remove_dir_all(&dir); // left by a previous run
        fs::create_dir_all(&dir).unwrap();
        for (pack, text) in packs {
            fs::create_dir(dir.join(pack)).unwrap();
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
}
