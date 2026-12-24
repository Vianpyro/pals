//! A course's settings, `course.toml` at the root of its content (ADR-0048)

use std::{collections::BTreeMap, fs, path::Path};

use contracts::Id;
use serde::Deserialize;

use crate::{Diagnostic, Diagnostics, Title, reserved::Unsupported};

pub const COURSE: &str = "course.toml";

#[derive(Debug, PartialEq, Deserialize)]
#[serde(from = "RawCourse")]
pub struct Course {
    pub locale: Locale,
    /// Every tag an exercise may name, with the title shown for it
    pub tags: BTreeMap<Id, Title>,
}

/// The language a text is written in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    En,
    Fr,
}

#[derive(Deserialize)]
#[expect(dead_code, reason = "its reserved names are only ever refused")]
#[serde(deny_unknown_fields)]
struct RawCourse {
    locale: Locale,
    #[serde(default)]
    tags: BTreeMap<Id, Title>,
    languages: Option<Unsupported>,
    libraries: Option<Unsupported>,
}

impl From<RawCourse> for Course {
    fn from(raw: RawCourse) -> Self {
        Self {
            locale: raw.locale,
            tags: raw.tags,
        }
    }
}

pub fn read_course(content: &Path) -> Result<Course, Diagnostics> {
    let file = content.join(COURSE);
    let text =
        fs::read_to_string(&file).map_err(|error| Diagnostic::file(&file, error.to_string()))?;
    toml::from_str(&text).map_err(|error| Diagnostic::toml(&file, &text, &error).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::temp_dir;

    fn course(name: &str, text: &str) -> Result<Course, Diagnostics> {
        let content = temp_dir(name);
        fs::write(content.join(COURSE), text).unwrap();
        read_course(&content)
    }

    #[track_caller]
    fn refusal(name: &str, text: &str) -> (Option<usize>, String) {
        let diagnostics = course(name, text).unwrap_err();
        let [found] = diagnostics.as_slice() else {
            panic!("expected one refusal: {diagnostics:?}");
        };
        assert!(found.file.ends_with(COURSE));
        (found.at.map(|at| at.line.get()), found.message.clone())
    }

    #[test]
    fn tags_are_read_with_titles() {
        let text = "locale = \"fr\"\n[tags]\ngreedy = \"Algorithmes gloutons\"\n";
        let title = Title::try_from("Algorithmes gloutons".to_owned()).unwrap();
        assert_eq!(
            course("course-tags", text).unwrap(),
            Course {
                locale: Locale::Fr,
                tags: BTreeMap::from([("greedy".parse().unwrap(), title)]),
            }
        );
    }

    #[test]
    fn tags_are_optional() {
        let course = course("course-no-tags", "locale = \"en\"\n").unwrap();
        assert_eq!(course.locale, Locale::En);
        assert!(course.tags.is_empty());
    }

    #[test]
    fn missing_file_is_named() {
        let content = temp_dir("course-missing");
        let found = read_course(&content).unwrap_err();
        assert_eq!(found.as_slice()[0].file, content.join(COURSE));
    }

    #[test]
    fn locale_is_required() {
        let (_, message) = refusal("course-no-locale", "[tags]\n");
        assert!(message.contains("missing field `locale`"), "{message}");
    }

    #[test]
    fn unknown_locale_is_refused() {
        let (line, message) = refusal("course-locale", "locale = \"fr-CA\"\n");
        assert_eq!(line, Some(1));
        assert!(message.contains("unknown variant `fr-CA`"), "{message}");
    }

    #[test]
    fn invalid_tags_are_refused() {
        for tag in ["Greedy = \"Gloutons\"", "greedy = \" \"", "greedy = 1"] {
            let text = format!("locale = \"fr\"\n[tags]\n{tag}\n");
            assert_eq!(refusal("course-tag", &text).0, Some(3), "{tag}");
        }
    }

    #[test]
    fn reserved_fields_are_refused() {
        for field in ["languages = \"all\"", "libraries = \"std\""] {
            let text = format!("locale = \"fr\"\n{field}\n");
            let expected = (Some(2), "not yet supported".to_owned());
            assert_eq!(refusal("course-reserved", &text), expected, "{field}");
        }
    }

    #[test]
    fn unknown_field_is_refused() {
        let (line, message) = refusal("course-unknown", "locale = \"fr\"\nlang = \"fr\"\n");
        assert_eq!(line, Some(2));
        assert!(message.contains("unknown field `lang`"), "{message}");
    }
}
