//! What is wrong in a file, all of it at once.

use std::error::Error;
use std::fmt;

/// What is wrong at one place of a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong, on one line.
    pub text: String,
}

/// Every problem of a file, one or more, in the order of their lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problems(Vec<Problem>);

impl Problems {
    /// The problems, in the order of their lines.
    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.0.iter()
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.line, self.text)
    }
}

impl fmt::Display for Problems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, problem) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }

            write!(f, "{problem}")?;
        }

        Ok(())
    }
}

impl Error for Problems {}

/// Takes the problems of a file while it is read.
pub(crate) struct Finder<'a> {
    text: &'a str,
    found: Vec<Problem>,
}

impl<'a> Finder<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let found = Vec::new();

        Self { text, found }
    }

    /// Adds a problem at the byte `at` of the file.
    pub(crate) fn add(&mut self, at: usize, problem: impl Into<String>) {
        let before = &self.text.as_bytes()[..at.min(self.text.len())];
        let line = 1 + before.iter().filter(|&&byte| byte == b'\n').count();
        let text = problem.into();

        self.found.push(Problem { line, text });
    }

    /// The only problem of a file, at its byte `at`: what keeps the rest from being read.
    pub(crate) fn only(mut self, at: usize, problem: &str) -> Problems {
        self.add(at, problem.replace('\n', " "));

        Problems(self.found)
    }

    /// `read`, what the file holds, or the problems when there is one.
    pub(crate) fn finish<T>(mut self, read: T) -> Result<T, Problems> {
        if self.found.is_empty() {
            return Ok(read);
        }

        self.found.sort();
        self.found.dedup();

        Err(Problems(self.found))
    }
}
