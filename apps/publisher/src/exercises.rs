//! The exercises of a content repository (ADR-0005)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use contracts::Id;

use crate::{Failure, failure::all};

pub fn exercises(content: &Path) -> Result<BTreeMap<Id, PathBuf>, Failure> {
    let mut entries = fs::read_dir(content.join("exercises"))?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let found = all(entries.into_iter().map(|entry| {
        let dir = entry.path();
        let id = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<Id>().ok());
        match id {
            Some(id) if entry.file_type()?.is_dir() => Ok((id, dir)),
            _ => Err(Failure::invalid(
                &dir,
                "expected a directory named [a-z0-9-]+",
            )),
        }
    }))?;
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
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
