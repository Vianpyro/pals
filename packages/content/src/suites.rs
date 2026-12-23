//! The unit tests of a pack, one suite per test file, each test named (ADR-0045)

use std::{collections::BTreeSet, error::Error, fmt, str::FromStr};

use contracts::FilePath;
use serde::{Deserialize, Serialize};

use crate::Visibility;

/// A C identifier, so that the judge can write it into a test file's program
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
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
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Published")]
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

#[derive(Deserialize)]
struct Published {
    visibility: Visibility,
    file: FilePath,
    tests: Vec<TestName>,
}

impl TryFrom<Published> for Suite {
    type Error = InvalidSuite;

    fn try_from(published: Published) -> Result<Self, Self::Error> {
        Self::new(published.visibility, published.file, published.tests)
    }
}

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

/// A pack's suites in judging order. Each test name is unique across them because the judge reports by name
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Suite>")]
pub struct Suites(Vec<Suite>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidSuites {
    NoSuite,
    Twice { file: String, test: TestName },
}

impl fmt::Display for InvalidSuites {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuite => f.write_str("no test file"),
            Self::Twice { file, test } => {
                write!(f, "{file}: {} is declared twice", test.as_str())
            }
        }
    }
}

impl Error for InvalidSuites {}

impl TryFrom<Vec<Suite>> for Suites {
    type Error = InvalidSuites;

    fn try_from(suites: Vec<Suite>) -> Result<Self, Self::Error> {
        Self::new(suites)
    }
}

impl Suites {
    pub fn new(suites: Vec<Suite>) -> Result<Self, InvalidSuites> {
        (!suites.is_empty()).ok_or(InvalidSuites::NoSuite)?;
        let mut declared = BTreeSet::new();
        for suite in &suites {
            for test in suite.tests() {
                declared
                    .insert(test.as_str())
                    .ok_or_else(|| InvalidSuites::Twice {
                        file: suite.path(),
                        test: test.clone(),
                    })?;
            }
        }
        Ok(Self(suites))
    }

    /// Keeping no suite is an error, as `new` refuses an empty pack
    pub fn retain(mut self, keep: impl FnMut(&Suite) -> bool) -> Result<Self, InvalidSuites> {
        self.0.retain(keep);
        (!self.0.is_empty()).ok_or(InvalidSuites::NoSuite)?;
        Ok(self)
    }

    pub fn as_slice(&self) -> &[Suite] {
        &self.0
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

    fn suite(visibility: Visibility, file: &str, tests: &[&str]) -> Suite {
        Suite::new(visibility, file.parse().unwrap(), names(tests)).unwrap()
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

    #[test]
    fn suite_json_is_checked() {
        let json = r#"{"visibility":"hidden","file":"test_x.c","tests":["test_a"]}"#;
        let suite: Suite = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&suite).unwrap(), json);
        for refused in [
            r#"{"visibility":"hidden","file":"test_x.c","tests":[]}"#,
            r#"{"visibility":"hidden","file":"a/test_x.c","tests":["test_a"]}"#,
            r#"{"visibility":"hidden","file":"test_x.c","tests":["a\"b"]}"#,
            r#"{"visibility":"secret","file":"test_x.c","tests":["test_a"]}"#,
        ] {
            assert!(serde_json::from_str::<Suite>(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn pack_needs_a_suite() {
        assert_matches!(Suites::new(Vec::new()), Err(InvalidSuites::NoSuite));
    }

    #[test]
    fn name_once_per_pack() {
        for (suites, twice) in [
            (
                vec![suite(Visible, "test_a.c", &["test_a", "test_a"])],
                "visible/test_a.c",
            ),
            (
                vec![
                    suite(Visible, "test_a.c", &["test_a"]),
                    suite(Hidden, "test_b.c", &["test_b", "test_a"]),
                ],
                "hidden/test_b.c",
            ),
        ] {
            assert_matches!(
                Suites::new(suites),
                Err(InvalidSuites::Twice { file, test })
                    if file == twice && test.as_str() == "test_a"
            );
        }
    }

    #[test]
    fn pack_json_is_checked() {
        let json = r#"[{"visibility":"visible","file":"test_a.c","tests":["test_a"]}]"#;
        let suites: Suites = serde_json::from_str(json).unwrap();
        assert_eq!(suites.as_slice(), [suite(Visible, "test_a.c", &["test_a"])]);
        assert_eq!(serde_json::to_string(&suites).unwrap(), json);
        for refused in [
            "[]",
            r#"[{"visibility":"visible","file":"test_a.c","tests":["test_a","test_a"]}]"#,
        ] {
            assert!(
                serde_json::from_str::<Suites>(refused).is_err(),
                "{refused}"
            );
        }
    }

    #[test]
    fn retained_pack_keeps_a_suite() {
        let pack = || {
            let visible = suite(Visible, "test_a.c", &["test_a"]);
            Suites::new(vec![visible, suite(Hidden, "test_b.c", &["test_b"])]).unwrap()
        };
        let visible = pack().retain(|suite| suite.visibility() == Visible);
        assert_eq!(
            visible.unwrap().as_slice(),
            [suite(Visible, "test_a.c", &["test_a"])]
        );
        assert_matches!(pack().retain(|_| false), Err(InvalidSuites::NoSuite));
    }

    #[test]
    fn refusals_say_what_is_wrong() {
        let nested = InvalidSuite::Nested.to_string();
        assert!(nested.contains("subdirectory"), "{nested}");
        let twice = InvalidSuites::Twice {
            file: "visible/test_a.c".to_owned(),
            test: "test_a".parse().unwrap(),
        };
        assert_eq!(
            twice.to_string(),
            "visible/test_a.c: test_a is declared twice"
        );
    }
}
