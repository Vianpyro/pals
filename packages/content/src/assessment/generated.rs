//! The data of generated cases, written by `judge prove` and read by the judges (ADR-0048, D56)

use std::{
    io,
    path::{Path, PathBuf},
};

use contracts::Id;

use super::{Data, list::read_file};
use crate::Visibility;

/// One visibility's directory, so a reader of the visible data is never given the hidden ones
#[derive(Debug, Clone)]
pub struct Generated(PathBuf);

impl Generated {
    pub fn at(dir: &Path) -> Self {
        Self(dir.to_path_buf())
    }

    /// In what `judge prove` left, or in a release's content on a judge
    pub fn within(root: &Path, visibility: Visibility) -> Self {
        Self(root.join("generated").join(visibility.dir()))
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }

    /// The input and the expected output
    pub fn files(&self, exercise: &Id, case: &Id) -> [PathBuf; 2] {
        let dir = self.0.join(exercise.as_str());
        ["in", "out"].map(|extension| dir.join(format!("{}.{extension}", case.as_str())))
    }

    pub fn read(&self, exercise: &Id, case: &Id) -> io::Result<Data> {
        let read = |file: PathBuf| {
            read_file(&file).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", file.display()))
            })
        };
        let [input, expected] = self.files(exercise, case);
        Ok(Data {
            input: read(input)?,
            expected: read(expected)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{Visibility::Hidden, fixtures::temp_dir};

    #[test]
    fn data_read_by_exercise_and_case() {
        let root = temp_dir("generated-read");
        let dir = root.join("generated/hidden/sum");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("large.in"), "1 2").unwrap();
        fs::write(dir.join("large.out"), "3").unwrap();
        let hidden = Generated::within(&root, Hidden);
        assert_eq!(
            Generated::at(hidden.dir()).files(&id("sum"), &id("large")),
            hidden.files(&id("sum"), &id("large"))
        );
        let data = hidden.read(&id("sum"), &id("large")).unwrap();
        assert_eq!(
            data,
            Data {
                input: b"1 2".to_vec(),
                expected: b"3".to_vec()
            }
        );
    }

    #[test]
    fn missing_data_is_named() {
        let root = temp_dir("generated-missing");
        let error = Generated::at(&root)
            .read(&id("sum"), &id("large"))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        let file = root.join("sum/large.in");
        assert!(
            error.to_string().starts_with(file.to_str().unwrap()),
            "{error}"
        );
    }

    fn id(name: &str) -> Id {
        name.parse().unwrap()
    }
}
