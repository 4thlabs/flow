//! The journal of a run: the reports of its agents and the messages of the maintainer, in order. It is the only truth of
//! a run: flow rebuilds from it the memory that a guard reads.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use flow_api::{Outcome, Report};
use serde::{Deserialize, Serialize};

/// The name that an entry of the maintainer is from.
pub const MAINTAINER: &str = "maintainer";

/// The journal of a run, kept in a file with one entry on each line.
#[derive(Debug)]
pub struct Journal {
    file: File,
    /// The length of the file up to the end of its last entry.
    len: u64,
    entries: Vec<Entry>,
}

/// An entry of the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Its place in the journal, from 1. Signed, as CEL takes no number away from an unsigned one.
    pub n: i64,
    /// The agent it is from, or [`MAINTAINER`].
    pub from: String,
    /// What it holds.
    #[serde(flatten)]
    pub what: What,
}

/// What an entry holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum What {
    /// The report of an agent.
    Report {
        /// The report, as the agent gave it.
        report: Report,
    },
    /// What the maintainer says to an agent that asked nothing.
    Message {
        /// The agent.
        to: String,
        /// The maintainer's words.
        words: String,
    },
    /// What the maintainer answers to the question of an agent.
    Answer {
        /// The agent that asked.
        answers: String,
        /// The maintainer's words.
        words: String,
    },
    /// The maintainer sends the run to a state, where it goes on with its task.
    Restart {
        /// The state.
        state: String,
        /// The maintainer's words, empty when they said none.
        words: String,
    },
}

impl Journal {
    /// Opens the journal kept in the file at `path`, which is created when it is not there.
    ///
    /// A last line with no end is cut: flow stopped while it wrote it, so nobody was told that it was kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or written, when it is open already, as two journals would write over each other,
    /// or when a line of it is not the next entry.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        file.try_lock().map_err(|error| {
            let error = io::Error::from(error);

            io::Error::new(
                error.kind(),
                format!("{} is open already: {error}", path.display()),
            )
        })?;

        let mut bytes = Vec::new();

        file.read_to_end(&mut bytes)?;

        let end = bytes.iter().rposition(|&byte| byte == b'\n');
        let kept = &bytes[..end.map_or(0, |end| end + 1)];
        let mut entries = Vec::new();

        for line in kept.split_inclusive(|&byte| byte == b'\n') {
            let n = entries.len() as i64 + 1;
            let refused = |why: String| {
                let why = format!("{}:{n}: {why}", path.display());

                io::Error::new(io::ErrorKind::InvalidData, why)
            };
            let entry: Entry =
                serde_json::from_slice(line).map_err(|error| refused(error.to_string()))?;

            if entry.n != n {
                return Err(refused(format!("the entry has the number {}", entry.n)));
            }

            entries.push(entry);
        }

        let len = kept.len() as u64;

        Ok(Self { file, len, entries })
    }

    /// Adds an entry from `from`, on the disk before it is in the journal.
    ///
    /// # Errors
    ///
    /// When the file cannot be written. The entry is then not in the journal, and is cut from the file if the disk
    /// still allows it.
    pub fn push(&mut self, from: impl Into<String>, what: What) -> io::Result<&Entry> {
        let entry = Entry {
            n: self.entries.len() as i64 + 1,
            from: from.into(),
            what,
        };
        let mut line = serde_json::to_vec(&entry)?;

        line.push(b'\n');

        if let Err(error) = self.write(&line) {
            // The line may be whole in the file, and must not be there at the next opening. A disk that refuses this too
            // is tried again at the next write: the first error is the one to tell.
            let _ = self.file.set_len(self.len);

            return Err(error);
        }

        self.len += line.len() as u64;
        Ok(self.entries.push_mut(entry))
    }

    /// Writes `line` after the last entry, in place of what a write that failed may have left.
    fn write(&mut self, line: &[u8]) -> io::Result<()> {
        self.file.set_len(self.len)?;
        self.file.seek(SeekFrom::Start(self.len))?;
        self.file.write_all(line)?;
        self.file.sync_data()
    }

    /// Every entry, in order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

impl Drop for Journal {
    /// Gives the lock back at once. Closing the file is not enough: a program that flow starts at this moment has the
    /// file too, until it runs.
    fn drop(&mut self) {
        // The system gives it back anyway, once that program runs.
        let _ = self.file.unlock();
    }
}

/// The reports of `entries` that a guard sees, in order, each with the `n` of its entry: those of a task that is done,
/// or had nothing to do.
pub fn reports(entries: &[Entry]) -> impl DoubleEndedIterator<Item = (i64, &Report)> {
    entries.iter().filter_map(|entry| match &entry.what {
        What::Report { report } if is_finished(report.outcome) => Some((entry.n, report)),
        _ => None,
    })
}

/// The words of the maintainer who sent the run to the state of the task under way, when they said some: those of the
/// last entry with `state`, when no task is over since.
pub(crate) fn words_of_restart(entries: &[Entry]) -> Option<&str> {
    for entry in entries.iter().rev() {
        match &entry.what {
            What::Report { report } if is_finished(report.outcome) => return None,
            What::Restart { words, .. } => return (!words.is_empty()).then_some(words.as_str()),
            _ => {}
        }
    }

    None
}

/// Whether a task that ended so is over, and a guard sees its report. The other outcomes are flow's to handle.
pub(crate) fn is_finished(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Done | Outcome::NothingToDo)
}

#[cfg(test)]
mod tests {
    use super::Journal;

    /// A program that flow starts has the file for an instant, as a copy of it does here.
    #[test]
    fn a_closed_journal_opens_again_at_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("journal.jsonl");
        let journal = Journal::open(&path).expect("it opens");
        let _copy = journal.file.try_clone().expect("a copy");

        drop(journal);
        Journal::open(&path).expect("it opens again");
    }
}
