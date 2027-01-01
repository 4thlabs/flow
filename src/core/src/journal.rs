//! The journal of a run: the reports of its agents, the messages of the maintainer, and each conversation of an agent
//! that was lost, in order. It is the only truth of a run: flow rebuilds from it the memory that a guard reads.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::SystemTime;

pub use flow_api::{Entry, JournalPart, Line, What};
use flow_api::{Outcome, Report};
use jiff::Timestamp;
use serde::Serialize;

use crate::workflow::{QUESTION, TO, Workflow};

/// The name that an entry of the maintainer is from.
pub const MAINTAINER: &str = "maintainer";

/// The name that the report of a task with no agent is from: flow does it itself.
pub(crate) const FLOW: &str = "flow";

/// The most bytes of JSON that a [`JournalPart`] holds, unless its one item is over it alone: the answer of a tool has
/// a limit too.
pub const BUDGET: usize = 32 * 1024;

/// What a [`Line`] keeps of the first line of a text, in characters, `…` included.
const FIRST: usize = 200;

/// What a [`JournalPart`] holds besides its items, and more: its braces, the name of its list, and `next`.
const FRAME: usize = 64;

/// `at` in RFC 3339 to the second, such as `2026-12-23T10:04:05Z`, as an entry of the journal tells when it was written.
/// A moment out of the years that it can write is given as the nearest one that it can.
pub fn moment(at: SystemTime) -> String {
    let at = Timestamp::try_from(at).unwrap_or_else(|_| match at < SystemTime::UNIX_EPOCH {
        true => Timestamp::MIN,
        false => Timestamp::MAX,
    });

    format!("{at:.0}")
}

/// The moment `at` of an entry, `None` when it is not one that [`moment`] writes.
pub(crate) fn read_moment(at: &str) -> Option<SystemTime> {
    SystemTime::try_from(at.parse::<Timestamp>().ok()?).ok()
}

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
            at: Some(moment(SystemTime::now())),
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

/// The reports of `entries` that hold a point of one of the kinds `kinds`, each once, with its points of those kinds
/// only, in their order. With no kind, every entry, as it is. Else the messages of the maintainer and the conversations
/// lost are left out, and the rest of each report stays as it is.
pub fn with_points(entries: Vec<Entry>, kinds: &[String]) -> Vec<Entry> {
    if kinds.is_empty() {
        return entries;
    }

    let kept = entries.into_iter().filter_map(|mut entry| {
        let What::Report { report, .. } = &mut entry.what else {
            return None;
        };

        report.points.retain(|point| kinds.contains(&point.kind));
        (!report.points.is_empty()).then_some(entry)
    });

    kept.collect()
}

/// What is wrong in `kinds`, the kinds of points that a read of the journal takes, `None` when nothing is. A kind
/// written with a comma, as `question,finding`, holds several, which go apart in the list: no kind has a comma, so it
/// would match nothing, and the agent would take an empty answer for no point.
pub fn kinds_problem(kinds: &[String]) -> Option<String> {
    let joined: Vec<&String> = kinds.iter().filter(|kind| kind.contains(',')).collect();

    if joined.is_empty() {
        return None;
    }

    let written: Vec<String> = joined.iter().map(|kind| format!("{kind:?}")).collect();
    let apart: Vec<String> = joined
        .iter()
        .flat_map(|kind| kind.split(','))
        .map(|kind| format!("{:?}", kind.trim()))
        .collect();

    Some(format!(
        "a kind of point holds a comma: {}. Give each kind apart, as [{}]",
        written.join(", "),
        apart.join(", ")
    ))
}

/// The part of `entries` that `task_journal` gives, from the entry `from` on, 1 when it is `None`. With neither `to`
/// nor a kind of `points`, it is the index; else whole entries up to `to`, the last one when it is `None`, and with
/// kinds only the reports that [`with_points`] keeps. It takes them in order while its JSON stays within [`BUDGET`],
/// and the first one always, so that nothing is cut inside an entry. Its `next` is where the rest starts.
pub fn part(
    entries: Vec<Entry>,
    from: Option<i64>,
    to: Option<i64>,
    points: &[String],
) -> JournalPart {
    let from = from.unwrap_or(1);
    let in_range = |entry: &Entry| entry.n >= from && to.is_none_or(|to| entry.n <= to);
    let entries: Vec<Entry> = entries.into_iter().filter(in_range).collect();

    if to.is_none() && points.is_empty() {
        let lines = entries.iter().map(line).collect();
        let (index, next) = within_budget(lines, |line| line.n);

        return JournalPart {
            index,
            next,
            ..JournalPart::default()
        };
    }

    let (entries, next) = within_budget(with_points(entries, points), |entry| entry.n);

    JournalPart {
        entries,
        next,
        ..JournalPart::default()
    }
}

