//! What a run works on: its subject, a short name, its title, if it has one, and its brief, what the maintainer asks.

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
        match line(&text, Self::MAX) {
            Ok(line) => Ok(Self(line.to_owned())),
            Err(Line::Empty) => Err(OpeningError::EmptySubject),
            Err(Line::Control) => Err(OpeningError::SubjectLines),
            Err(Line::Long(chars)) => Err(OpeningError::LongSubject(chars)),
        }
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

/// What a run is called in the lists, such as the title of its issue, which who starts the run gives: flow asks no forge
/// for it. One line, trimmed, of [`Title::MAX`] characters at most.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Title(String);

impl Title {
    /// The most characters of a title: a line of a list.
    pub const MAX: usize = 100;

    /// The title, as a text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The title of a run, as flow wrote it in its file, checked as it entered: a run opens as it was, whatever the
    /// check says now.
    pub(crate) fn unchecked(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl TryFrom<String> for Title {
    type Error = OpeningError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        match line(&text, Self::MAX) {
            Ok(line) => Ok(Self(line.to_owned())),
            Err(Line::Empty) => Err(OpeningError::EmptyTitle),
            Err(Line::Control) => Err(OpeningError::TitleLines),
            Err(Line::Long(chars)) => Err(OpeningError::LongTitle(chars)),
        }
    }
}

impl FromStr for Title {
    type Err = OpeningError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.to_owned().try_into()
    }
}

impl From<Title> for String {
    fn from(title: Title) -> Self {
        title.0
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Which check of a line failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    /// It has nothing but blanks.
    Empty,
    /// It has a line break, or another control character.
    Control,
    /// It has this many characters, more than allowed.
    Long(usize),
}

/// `text`, trimmed, when it is one line of `max` characters at most, not blank: the rule of a subject and of a title,
/// which each says in its own error.
fn line(text: &str, max: usize) -> Result<&str, Line> {
    let text = text.trim();
    let chars = text.chars().count();

    if text.is_empty() {
        return Err(Line::Empty);
    }

    if text.chars().any(char::is_control) {
        return Err(Line::Control);
    }

    if chars > max {
        return Err(Line::Long(chars));
    }

    Ok(text)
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

/// Why a subject, a title or a brief is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpeningError {
    /// The subject has nothing but blanks.
    EmptySubject,
    /// The subject has a line break, or another control character.
    SubjectLines,
    /// The subject has this many characters, more than [`Subject::MAX`].
    LongSubject(usize),
    /// The title has nothing but blanks.
    EmptyTitle,
    /// The title has a line break, or another control character.
    TitleLines,
    /// The title has this many characters, more than [`Title::MAX`].
    LongTitle(usize),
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
            Self::EmptyTitle => {
                f.write_str("the title is empty: leave it out when the run has none")
            }
            Self::TitleLines => f.write_str("the title is one line, with no control character"),
            Self::LongTitle(chars) => write!(
                f,
                "the title has {chars} characters, and {} at most",
                Title::MAX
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
    fn a_title_is_a_line_of_a_list() {
        assert_eq!(
            " The workflow as a metro map "
                .parse::<Title>()
                .map(String::from),
            Ok("The workflow as a metro map".to_owned())
        );
        assert_eq!(" ".parse::<Title>(), Err(OpeningError::EmptyTitle));
        assert_eq!("a\tb".parse::<Title>(), Err(OpeningError::TitleLines));
        assert_eq!(
            "é".repeat(100)
                .parse::<Title>()
                .map(|title| title.as_str().chars().count()),
            Ok(100)
        );
        assert_eq!(
            "a".repeat(101).parse::<Title>(),
            Err(OpeningError::LongTitle(101))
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
