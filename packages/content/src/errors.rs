//! I/O errors that name the file they are about

use std::{io, path::Path};

pub(crate) fn invalid(path: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}", path.display()),
    )
}