/// The items at the head of `items` whose JSON stays within [`BUDGET`], one at least, and the number of the first one
/// left, which `n` gives.
fn within_budget<T: Serialize>(items: Vec<T>, n: impl Fn(&T) -> i64) -> (Vec<T>, Option<i64>) {
    let mut taken = Vec::new();
    let mut size = FRAME;

    for item in items {
        // A comma comes before each item but the first.
        let bytes = serde_json::to_vec(&item)
            .expect("an entry and its line are JSON, as the journal holds them")
            .len()
            + usize::from(!taken.is_empty());

        if !taken.is_empty() && size + bytes > BUDGET {
            return (taken, Some(n(&item)));
        }

        size += bytes;
        taken.push(item);
    }

    (taken, None)
}

/// The line of `entry` in the index.
fn line(entry: &Entry) -> Line {
    let (task, outcome, text) = match &entry.what {
        What::Report { report, .. } => (
            Some(report.task.clone()),
            Some(report.outcome),
            report.summary.as_str(),
        ),
        What::Message { words, .. } | What::Answer { words, .. } | What::Restart { words, .. } => {
            (None, None, words.as_str())
        }
        What::Lost { why } => (None, None, why.as_str()),
    };

    Line {
        n: entry.n,
        from: entry.from.clone(),
        at: entry.at.clone(),
        task,
        outcome,
        first: first_line(text),
    }
}

/// The first line of `text`, cut on a character with `…` when it is longer than [`FIRST`].
fn first_line(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default();

    if first.chars().count() <= FIRST {
        return first.to_owned();
    }

    let mut cut: String = first.chars().take(FIRST - 1).collect();

    cut.push('…');
    cut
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
        What::Report { report, .. } if report.outcome.is_finished() => Some((entry.n, report)),
        _ => None,
    })
}

/// The words of the maintainer who sent the run to the state of the task under way, empty when they said none: those of
/// the last entry with `state`, when no task of `workflow` is over since.
pub(crate) fn words_of_restart<'a>(entries: &'a [Entry], workflow: &Workflow) -> Option<&'a str> {
    for entry in entries.iter().rev() {
        match &entry.what {
            // An answer to the agent of the task is no end of that task.
            What::Report {
                report,
                answers: None,
            } if workflow.is_over(report) => return None,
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
            What::Report { report, .. } if report.outcome.is_finished() => return None,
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
            } if report.outcome.is_finished() => break,
            What::Report { report, .. } if report.outcome == Outcome::NeedsAnswer => {
                times += u32::from(addressee(report) == Some(to));
            }
            _ => {}
        }
    }

    times
}

/// Whether a task that ended so is over, and a guard sees its report. A task that flow publishes, `is_published`, is
/// over too when it failed: its report says that the work is red, and the workflow says what comes next.
pub(crate) fn is_over(outcome: Outcome, is_published: bool) -> bool {
    outcome.is_finished() || (is_published && outcome == Outcome::Failed)
}

#[cfg(test)]
mod tests {
    use flow_api::{Outcome, Point, Report, Said};

    use super::{BUDGET, Entry, Journal, JournalPart, Line, MAINTAINER, What, kinds_problem, part};

    /// The entry `n`, a report of `task` whose summary is `summary`, with a point of each kind of `kinds`.
    fn report(n: i64, task: &str, summary: &str, kinds: &[&str]) -> Entry {
        let points = kinds
            .iter()
            .map(|kind| Point::new(kind, [("text", Said::Text(format!("{kind} of {n}")))]));

        Entry {
            n,
            from: "writer".to_owned(),
            at: Some("2026-12-23T10:04:05Z".to_owned()),
            what: What::Report {
                report: Report {
                    task: task.to_owned(),
                    outcome: Outcome::Done,
                    head: "3e03".to_owned(),
                    summary: summary.to_owned(),
                    points: points.collect(),
                },
                answers: None,
            },
        }
    }

