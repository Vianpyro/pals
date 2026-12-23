//! The activities of a release, open or not (ADR-0020, ADR-0044)

use std::{fs, io};

use contracts::Id;

use crate::Release;

// Lists what the gate could resolve; whether each one is open is the schedule's call
pub fn activities(release: &Release) -> io::Result<Vec<Id>> {
    let entries = match fs::read_dir(release.dir().join("activities")) {
        Ok(entries) => entries,
        // A release published from content without exercises has no `activities/`
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };

    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry?;

        if !entry.file_type()?.is_file() {
            continue;
        }

        let Some(id) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(".toml"))
            .and_then(|stem| stem.parse().ok())
        else {
            continue;
        };

        ids.push(id);
    }
    ids.sort();

    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::temp_dir;
    use std::path::{Path, PathBuf};

    fn course_with_release(name: &str) -> PathBuf {
        let course = temp_dir(name);
        fs::write(course.join("current"), "abc123").unwrap();
        fs::create_dir_all(course.join("releases/abc123/activities")).unwrap();
        course
    }

    fn add_activity(course: &Path, file: &str) {
        fs::write(course.join("releases/abc123/activities").join(file), "").unwrap();
    }

    fn listed(course: &Path) -> io::Result<Vec<Id>> {
        activities(&Release::active(course)?)
    }

    fn names(ids: &[Id]) -> Vec<&str> {
        ids.iter().map(Id::as_str).collect()
    }

    #[test]
    fn activities_are_listed_in_order() {
        let course = course_with_release("catalog-order");
        for file in ["sum.toml", "product.toml", "average.toml"] {
            add_activity(&course, file);
        }
        assert_eq!(
            names(&listed(&course).unwrap()),
            ["average", "product", "sum"]
        );
    }

    #[test]
    fn gate_refusals_are_not_listed() {
        let course = course_with_release("catalog-refused");
        for file in ["sum.toml", "Not_An_Id.toml", "notes", "notes.md"] {
            add_activity(&course, file);
        }
        fs::create_dir(course.join("releases/abc123/activities/weekly.toml")).unwrap();
        assert_eq!(names(&listed(&course).unwrap()), ["sum"]);
    }

    #[test]
    fn release_without_activities_list_none() {
        let course = temp_dir("catalog-empty");
        fs::write(course.join("current"), "abc123").unwrap();
        fs::create_dir_all(course.join("releases/abc123")).unwrap();
        assert_eq!(listed(&course).unwrap(), []);
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_link_is_not_listed() {
        let course = course_with_release("catalog-link");
        add_activity(&course, "sum.toml");
        let link = course.join("releases/abc123/activities/link.toml");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(course.join("current"), &link).unwrap();
        assert_eq!(names(&listed(&course).unwrap()), ["sum"]);
    }

    #[test]
    fn unreadable_release_is_an_error() {
        let course = temp_dir("catalog-unreadable");
        fs::write(course.join("current"), "abc123").unwrap();
        fs::create_dir(course.join("releases")).unwrap();
        fs::write(course.join("releases/abc123"), "").unwrap();
        let error = listed(&course).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotADirectory);
    }
}
