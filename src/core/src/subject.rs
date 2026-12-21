//! What a run works on: its subject, a short name, and its brief, what the maintainer asks.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The short name of what a run works on, such as `#12`, `api#12` or `fix-login`: the name of the run and of its branch
/// come from it, and the maintainer reads it in each news. One line, trimmed, of [`Subject::MAX`] characters at most.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Subject(String);

impl Subject {
    /// The most characters of a subject: a name, not the brief.
    pub const MAX: usize = 40;

    /// The subject, as a text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The subject of a run, as flow wrote it in its file: checked as it entered, or written before subjects were
    /// checked. Its name is made already, and it is only shown.
    pub(crate) fn unchecked(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl TryFrom<String> for Subject {
    type Error = OpeningError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let text = text.trim();
        let chars = text.chars().count();

        if text.is_empty() {
            return Err(OpeningError::EmptySubject);
        }

        if text.chars().any(char::is_control) {
            return Err(OpeningError::SubjectLines);
        }

        if chars > Self::MAX {
            return Err(OpeningError::LongSubject(chars));
        }

        Ok(Self(text.to_owned()))
    }
}

impl FromStr for Subject {
    type Err = OpeningError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.to_owned().try_into()
    }
}

impl From<Subject> for String {
    fn from(subject: Subject) -> Self {
        subject.0
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the maintainer asks of a run, as long as they want: an issue to read, such as `#12`, words of their own, or both.
/// Never empty.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Brief(String);

impl Brief {
    /// The brief, as a text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Brief {
    type Error = OpeningError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let text = text.trim();

        if text.is_empty() {
            return Err(OpeningError::EmptyBrief);
        }

        Ok(Self(text.to_owned()))
    }
}

impl FromStr for Brief {
    type Err = OpeningError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.to_owned().try_into()
    }
}

impl From<Brief> for String {
    fn from(brief: Brief) -> Self {
        brief.0
    }
}

impl fmt::Display for Brief {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a subject or a brief is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpeningError {
    /// The subject has nothing but blanks.
    EmptySubject,
    /// The subject has a line break, or another control character.
    SubjectLines,
    /// The subject has this many characters, more than [`Subject::MAX`].
    LongSubject(usize),
    /// The brief has nothing but blanks.
    EmptyBrief,
}

impl fmt::Display for OpeningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySubject => f.write_str("the subject is empty"),
            Self::SubjectLines => f.write_str(
                "the subject is one line, with no control character: the brief takes the rest",
            ),
            Self::LongSubject(chars) => write!(
                f,
                "the subject has {chars} characters, and {} at most: the brief takes the rest",
                Subject::MAX
            ),
            Self::EmptyBrief => f.write_str("the brief is empty"),
        }
    }
}

impl std::error::Error for OpeningError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_is_a_short_line() {
        assert_eq!(
            " #12 ".parse::<Subject>().map(String::from),
            Ok("#12".to_owned())
        );
        assert_eq!(
            "api#12".parse::<Subject>().map(String::from),
            Ok("api#12".to_owned())
        );
        assert_eq!(" ".parse::<Subject>(), Err(OpeningError::EmptySubject));
        assert_eq!(
            "fix\nlogin".parse::<Subject>(),
            Err(OpeningError::SubjectLines)
        );
        assert_eq!(
            "é".repeat(40)
                .parse::<Subject>()
                .map(|s| s.as_str().chars().count()),
            Ok(40)
        );
        assert_eq!(
            "a".repeat(41).parse::<Subject>(),
            Err(OpeningError::LongSubject(41))
        );
    }

    #[test]
    fn a_brief_is_any_text_but_an_empty_one() {
        let brief = "Fix the login.\n\nOnly the client part of api#12.\n";

        assert_eq!(
            brief.parse::<Brief>().map(String::from),
            Ok("Fix the login.\n\nOnly the client part of api#12.".to_owned())
        );
        assert_eq!("\n \n".parse::<Brief>(), Err(OpeningError::EmptyBrief));
    }

    #[test]
    fn a_file_with_a_wrong_one_is_refused() {
        let read = serde_json::from_str::<Subject>("\"\"").expect_err("empty");

        assert!(read.to_string().contains("the subject is empty"), "{read}");
    }
}