    /// The kinds of points that `task_journal` takes.
    fn kinds(kinds: &[&str]) -> Vec<String> {
        kinds.iter().map(|kind| (*kind).to_owned()).collect()
    }

    /// The entry `n`, words of the maintainer to the writer.
    fn message(n: i64, words: &str) -> Entry {
        Entry {
            n,
            from: MAINTAINER.to_owned(),
            at: None,
            what: What::Message {
                to: "writer".to_owned(),
                words: words.to_owned(),
            },
        }
    }

    fn size(part: &JournalPart) -> usize {
        serde_json::to_vec(part).expect("JSON").len()
    }

    #[test]
    fn the_index_gives_a_line_for_each_entry() {
        let long = "é".repeat(300);
        let entries = vec![
            report(1, "write", "It is written.\nThe rest.", &[]),
            message(2, "Drop this paragraph.\nAnd that one."),
            report(3, "check", &long, &[]),
            Entry {
                n: 4,
                from: MAINTAINER.to_owned(),
                at: None,
                what: What::Restart {
                    state: "Check".to_owned(),
                    words: String::new(),
                },
            },
        ];
        let part = part(entries, None, None, &[]);
        let cut = "é".repeat(199) + "…";

        assert_eq!(
            part.index,
            [
                Line {
                    n: 1,
                    from: "writer".to_owned(),
                    at: Some("2026-12-23T10:04:05Z".to_owned()),
                    task: Some("write".to_owned()),
                    outcome: Some(Outcome::Done),
                    first: "It is written.".to_owned(),
                },
                Line {
                    n: 2,
                    from: MAINTAINER.to_owned(),
                    at: None,
                    task: None,
                    outcome: None,
                    first: "Drop this paragraph.".to_owned(),
                },
                Line {
                    n: 3,
                    from: "writer".to_owned(),
                    at: Some("2026-12-23T10:04:05Z".to_owned()),
                    task: Some("check".to_owned()),
                    outcome: Some(Outcome::Done),
                    first: cut,
                },
                Line {
                    n: 4,
                    from: MAINTAINER.to_owned(),
                    at: None,
                    task: None,
                    outcome: None,
                    first: String::new(),
                },
            ]
        );
        assert_eq!(part.index[2].first.chars().count(), 200);
        assert!(part.entries.is_empty());
        assert_eq!(part.next, None);

        // An empty field is left out.
        let json = serde_json::to_value(&part).expect("JSON");

        assert_eq!(json.as_object().expect("an object").len(), 1, "{json}");
        assert_eq!(
            json["index"][1],
            serde_json::json!({"n": 2, "from": "maintainer", "first": "Drop this paragraph."})
        );
    }

    /// A conversation lost is in the index, from its agent, and holds no point.
    #[test]
    fn the_index_gives_a_line_to_a_lost_conversation() {
        let long = "é".repeat(300);
        let entries = vec![
            report(1, "write", "It is written.", &["finding"]),
            Entry {
                n: 2,
                from: "writer".to_owned(),
                at: Some("2026-12-23T10:05:00Z".to_owned()),
                what: What::Lost {
                    why: format!("{long}\nThe rest."),
                },
            },
        ];
        let index = part(entries.clone(), None, None, &[]);

        assert_eq!(
            index.index[1],
            Line {
                n: 2,
                from: "writer".to_owned(),
                at: Some("2026-12-23T10:05:00Z".to_owned()),
                task: None,
                outcome: None,
                first: "é".repeat(199) + "…",
            }
        );
        assert_eq!(part(entries.clone(), None, Some(2), &[]).entries, entries);
        assert_eq!(
            part(entries.clone(), None, None, &kinds(&["finding"])).entries,
            entries[..1]
        );
    }

