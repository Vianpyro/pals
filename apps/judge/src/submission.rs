//! A submission's code, in the directory its sandboxes mount read-only (ADR-0002, ADR-0013)

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use contracts::{File, Files};

#[derive(Debug)]
pub struct Submission {
    dir: PathBuf,
}

impl Submission {
    /// Saved under `name`, replacing what a crash may have left there
    pub fn write(name: &str, files: &Files) -> io::Result<Self> {
        let dir = env::temp_dir().join(name);
        match fs::remove_dir_all(&dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            result => result?,
        }
        fs::create_dir(&dir)?;

        let submission = Self { dir };
        open_to_sandbox(&submission.dir)?;
        for file in files.iter() {
            submission.write_file(file)?;
        }

        Ok(submission)
    }

    fn write_file(&self, file: &File) -> io::Result<()> {
        let path = file.path.as_str();
        for (slash, _) in path.match_indices('/') {
            let parent = self.dir.join(&path[..slash]);
            match fs::create_dir(&parent) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                result => result?,
            }
            open_to_sandbox(&parent)?;
        }
        let path = self.dir.join(path);
        fs::write(&path, &file.source)?;
        open_to_sandbox(&path)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Submission {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.dir) {
            eprintln!("judge: {}: {error}", self.dir.display());
        }
    }
}

// The sandbox's user is neither the owner nor in the group; set here rather than left to the umask
fn open_to_sandbox(path: &Path) -> io::Result<()> {
    cfg_select! {
        unix => {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        }
        windows => {
            let _ = path;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::File;

    fn write_all(name: &str, set: &[(&str, &str)]) -> Submission {
        let files: Vec<File> = set
            .iter()
            .map(|(path, source)| File {
                path: path.parse().unwrap(),
                source: source.to_string(),
            })
            .collect();
        let name = format!("judge-test-submission-{name}");
        Submission::write(&name, &files.try_into().unwrap()).unwrap()
    }

    fn write(name: &str, source: &str) -> Submission {
        write_all(name, &[("main.py", source)])
    }

    #[test]
    fn code_uses_the_packs_file_name() {
        let submission = write("saved", "print(1)");
        assert_eq!(
            fs::read_to_string(submission.dir().join("main.py")).unwrap(),
            "print(1)"
        );
    }

    #[test]
    fn nested_files_are_written() {
        let submission = write_all(
            "nested",
            &[("main.py", "import lib.x"), ("lib/x.py", "x = 1")],
        );
        assert_eq!(
            fs::read_to_string(submission.dir().join("lib/x.py")).unwrap(),
            "x = 1"
        );
        assert_eq!(
            fs::read_to_string(submission.dir().join("main.py")).unwrap(),
            "import lib.x"
        );
    }

    #[test]
    fn what_a_crash_left_is_replaced() {
        let left = write("crash", "old");
        fs::write(left.dir().join("stale"), "").unwrap();
        let dir = left.dir().to_path_buf();
        std::mem::forget(left); // As a crash would

        let submission = write("crash", "new");
        assert_eq!(submission.dir(), dir);
        assert!(!dir.join("stale").exists());
        assert_eq!(fs::read_to_string(dir.join("main.py")).unwrap(), "new");
    }

    #[test]
    fn dropping_it_removes_the_directory() {
        let submission = write("dropped", "");
        let dir = submission.dir().to_path_buf();
        drop(submission);
        assert!(!dir.exists());
    }

    #[test]
    fn a_failed_write_leaves_nothing() {
        let name = "judge-test-submission-failed";
        let files = vec![File {
            path: "main.py".parse().unwrap(),
            source: String::new(),
        }];
        let result = Submission::write(&format!("{name}/no/such"), &files.try_into().unwrap());
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert!(!env::temp_dir().join(name).exists());
    }

    #[cfg(unix)]
    #[test]
    fn sandbox_can_read_any_umask() {
        use std::os::unix::fs::PermissionsExt;
        let submission = write_all("mode", &[("main.py", ""), ("lib/x.py", "")]);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        for path in ["", "main.py", "lib", "lib/x.py"] {
            assert_eq!(mode(&submission.dir().join(path)), 0o755, "{path:?}");
        }
    }
}
