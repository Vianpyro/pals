//! The expected outputs an author left unwritten, written from the references (ADR-0048, D49)

use std::{collections::HashMap, fs, io, path::Path};

use content::{
    Diagnostic, Family, Visibility,
    assessment::{Data, Source, read_to_fix},
    read_manifest,
};
use contracts::Id;
use publisher::{Failure, exercises, references, unit_suites};

use super::{Reference, expected::expected_outputs};
use crate::Pack;

/// Each case whose output stays unwritten, and why
pub async fn fix(content: &Path, packs: &HashMap<Id, Pack>) -> Result<Vec<Diagnostic>, Failure> {
    let mut found = Vec::new();
    for dir in exercises(content)?.values() {
        found.extend(fix_exercise(dir, packs).await?);
    }
    Ok(found)
}

async fn fix_exercise(dir: &Path, packs: &HashMap<Id, Pack>) -> Result<Vec<Diagnostic>, Failure> {
    let Ok(manifest) = read_manifest(dir) else {
        return Ok(Vec::new());
    };
    let Family::Code(code) = &manifest.family;
    let Ok(assessment) = read_to_fix(dir, code.visible_cases) else {
        return Ok(Vec::new());
    };
    let unwritten: Vec<(Visibility, Id, Vec<u8>)> = assessment
        .into_cases()
        .into_iter()
        .filter_map(|(visibility, case)| match case.data {
            Source::Written(Data {
                input,
                expected: None,
            }) => Some((visibility, case.name, input)),
            Source::Written(_) | Source::Generated(_) => None,
        })
        .collect();
    if unwritten.is_empty() {
        return Ok(Vec::new());
    }
    let (Some(references), Some(suites)) =
        (readable(references(dir))?, readable(unit_suites(dir))?)
    else {
        return Ok(Vec::new());
    };

    let references: Vec<Reference> = references
        .iter()
        .filter_map(|(name, files)| {
            let pack = packs.get(name)?;
            let runs = pack.runs(suites.get(name), files).ok()?;
            Some(Reference {
                name,
                pack,
                files,
                runs,
            })
        })
        .collect();
    let inputs: Vec<&[u8]> = unwritten
        .iter()
        .map(|(_, _, input)| input.as_slice())
        .collect();
    let time = code.time.get() / 2;
    let outputs = match expected_outputs(dir, &references, &inputs, code.compare, time).await {
        Ok(outputs) => outputs,
        Err(Failure::Invalid(unbuilt)) => return Ok(unbuilt.into_iter().collect()),
        Err(error) => return Err(error),
    };

    let mut found = Vec::new();
    for ((visibility, name, _), output) in unwritten.iter().zip(outputs) {
        let cases = dir.join("assessment").join(visibility.dir());
        let name = name.as_str();
        match output {
            Ok(output) => write_new(&cases.join(format!("{name}.out")), &output)?,
            Err(messages) => {
                let input = cases.join(format!("{name}.in"));
                found.extend(
                    messages
                        .into_iter()
                        .map(|message| Diagnostic::file(&input, message)),
                );
            }
        }
    }

    Ok(found)
}

fn readable<T>(result: Result<T, Failure>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Failure::Invalid(_)) => Ok(None),
        Err(Failure::Io(error)) => Err(error),
    }
}

fn write_new(file: &Path, output: &[u8]) -> io::Result<()> {
    let staging = file.with_extension("out.staging");
    fs::write(&staging, output)?;
    let linked = fs::hard_link(&staging, file);
    fs::remove_file(&staging)?;
    linked
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use publisher::validate;

    use super::*;
    use crate::prove::tests::{content, packs, sum};

    // `sum` with its hidden output unwritten
    fn unwritten(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let content = content(name, files);
        fs::remove_file(sum(&content, "assessment/hidden/big.out")).unwrap();
        content
    }

    async fn fixed(content: &Path) -> Vec<(PathBuf, String)> {
        fix(content, &packs())
            .await
            .unwrap()
            .into_iter()
            .map(|diagnostic| (diagnostic.file, diagnostic.message))
            .collect()
    }

    #[tokio::test]
    async fn written_output_is_kept() {
        let content = content("fix-kept", &[("solution/python/main.py", "print(4)\n")]);
        assert_eq!(fixed(&content).await, []);
        let out = sum(&content, "assessment/hidden/big.out");
        assert_eq!(fs::read_to_string(out).unwrap(), "3");
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn unwritten_output_is_fixed() {
        let content = unwritten("fix-writes", &[("solution/python/main.py", "print(3)\n")]);
        assert_eq!(fixed(&content).await, []);
        let out = sum(&content, "assessment/hidden/big.out");
        assert_eq!(fs::read_to_string(out).unwrap(), "3\n");
        validate(&content).unwrap();
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn disagreement_writes_nothing() {
        let c = "#include <stdio.h>\nint main(void) { puts(\"4\"); }\n";
        let files = [
            ("solution/python/main.py", "print(3)\n"),
            ("solution/c/main.c", c),
        ];
        let content = unwritten("fix-disagree", &files);
        let message = "solution/c and solution/python disagree".to_string();
        let input = sum(&content, "assessment/hidden/big.in");
        assert_eq!(fixed(&content).await, [(input, message)]);
        assert!(!sum(&content, "assessment/hidden/big.out").exists());
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn unbuilt_reference_writes_nothing() {
        let files = [
            ("solution/python/main.py", "print(3)\n"),
            ("solution/c/main.c", "int main(\n"),
        ];
        let content = unwritten("fix-unbuilt", &files);
        let message = "does not build".to_string();
        assert_eq!(
            fixed(&content).await,
            [(sum(&content, "solution/c"), message)]
        );
        assert!(!sum(&content, "assessment/hidden/big.out").exists());
    }

    #[test]
    fn existing_output_is_kept() {
        let dir = env::temp_dir().join(format!("judge-fix-existing-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        let out = dir.join("big.out");
        fs::write(&out, "3").unwrap();
        let error = write_new(&out, b"4").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&out).unwrap(), "3");
        assert!(!dir.join("big.out.staging").exists());
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn reference_gets_half_time() {
        let slow = "import time\ntime.sleep(1.5)\nprint(3)\n";
        let content = unwritten("fix-half", &[("solution/python/main.py", slow)]);
        let message = "solution/python: timed out within half of time_ms".to_string();
        let input = sum(&content, "assessment/hidden/big.in");
        assert_eq!(fixed(&content).await, [(input, message)]);
    }
}