    #[test]
    fn whole_entries_come_in_parts_within_the_budget() {
        let summary = "x".repeat(1000);
        let entries: Vec<Entry> = (1..=100)
            .map(|n| report(n, "write", &summary, &[]))
            .collect();
        let mut read = Vec::new();
        let mut from = None;

        loop {
            let part = part(entries.clone(), from, Some(100), &[]);

            assert!(size(&part) <= BUDGET, "{}", size(&part));
            assert!(part.index.is_empty());
            assert!(!part.entries.is_empty());
            read.extend(part.entries);

            let Some(next) = part.next else { break };

            assert_eq!(next, read.len() as i64 + 1);
            from = Some(next);
        }

        assert_eq!(read, entries);

        // The index pages so too.
        let entries: Vec<Entry> = (1..=500)
            .map(|n| report(n, "write", &summary, &[]))
            .collect();
        let mut numbers = Vec::new();
        let mut from = None;
        let mut parts = 0;

        loop {
            let part = part(entries.clone(), from, None, &[]);

            parts += 1;

            assert!(size(&part) <= BUDGET, "{}", size(&part));
            numbers.extend(part.index.iter().map(|line| line.n));

            let Some(next) = part.next else { break };

            from = Some(next);
        }

        assert!(parts > 2, "{parts}");
        assert_eq!(numbers, (1..=500).collect::<Vec<_>>());
    }

    #[test]
    fn an_entry_over_the_budget_comes_whole_and_alone() {
        let big = "x".repeat(BUDGET * 2);
        let entries = vec![
            report(1, "write", &big, &[]),
            report(2, "write", "Small.", &[]),
        ];
        let first = part(entries.clone(), None, Some(2), &[]);

        assert_eq!(first.entries, entries[..1]);
        assert_eq!(first.next, Some(2));

        let rest = part(entries.clone(), Some(2), Some(2), &[]);

        assert_eq!(rest.entries, entries[1..]);
        assert_eq!(rest.next, None);
    }

    #[test]
    fn points_are_read_within_a_range() {
        let entries = vec![
            report(1, "write", "One.", &["question"]),
            report(2, "write", "Two.", &["finding", "question"]),
            message(3, "Keep it."),
            report(4, "write", "Four.", &["finding"]),
            report(5, "write", "Five.", &["question"]),
        ];
        let part = part(entries, Some(2), Some(4), &kinds(&["question"]));

        assert_eq!(part.entries, [report(2, "write", "Two.", &["question"])]);
        assert_eq!(part.next, None);
    }

    #[test]
    fn a_kind_with_a_comma_is_wrong() {
        assert_eq!(kinds_problem(&kinds(&["question", "finding"])), None);
        assert_eq!(kinds_problem(&[]), None);
        assert_eq!(
            kinds_problem(&kinds(&["question,finding", "reply", "a, b"])).as_deref(),
            Some(concat!(
                r#"a kind of point holds a comma: "question,finding", "a, b". "#,
                r#"Give each kind apart, as ["question", "finding", "a", "b"]"#,
            ))
        );
    }

    /// An entry with both kinds comes once, with its points in their order, and one with a third kind only is left out.
    #[test]
    fn points_of_two_kinds_are_read_at_once() {
        let entries = vec![
            report(1, "write", "One.", &["question", "note", "finding"]),
            report(2, "write", "Two.", &["note"]),
            message(3, "Keep it."),
            report(4, "write", "Four.", &["finding"]),
            report(5, "write", "Five.", &["finding", "question"]),
        ];
        let part = part(entries, None, None, &kinds(&["finding", "question"]));

        assert_eq!(
            part.entries,
            [
                report(1, "write", "One.", &["question", "finding"]),
                report(4, "write", "Four.", &["finding"]),
                report(5, "write", "Five.", &["finding", "question"]),
            ]
        );
        assert_eq!(part.next, None);
    }

    #[test]
    fn a_range_with_no_entry_gives_an_empty_part() {
        let entries = vec![report(1, "write", "One.", &[]), message(2, "Two.")];
        let empty = JournalPart::default();

        for (from, to) in [(Some(3), None), (Some(2), Some(1)), (Some(5), Some(9))] {
            assert_eq!(
                part(entries.clone(), from, to, &[]),
                empty,
                "{from:?} {to:?}"
            );
        }

        assert_eq!(
            part(entries.clone(), None, None, &kinds(&["finding"])),
            empty
        );
        assert_eq!(part(Vec::new(), None, None, &[]), empty);
        assert_eq!(
            serde_json::to_value(&empty).expect("JSON"),
            serde_json::json!({})
        );
    }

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
