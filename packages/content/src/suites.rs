//! The unit tests of a pack: one suite per test file, each test named (ADR-0045)

use std::{error::Error, fmt, str::FromStr};

use contracts::FilePath;

use crate::Visibility;

/// A C identifier, so that the judge can write it into a test file's program
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestName(String);

impl TestName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TestName {
    type Error = InvalidTestName;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_identifier(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidTestName(value))
        }
    }
}

impl FromStr for TestName {
    type Err = InvalidTestName;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

fn is_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidTestName(String);

impl fmt::Display for InvalidTestName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid test name {:?}: expected [A-Za-z_][A-Za-z0-9_]*",
            self.0
        )
    }
}

impl Error for InvalidTestName {}

/// One test file of `visible/` or `hidden/`, with its tests in declaration order
#[derive(Debug, PartialEq, Eq)]
pub struct Suite {
    visibility: Visibility,
    file: FilePath,
    tests: Vec<TestName>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidSuite {
    NoTest,
    Nested,
}

impl fmt::Display for InvalidSuite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoTest => "a test file without a test",
            Self::Nested => "a test file in a subdirectory of `visible/` or `hidden/`",
        })
    }
}

impl Error for InvalidSuite {}

impl Suite {
    pub fn new(
        visibility: Visibility,
        file: FilePath,
        tests: Vec<TestName>,
    ) -> Result<Self, InvalidSuite> {
        (!tests.is_empty()).ok_or(InvalidSuite::NoTest)?;
        (!file.as_str().contains('/')).ok_or(InvalidSuite::Nested)?;
        Ok(Self {
            visibility,
            file,
            tests,
        })
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// Relative to the pack's directory in `assessment/`
    pub fn path(&self) -> String {
        format!("{}/{}", self.visibility.dir(), self.file.as_str())
    }

    pub fn tests(&self) -> &[TestName] {
        &self.tests
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Visibility::{Hidden, Visible};
    use std::assert_matches;

    fn names(names: &[&str]) -> Vec<TestName> {
        names.iter().map(|name| name.parse().unwrap()).collect()
    }

    #[test]
    fn name_is_an_identifier() {
        for name in ["test_a", "_x", "Test_2", "a1"] {
            assert_eq!(name.parse::<TestName>().unwrap().as_str(), name);
        }
    }

    #[test]
    fn name_refuses_non_identifiers() {
        for name in [
            "",
            "2nd",
            "a b",
            "a-b",
            "a\n",
            "t\u{e9}st",
            "x\", 0}; int main(void) {",
        ] {
            assert!(name.parse::<TestName>().is_err(), "{name:?}");
        }
    }

    #[test]
    fn name_error_quotes_value() {
        let error = "a b".parse::<TestName>().unwrap_err();
        assert!(error.to_string().contains("\"a b\""), "{error}");
    }

    #[test]
    fn suite_path_follows_visibility() {
        let file = "test_strutils.c".parse().unwrap();
        let suite = Suite::new(Hidden, file, names(&["test_a", "test_b"])).unwrap();
        assert_eq!(suite.visibility(), Hidden);
        assert_eq!(suite.path(), "hidden/test_strutils.c");
        assert_eq!(suite.tests(), names(&["test_a", "test_b"]));
    }

    #[test]
    fn suite_needs_a_test() {
        let file = "test_x.c".parse().unwrap();
        assert_matches!(
            Suite::new(Visible, file, Vec::new()),
            Err(InvalidSuite::NoTest)
        );
    }

    #[test]
    fn suite_file_is_plain_name() {
        let file = "visible/test_x.c".parse().unwrap();
        assert_matches!(
            Suite::new(Visible, file, names(&["test_a"])),
            Err(InvalidSuite::Nested)
        );
    }
}
