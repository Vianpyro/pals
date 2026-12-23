//! Why content cannot be published: the author's mistakes, or the machine's (ADR-0048)

use std::{error::Error, fmt, io, path::Path};

use content::{Diagnostic, Diagnostics};

#[derive(Debug)]
pub enum Failure {
    Invalid(Diagnostics),
    Io(io::Error),
}

impl Failure {
    pub(crate) fn invalid(file: &Path, message: impl fmt::Display) -> Self {
        Self::Invalid(Diagnostic::file(file, message.to_string()).into())
    }
}

impl Failure {
    // An I/O failure stops the run, since what it hides cannot be checked
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Invalid(mut found), Self::Invalid(more)) => {
                found.extend(more);
                Self::Invalid(found)
            }
            (Self::Io(error), _) | (_, Self::Io(error)) => Self::Io(error),
        }
    }
}

/// Every value, or the findings of every result
pub(crate) fn all<T>(
    results: impl IntoIterator<Item = Result<T, Failure>>,
) -> Result<Vec<T>, Failure> {
    let mut values = Vec::new();
    let mut failure = None;
    for result in results {
        match result {
            Ok(value) => values.push(value),
            Err(Failure::Io(error)) => return Err(Failure::Io(error)),
            Err(found) => {
                failure = Some(match failure {
                    Some(earlier) => Failure::and(earlier, found),
                    None => found,
                });
            }
        }
    }
    failure.map_or(Ok(values), Err)
}

pub(crate) fn both<A, B>(a: Result<A, Failure>, b: Result<B, Failure>) -> Result<(A, B), Failure> {
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        (Err(a), Err(b)) => Err(a.and(b)),
        (Err(failure), Ok(_)) | (Ok(_), Err(failure)) => Err(failure),
    }
}

impl From<Diagnostics> for Failure {
    fn from(found: Diagnostics) -> Self {
        Self::Invalid(found)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(found) => found.fmt(f),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl Error for Failure {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::assert_invalid;
    use std::assert_matches;

    fn invalid(file: &str) -> Result<(), Failure> {
        Err(Failure::invalid(Path::new(file), "bad"))
    }

    fn disk() -> Result<(), Failure> {
        Err(io::Error::other("disk").into())
    }

    fn files(found: &Diagnostics) -> Vec<&Path> {
        found
            .as_slice()
            .iter()
            .map(|at| at.file.as_path())
            .collect()
    }

    #[test]
    fn all_keeps_every_finding() {
        let found = assert_invalid(all([invalid("a"), Ok(()), invalid("b")]));
        assert_eq!(files(&found), [Path::new("a"), Path::new("b")]);
    }

    #[test]
    fn all_keeps_values_in_order() {
        assert_eq!(all([Ok(2), Ok(1)]).unwrap(), [2, 1]);
    }

    #[test]
    fn both_keeps_each_finding() {
        let found = assert_invalid(both(invalid("a"), invalid("b")));
        assert_eq!(files(&found), [Path::new("a"), Path::new("b")]);
    }

    #[test]
    fn io_failure_wins() {
        assert_matches!(
            all([invalid("a"), disk(), invalid("b")]),
            Err(Failure::Io(_))
        );
        assert_matches!(both(invalid("a"), disk()), Err(Failure::Io(_)));
        assert_matches!(both(disk(), invalid("b")), Err(Failure::Io(_)));
    }

    #[test]
    fn failure_shows_its_cause() {
        assert_eq!(disk().unwrap_err().to_string(), "disk");
        let shown = invalid("a").unwrap_err().to_string();
        assert!(shown.contains("a: bad"), "{shown}");
    }
}
