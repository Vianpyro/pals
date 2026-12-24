//! Everything an author must fix in a content file, each with its place, reported at once (ADR-0048)

use std::{
    error::Error,
    fmt, io,
    num::NonZeroUsize,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: NonZeroUsize,
    pub column: NonZeroUsize,
}

impl Position {
    pub(crate) fn of(text: &str, offset: usize) -> Self {
        let before = &text[..offset];
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        Self {
            line: NonZeroUsize::MIN.saturating_add(before.matches('\n').count()),
            column: NonZeroUsize::MIN.saturating_add(before[line_start..].chars().count()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub at: Option<Position>,
    pub message: String,
}

impl Diagnostic {
    pub fn file(file: &Path, message: impl Into<String>) -> Self {
        Self {
            file: file.to_path_buf(),
            at: None,
            message: message.into(),
        }
    }

    pub(crate) fn spanned(
        file: &Path,
        text: &str,
        span: Range<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            at: Some(Position::of(text, span.start)),
            ..Self::file(file, message)
        }
    }

    pub(crate) fn toml(file: &Path, text: &str, error: &toml::de::Error) -> Self {
        match error.span() {
            Some(span) => Self::spanned(file, text, span, error.message()),
            None => Self::file(file, error.message()),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.file.display())?;
        if let Some(at) = self.at {
            write!(f, ":{}:{}", at.line, at.column)?;
        }
        write!(f, ": {}", self.message)
    }
}

/// Never empty
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    pub fn as_slice(&self) -> &[Diagnostic] {
        &self.0
    }

    pub fn check(found: Vec<Diagnostic>) -> Result<(), Self> {
        if found.is_empty() {
            Ok(())
        } else {
            Err(Self(found))
        }
    }
}

impl IntoIterator for Diagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Extend<Diagnostic> for Diagnostics {
    fn extend<T: IntoIterator<Item = Diagnostic>>(&mut self, more: T) {
        self.0.extend(more);
    }
}

impl From<Diagnostic> for Diagnostics {
    fn from(diagnostic: Diagnostic) -> Self {
        Self(vec![diagnostic])
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{diagnostic}")?;
        }
        Ok(())
    }
}

impl Error for Diagnostics {}

impl From<Diagnostics> for io::Error {
    fn from(diagnostics: Diagnostics) -> Self {
        Self::new(io::ErrorKind::InvalidData, diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(at: Option<Position>) -> Diagnostic {
        Diagnostic {
            file: PathBuf::from("visible/cases.toml"),
            at,
            message: "not yet supported".to_owned(),
        }
    }

    fn position(line: usize, column: usize) -> Position {
        Position {
            line: NonZeroUsize::new(line).unwrap(),
            column: NonZeroUsize::new(column).unwrap(),
        }
    }

    #[test]
    fn position_counts_characters() {
        let text = "a = 1\ntitle = \"é\" x";
        assert_eq!(Position::of(text, 0), position(1, 1));
        assert_eq!(Position::of(text, text.find('x').unwrap()), position(2, 13));
    }

    #[test]
    fn display_names_file_and_place() {
        let at = diagnostic(Some(position(3, 8)));
        assert_eq!(at.to_string(), "visible/cases.toml:3:8: not yet supported");
        assert_eq!(
            diagnostic(None).to_string(),
            "visible/cases.toml: not yet supported"
        );
    }

    #[test]
    fn toml_error_keeps_position() {
        let text = "a = 1\nb = \n";
        let error = toml::from_str::<toml::Table>(text).unwrap_err();
        let found = Diagnostic::toml(Path::new("x.toml"), text, &error);
        assert_eq!(found.at.map(|at| at.line.get()), Some(2));
        assert_eq!(found.message, error.message());
    }

    #[test]
    fn check_fails_on_any_finding() {
        assert_eq!(Diagnostics::check(Vec::new()), Ok(()));
        let found = Diagnostics::check(vec![diagnostic(None)]).unwrap_err();
        assert_eq!(found.as_slice(), [diagnostic(None)]);
    }

    #[test]
    fn extend_appends_in_order() {
        let mut found = Diagnostics::from(diagnostic(None));
        found.extend(Diagnostics::from(diagnostic(Some(position(3, 8)))));
        assert_eq!(
            found.into_iter().map(|found| found.at).collect::<Vec<_>>(),
            [None, Some(position(3, 8))]
        );
    }

    #[test]
    fn io_error_keeps_every_finding() {
        let found = vec![diagnostic(Some(position(3, 8))), diagnostic(None)];
        let error = io::Error::from(Diagnostics::check(found).unwrap_err());
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            error.to_string(),
            "visible/cases.toml:3:8: not yet supported\nvisible/cases.toml: not yet supported"
        );
    }
}
