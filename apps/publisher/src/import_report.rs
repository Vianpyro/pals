//! The report a lossy import leaves beside a statement (ADR-0029)

use std::{fs, io, path::Path};

use crate::Failure;

const REPORT: &str = "import-report.md";

pub fn no_import_report(exercise: &Path) -> Result<(), Failure> {
    let report = exercise.join(REPORT);
    match fs::symlink_metadata(&report) {
        Ok(_) => Err(Failure::invalid(
            &report,
            "resolve the import losses, then delete this report",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{assert_invalid, temp_dir};

    #[test]
    fn exercise_without_report_is_accepted() {
        no_import_report(&temp_dir("import-none")).unwrap();
    }

    #[test]
    fn exercise_with_report_is_refused() {
        let exercise = temp_dir("import-report");
        fs::write(exercise.join(REPORT), "").unwrap();
        assert_invalid(no_import_report(&exercise));
    }

    #[test]
    fn unreadable_exercise_is_io() {
        let file = temp_dir("import-report-unreadable").join("exercise");
        fs::write(&file, "").unwrap();
        std::assert_matches!(no_import_report(&file), Err(Failure::Io(_)));
    }
}
