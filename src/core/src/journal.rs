//! The journal of a run: the reports of its agents, the messages of the maintainer, and each conversation of an agent
//! that was lost, in order. It is the only truth of a run: flow rebuilds from it the memory that a guard reads.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub use flow_api::{Entry, What};
use flow_api::{Outcome, Report};
use jiff::Timestamp;

use crate::workflow::{QUESTION, TO};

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

        let (entries, len) = parse(path, &bytes)?;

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
            at: Some(format!("{:.0}", Timestamp::now())),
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

/// Reads the journal kept in the file at `path`, as [`Journal::open`] does, with no lock and no write: a run that holds
/// it open may still be writing it. A last line with no end is left out.
///
/// # Errors
///
/// When the file cannot be read, or when a line of it is not the next entry.
pub fn read(path: &Path) -> io::Result<Vec<Entry>> {
    let bytes = std::fs::read(path)?;
    let (entries, _) = parse(path, &bytes)?;

    Ok(entries)
}

/// The reports of `entries` that hold points of the kind `kind`, each with those points only. The messages of the
/// maintainer are left out, and the rest of each report stays as it is.
pub fn with_points(entries: Vec<Entry>, kind: &str) -> Vec<Entry> {
    let kept = entries.into_iter().filter_map(|mut entry| {
        let What::Report { report, .. } = &mut entry.what else {
            return None;
        };

        report.points.retain(|point| point.kind == kind);
        (!report.points.is_empty()).then_some(entry)
    });

    kept.collect()
}

/// The entries of `bytes`, the content of the journal at `path`, and the length of what holds them: a last line with no
/// end is left out, as flow stopped while it wrote it.
fn parse(path: &Path, bytes: &[u8]) -> io::Result<(Vec<Entry>, u64)> {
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

    Ok((entries, kept.len() as u64))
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
        What::Report { report, .. } if is_finished(report.outcome) => Some((entry.n, report)),
        _ => None,
    })
}

/// The words of the maintainer who sent the run to the state of the task under way, empty when they said none: those of
/// the last entry with `state`, when no task is over since.
pub(crate) fn words_of_restart(entries: &[Entry]) -> Option<&str> {
    for entry in entries.iter().rev() {
        match &entry.what {
            // An answer to the agent of the task is no end of that task.
            What::Report {
                report,
                answers: None,
            } if is_finished(report.outcome) => return None,
            What::Restart { words, .. } => return Some(words.as_str()),
            _ => {}
        }
    }

    None
}

/// The question under way that an agent asked another task, and not the maintainer: the task asked, and the report
/// that asks. There is none once a task has reported its end, such as the answer, or the maintainer sent the run to a
/// state.
pub(crate) fn asked(entries: &[Entry]) -> Option<(&str, &Report)> {
    for entry in entries.iter().rev() {
        match &entry.what {
            What::Restart { .. } => return None,
            What::Report { report, .. } if is_finished(report.outcome) => return None,
            What::Report { report, .. } if report.outcome == Outcome::NeedsAnswer => {
                return addressee(report).map(|to| (to, report));
            }
            _ => {}
        }
    }

    None
}

/// The task that the questions of `report` are for, with `to`: `None` when they are for the maintainer.
pub(crate) fn addressee(report: &Report) -> Option<&str> {
    let mut questions = report.points.iter().filter(|point| point.kind == QUESTION);

    questions.find_map(|point| point.text(TO))
}

/// How many times the agent of the task under way asked the task `to`: since that task began, after the last report
/// that ended a task of a state, or since the maintainer last sent the run to a state.
pub(crate) fn times_asked(entries: &[Entry], to: &str) -> u32 {
    let mut times = 0;

    for entry in entries.iter().rev() {
        match &entry.what {
            What::Restart { .. } => break,
            What::Report {
                report,
                answers: None,
            } if is_finished(report.outcome) => break,
            What::Report { report, .. } if report.outcome == Outcome::NeedsAnswer => {
                times += u32::from(addressee(report) == Some(to));
            }
            _ => {}
        }
    }

    times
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
