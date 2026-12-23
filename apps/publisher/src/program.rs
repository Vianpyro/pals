//! An author's program, read from its pack's directory as a student's submission is (ADR-0048)

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use contracts::{File, FilePath, Files, Id, InvalidFiles, MAX_FILES, MAX_SOURCE};

use crate::{Failure, failure::all};

/// The directories in `dir`, each named by an identifier, and nothing else
pub(crate) fn directories(dir: &Path) -> Result<Vec<(Id, PathBuf)>, Failure> {
    all(sorted_entries(dir)?.iter().map(|entry| {
        let path = entry.path();
        let id = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok());
        match id {
            Some(id) if entry.file_type()?.is_dir() => Ok((id, path)),
            _ => Err(Failure::invalid(
                &path,
                "expected a directory named [a-z0-9-]+",
            )),
        }
    }))
}

/// `directories`, or none when `dir` does not exist
pub(crate) fn optional_directories(dir: &Path) -> Result<Vec<(Id, PathBuf)>, Failure> {
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() => directories(dir),
        Ok(_) => Err(Failure::invalid(dir, "expected a directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn program(pack: &Path) -> Result<Files, Failure> {
    let paths = walk(pack)?;
    // Checked before reading, so a huge tree is never loaded
    if paths.len() > MAX_FILES {
        return Err(Failure::invalid(pack, InvalidFiles::TooMany));
    }
    let files = all(paths.iter().map(|path| file(pack, path)))?;
    let files = Files::try_from(files).map_err(|error| Failure::invalid(pack, error))?;
    if files.is_blank() {
        return Err(Failure::invalid(pack, "holds no code"));
    }
    Ok(files)
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, Failure> {
    let found = all(sorted_entries(dir)?.iter().map(|entry| {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&path)
        } else if kind.is_file() {
            Ok(vec![path])
        } else {
            Err(Failure::invalid(&path, "expected a regular file"))
        }
    }))?;
    Ok(found.into_iter().flatten().collect())
}

fn file(pack: &Path, path: &Path) -> Result<File, Failure> {
    let relative = path.strip_prefix(pack).map_err(io::Error::other)?;
    let path_in_pack = relative
        .to_str()
        .ok_or_else(|| Failure::invalid(path, "not UTF-8"))?
        .parse::<FilePath>()
        .map_err(|error| Failure::invalid(path, error))?;
    if fs::symlink_metadata(path)?.len() > MAX_SOURCE as u64 {
        return Err(Failure::invalid(path, InvalidFiles::TooLarge));
    }
    let source = fs::read_to_string(path).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => Failure::invalid(path, "not UTF-8"),
        _ => error.into(),
    })?;
    Ok(File {
        path: path_in_pack,
        source,
    })
}

fn sorted_entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}
