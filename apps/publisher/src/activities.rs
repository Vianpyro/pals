//! The activities of a content repository: the only way a student reaches an exercise (ADR-0044)

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use content::Activity;
use contracts::Id;

use crate::{Failure, Projection, failure::all};

pub fn activities(
    content: &Path,
    exercises: &BTreeMap<Id, PathBuf>,
) -> Result<Projection, Failure> {
    let mut entries = fs::read_dir(content.join("activities"))?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let files = all(entries.iter().map(|entry| activity(entry, exercises)))?;
    Ok(files.into_iter().collect())
}

fn activity(
    entry: &fs::DirEntry,
    exercises: &BTreeMap<Id, PathBuf>,
) -> Result<(PathBuf, Vec<u8>), Failure> {
    let path = entry.path();
    let named = entry
        .file_name()
        .to_str()
        .and_then(|name| name.strip_suffix(".toml"))
        .is_some_and(|id| id.parse::<Id>().is_ok());
    (named && entry.file_type()?.is_file())
        .ok_or_else(|| Failure::invalid(&path, "expected a file named [a-z0-9-]+.toml"))?;

    let text = fs::read_to_string(&path)?;
    let activity = text
        .parse::<Activity>()
        .map_err(|error| Failure::invalid(&path, error))?;
    if let Some(exercise) = activity
        .exercises()
        .find(|exercise| !exercises.contains_key(*exercise))
    {
        return Err(Failure::invalid(
            &path,
            format!("no exercise {}", exercise.as_str()),
        ));
    }
    Ok((
        Path::new("activities").join(entry.file_name()),
        text.into_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Failure,
        fixtures::{assert_invalid, temp_dir},
    };
    use std::{assert_matches, io};

    const SUM: &str = "title = \"Somme\"\n[[slots]]\npool = [\"sum\"]\n";

    fn content_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let content = temp_dir(name);
        fs::create_dir_all(content.join("exercises/sum")).unwrap();
        fs::create_dir_all(content.join("activities")).unwrap();
        for (file, text) in files {
            fs::write(content.join("activities").join(file), text).unwrap();
        }
        content
    }

    fn published(content: &Path) -> Result<Projection, Failure> {
        activities(content, &crate::exercises(content)?)
    }

    #[test]
    fn activity_is_published_as_is() {
        let content = content_with("activities-valid", &[("weekly.toml", SUM)]);
        let files = published(&content).unwrap();
        assert_eq!(
            files.keys().map(PathBuf::as_path).collect::<Vec<_>>(),
            [Path::new("activities/weekly.toml")]
        );
        assert_eq!(files[Path::new("activities/weekly.toml")], SUM.as_bytes());
    }

    #[test]
    fn unknown_exercise_is_refused() {
        let text = SUM.replace("sum", "product");
        let content = content_with("activities-unknown", &[("weekly.toml", &text)]);
        let found = assert_invalid(published(&content));
        assert_eq!(
            found.as_slice()[0].file,
            content.join("activities/weekly.toml")
        );
        assert!(found.to_string().contains("product"), "{found}");
    }

    #[test]
    fn every_activity_is_checked() {
        let unknown = SUM.replace("sum", "product");
        let files = [("b.toml", unknown.as_str()), ("a.toml", "title = 3")];
        let content = content_with("activities-every", &files);
        let found = assert_invalid(published(&content));
        let files = found.as_slice().iter().map(|at| at.file.clone());
        assert_eq!(
            files.collect::<Vec<_>>(),
            ["a.toml", "b.toml"].map(|file| content.join("activities").join(file))
        );
    }

    #[test]
    fn invalid_activity_is_refused() {
        let text = format!("mode = \"contest\"\n{SUM}");
        let content = content_with("activities-invalid", &[("weekly.toml", &text)]);
        assert_invalid(published(&content));
    }

    #[test]
    fn invalid_file_name_is_refused() {
        for name in ["Weekly.toml", "weekly.txt", "weekly"] {
            let content = content_with("activities-name", &[(name, SUM)]);
            assert_invalid(published(&content));
        }
    }

    #[test]
    fn directory_is_not_an_activity() {
        let content = content_with("activities-dir", &[]);
        fs::create_dir(content.join("activities/weekly.toml")).unwrap();
        assert_invalid(published(&content));
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_link_is_refused() {
        let content = content_with("activities-link", &[("weekly.toml", SUM)]);
        let link = content.join("activities/link.toml");
        std::os::unix::fs::symlink(content.join("activities/weekly.toml"), link).unwrap();
        assert_invalid(published(&content));
    }

    #[test]
    fn content_needs_activities() {
        let content = content_with("activities-missing", &[]);
        fs::remove_dir(content.join("activities")).unwrap();
        assert_matches!(
            published(&content),
            Err(Failure::Io(error)) if error.kind() == io::ErrorKind::NotFound
        );
    }
}
