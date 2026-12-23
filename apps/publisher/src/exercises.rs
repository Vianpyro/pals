//! The exercises of a content repository (ADR-0005)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use contracts::Id;

use crate::{Failure, program::directories};

pub fn exercises(content: &Path) -> Result<BTreeMap<Id, PathBuf>, Failure> {
    let dirs = directories(&content.join("exercises"))?;
    Ok(dirs.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};

    fn content_with(name: &str, ids: &[&str]) -> PathBuf {
        let content = temp_dir(name);
        fs::create_dir_all(content.join("exercises")).unwrap();
        for id in ids {
            fs::create_dir_all(content.join("exercises").join(id)).unwrap();
        }
        content
    }

    #[test]
    fn exercises_are_sorted_by_identifier() {
        let found = exercises(&content_with("exercises-sorted", &["sum", "hello"])).unwrap();
        assert_eq!(
            found.keys().map(Id::as_str).collect::<Vec<_>>(),
            ["hello", "sum"]
        );
    }

    #[test]
    fn invalid_identifier_is_refused() {
        assert_invalid(exercises(&content_with("exercises-name", &["Sum"])));
    }

    #[test]
    fn every_entry_is_checked() {
        let content = content_with("exercises-every", &["sum", "Sum", "B"]);
        let found = assert_invalid(exercises(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(
            files.collect::<Vec<_>>(),
            ["B", "Sum"].map(|id| content.join("exercises").join(id))
        );
    }

    #[test]
    fn file_is_not_an_exercise() {
        let content = content_with("exercises-file", &[]);
        fs::write(content.join("exercises").join("notes"), "").unwrap();
        assert_invalid(exercises(&content));
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_link_is_not_an_exercise() {
        let content = content_with("exercises-link", &[]);
        let link = content.join("exercises").join("link");
        std::os::unix::fs::symlink(std::env::temp_dir(), &link).unwrap();
        assert_invalid(exercises(&content));
    }
}
