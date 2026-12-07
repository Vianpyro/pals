//! A submission's code, in the directory its sandboxes mount read-only (ADR-0002, ADR-0013)
//! Beside the build its compilation writes (ADR-0033)

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use contracts::{File, Files};

// The sandbox's user is neither the owner nor in the group; set here rather than left to the umask
const PRIVATE: u32 = 0o700;
const READABLE: u32 = 0o755;
const WRITABLE: u32 = 0o777;
const GATE: &str = include_str!("gate.sh");

#[derive(Debug)]
pub struct Submission {
    root: PathBuf,
    dir: PathBuf,
    build: PathBuf,
    gate: PathBuf,
}

impl Submission {
    /// Saved under `name`, replacing what a crash may have left there
    pub fn write(name: &str, files: &Files) -> io::Result<Self> {
        let root = env::temp_dir().join(name);
        match fs::remove_dir_all(&root) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            result => result?,
        }
        fs::create_dir(&root)?;

        let submission = Self {
            dir: root.join("src"),
            build: root.join("build"),
            gate: root.join("gate"),
            root,
        };

        // Only the judge reaches the build that every sandbox user may write
        set_mode(&submission.root, PRIVATE)?;
        fs::create_dir(&submission.dir)?;
        set_mode(&submission.dir, READABLE)?;
        fs::create_dir(&submission.build)?;
        set_mode(&submission.build, WRITABLE)?;
        fs::write(&submission.gate, GATE)?;
        set_mode(&submission.gate, READABLE)?;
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
            set_mode(&parent, READABLE)?;
        }
        let path = self.dir.join(path);
        fs::write(&path, &file.source)?;
        set_mode(&path, READABLE)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn build(&self) -> &Path {
        &self.build
    }

    /// The script that starts each of its sandboxes
    pub(crate) fn gate(&self) -> &Path {
        &self.gate
    }
}

impl Drop for Submission {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.root) {
            eprintln!("judge: {}: {error}", self.root.display());
        }
    }
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    cfg_select! {
        unix => {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(mode))
        }
        windows => {
            let _ = (path, mode);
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

    #[cfg(unix)]
    #[test]
    fn sandbox_can_write_build() {
        use std::os::unix::fs::PermissionsExt;
        let submission = write("build", "");
        let build = submission.build().to_path_buf();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&build), 0o777);
        assert!(!build.starts_with(submission.dir()));
        assert!(fs::read_dir(&build).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn only_judge_reaches_build() {
        use std::os::unix::fs::PermissionsExt;
        let submission = write("private", "");
        let root = submission.build().parent().unwrap().to_path_buf();
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(submission.dir().parent(), Some(root.as_path()));
        drop(submission);
        assert!(!root.exists());
    }
}
