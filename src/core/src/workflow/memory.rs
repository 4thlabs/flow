//! The memory of a run: what the expressions read of its journal, kept as the journal grows, entry by entry.

use std::collections::{BTreeSet, HashMap};
use std::mem;

use cel::Value;
use cel::common::types::{CelList, CelMap, CelMapKey};
use cel::common::value::{CowVal, Val};
use cel::context::VariableResolver;
use flow_api::{Point, Report};
use serde::Serialize;

use super::Workflow;
use super::expression::{ALL, LAST};
use super::values::At;
use crate::journal::{Entry, MAINTAINER, What, is_over};

/// The memory of a run of a workflow: `all` and `last`, as CEL reads them, and the last reports that led the run a
/// step. It holds only what it took of the journal, entry by entry: [`Memory::follow`] takes the entries that came since,
/// and starts again from the first when the journal is not the one that it followed.
#[derive(Debug)]
pub struct Memory {
    /// The tasks of the workflow, then the maintainer: the names of `all` and `last`.
    names: Vec<String>,
    /// Those of the tasks with no agent, whose failure a guard reads.
    published: BTreeSet<String>,
    /// `all`: for each name, its entries in order.
    all: CelMap<'static>,
    /// `last`: for each name, its last entry, or an empty one.
    last: CelMap<'static>,
    /// How many entries of the journal it took.
    seen: usize,
    /// The `n` of the last entry it took.
    last_n: Option<i64>,
    /// The last report that led the run a step, with its `n`: one that ended a task, and answers nothing.
    step: Option<(i64, Value)>,
    /// The step before `step`.
    before: Option<(i64, Value)>,
    /// The `n` of the last entry with which the maintainer sent the run to a state, 0 when there is none.
    sent: i64,
}

/// A report as an expression sees it, with the `n` of its entry.
#[derive(Serialize)]
pub(super) struct Numbered<'a> {
    pub(super) n: i64,
    #[serde(flatten)]
    pub(super) report: &'a Report,
    /// Whether it answers the question of an agent, and so led the run nowhere.
    #[serde(skip)]
    pub(super) is_answer: bool,
}

/// A report that has not come, or a task that has none yet: the keys of a report, with `n` 0 and no point.
#[derive(Debug, Default, Serialize)]
pub(super) struct Empty {
    n: i64,
    task: &'static str,
    outcome: &'static str,
    head: &'static str,
    summary: &'static str,
    points: [Point; 0],
}

/// A message of the maintainer before the first: `n` 0, and no words.
#[derive(Debug, Serialize)]
struct Silence {
    n: i64,
    from: &'static str,
    words: &'static str,
}

/// A message of the maintainer as an expression sees it: its entry without `at`, which no guard reads.
#[derive(Serialize)]
struct Message<'a> {
    n: i64,
    from: &'a str,
    #[serde(flatten)]
    what: &'a What,
}

/// What an entry of the journal is to the memory.
enum Remembered<'a> {
    Report(Numbered<'a>),
    Message(Message<'a>),
}

impl Remembered<'_> {
    /// The name that it is kept under: its task, or the maintainer.
    fn name(&self) -> &str {
        match self {
            Remembered::Report(numbered) => &numbered.report.task,
            Remembered::Message(_) => MAINTAINER,
        }
    }

    /// The value that an expression reads.
    fn value(&self) -> Value {
        match self {
            Remembered::Report(numbered) => value_of(numbered),
            Remembered::Message(message) => value_of(message),
        }
    }
}

/// What the memory takes of `entry`: the report of a task that is over, or a message of the maintainer. `None` for a
/// report that a guard does not see. `published` holds the tasks with no agent.
fn remembered<'a>(entry: &'a Entry, published: &BTreeSet<String>) -> Option<Remembered<'a>> {
    match &entry.what {
        What::Report { report, answers }
            if is_over(report.outcome, published.contains(&report.task)) =>
        {
            Some(Remembered::Report(Numbered {
                n: entry.n,
                report,
                is_answer: answers.is_some(),
            }))
        }
        What::Report { .. } | What::Lost { .. } => None,
        What::Message { .. } | What::Answer { .. } | What::Restart { .. } => {
            Some(Remembered::Message(Message {
                n: entry.n,
                from: &entry.from,
                what: &entry.what,
            }))
        }
    }
}

impl Workflow {
    /// The memory of a run of this workflow before its first entry: [`Memory::follow`] takes its journal.
    pub fn memory(&self) -> Memory {
        let tasks = self.tasks.keys().cloned();
        let published = self.tasks.keys().filter(|task| self.is_published(task));

        Memory::empty(
            tasks.chain([MAINTAINER.to_owned()]).collect(),
            published.cloned().collect(),
        )
    }
}

impl Memory {
    /// The memory of no entry, with an empty list in `all` and an empty entry in `last` for each of `names`.
    fn empty(names: Vec<String>, published: BTreeSet<String>) -> Self {
        let all = names.iter().map(|name| {
            let list: Box<dyn Val> = Box::new(CelList::from(Vec::new()));

            (key(name), list)
        });
        let last = names.iter().map(|name| {
            let empty = match name.as_str() {
                MAINTAINER => value_of(Silence {
                    n: 0,
                    from: MAINTAINER,
                    words: "",
                }),
                _ => value_of(Empty::default()),
            };

            (key(name), val_of(empty))
        });

        Self {
            all: CelMap::from(all.collect::<HashMap<_, _>>()),
            last: CelMap::from(last.collect::<HashMap<_, _>>()),
            names,
            published,
            seen: 0,
            last_n: None,
            step: None,
            before: None,
            sent: 0,
        }
    }

    /// Takes the entries of `journal` that came since it last followed it. A journal shorter than the one that it
    /// followed is another one: it starts again from its first entry.
    pub fn follow(&mut self, journal: &[Entry]) {
        if journal.len() < self.seen {
            *self = Self::empty(mem::take(&mut self.names), mem::take(&mut self.published));
        }

        for entry in &journal[self.seen..] {
            self.take(entry);
        }

        self.seen = journal.len();
    }

    /// Takes one more entry.
    fn take(&mut self, entry: &Entry) {
        self.last_n = Some(entry.n);

        if let What::Restart { .. } = entry.what {
            self.sent = entry.n;
        }

        let Some(remembered) = remembered(entry, &self.published) else {
            return;
        };
        let value = remembered.value();

        // An answer to the agent of a task is no step of the run.
        if let Remembered::Report(numbered) = &remembered
            && !numbered.is_answer
        {
            self.before = self.step.replace((numbered.n, value.clone()));
        }

        let key = key(remembered.name());

        // A report of a task that the workflow does not have is under no name.
        if !self.last.contains_key(&key) {
            return;
        }

        let value = val_of(value);
        let mut all = mem::take(&mut self.all).into_inner();
        let entries = all
            .remove(&key)
            .expect("`all` and `last` have the same names");
        let mut entries =
            Vec::<Box<dyn Val>>::try_from(entries).expect("each value of `all` is a list");

        entries.push(value.clone());
        all.insert(key.clone(), Box::new(CelList::from(entries)));
        self.all = CelMap::from(all);

        let mut last = mem::take(&mut self.last).into_inner();

        last.insert(key, value);
        self.last = CelMap::from(last);
    }

    /// `report` and `previous` for an expression read at `at`, or `None` for an empty one.
    pub(super) fn report_and_previous(&self, at: &At<'_>) -> (Option<Value>, Option<Value>) {
        // No report led the run to its state when the maintainer sent it there after the last one.
        let led = |step: &Option<(i64, Value)>| {
            let (n, value) = step.as_ref()?;

            (*n > self.sent).then(|| value.clone())
        };
        let step = || self.step.as_ref().map(|(_, value)| value.clone());

        match at {
            At::Guard => (step(), led(&self.before)),
            At::Prompt => (None, led(&self.step)),
            At::Check(report) => {
                let report = value_of(Numbered {
                    n: self.last_n.map_or(1, |n| n + 1),
                    report,
                    is_answer: false,
                });

                (Some(report), led(&self.step))
            }
        }
    }
}

impl VariableResolver for Memory {
    /// Lends `all` and `last`, which CEL reads as they are kept: none is copied for an expression.
    fn resolve<'b>(&'b self, variable: &str) -> Option<CowVal<'b, 'b>> {
        match variable {
            ALL => Some(CowVal::Borrowed(&self.all)),
            LAST => Some(CowVal::Borrowed(&self.last)),
            _ => None,
        }
    }
}

/// The key of `name` in `all` and `last`.
fn key(name: &str) -> CelMapKey<'static> {
    CelMapKey::from(name.to_owned())
}

/// `value` as CEL keeps it.
fn val_of(value: Value) -> Box<dyn Val> {
    Box::<dyn Val>::try_from(value).expect("a value made of the journal converts to CEL's own")
}

/// `data` as CEL reads it.
pub(super) fn value_of(data: impl Serialize) -> Value {
    cel::to_value(data)
        .expect("the journal and the run hold only texts, numbers, lists and objects")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cel::objects::{Key, Map};
    use flow_api::{Outcome, Said};

    use super::*;

    const WORKFLOW: &str = r#"description = "d"
first = "Write"

[state.Write]
do = "write"
next = [{ id = "W1", to = "End" }]

[state.End]

[agents]
writer = { cli = "claude", model = "opus", effort = "high" }
reader = { cli = "claude", model = "opus", effort = "high" }

[tasks]
write = { prompt = "write.md", agent = "writer", asks = { check = 2 } }
check = { prompt = "check.md", agent = "reader" }

[points.finding]
about = "Something to fix."
keys = { id = "text: Its name." }
"#;

    fn report(task: &str, outcome: Outcome, answers: Option<&str>) -> What {
        let finding = Point::new("finding", [("id", Said::from("F1"))]);

        What::Report {
            report: Report {
                task: task.to_owned(),
                outcome,
                head: "abc".to_owned(),
                summary: format!("{task} {outcome:?}"),
                points: vec![finding],
            },
            answers: answers.map(str::to_owned),
        }
    }

    /// A journal with steps, questions and their answers, reports that a guard does not see, a task that the workflow
    /// does not have, and each message of the maintainer.
    fn journal() -> Vec<Entry> {
        let words = |text: &str| text.to_owned();
        let whats = [
            report("write", Outcome::Done, None),
            report("write", Outcome::NeedsAnswer, None),
            report("check", Outcome::Done, Some("writer")),
            What::Message {
                to: words("writer"),
                words: words("go on"),
            },
            report("write", Outcome::Done, None),
            What::Answer {
                answers: words("writer"),
                words: words("yes"),
            },
            What::Restart {
                state: words("Write"),
                words: words("again"),
            },
            report("check", Outcome::Failed, None),
            report("check", Outcome::NothingToDo, None),
            report("other", Outcome::Done, None),
            report("write", Outcome::Done, None),
            What::Restart {
                state: words("Write"),
                words: String::new(),
            },
            report("check", Outcome::Done, Some("writer")),
            report("write", Outcome::NeedsDecision, None),
        ];

        whats
            .into_iter()
            .zip(1..)
            .map(|(what, n)| Entry {
                n,
                from: words("agent"),
                at: None,
                what,
            })
            .collect()
    }

    /// The memory rebuilt from the whole journal at once: what the kept one must equal.
    struct Rebuilt<'a> {
        journal: &'a [Entry],
        remembered: Vec<Remembered<'a>>,
    }

    impl<'a> Rebuilt<'a> {
        fn new(journal: &'a [Entry], workflow: &Workflow) -> Self {
            let published = workflow.memory().published;
            let remembered = |entry| remembered(entry, &published);

            Self {
                journal,
                remembered: journal.iter().filter_map(remembered).collect(),
            }
        }

        fn names(workflow: &Workflow) -> impl Iterator<Item = &str> {
            let tasks = workflow.tasks.keys().map(String::as_str);

            tasks.chain([MAINTAINER])
        }

        fn last(&self, workflow: &Workflow) -> Value {
            let by_name = Self::names(workflow).map(|name| {
                let found = self
                    .remembered
                    .iter()
                    .rev()
                    .find(|entry| entry.name() == name);
                let value = match found {
                    Some(entry) => entry.value(),
                    None if name == MAINTAINER => value_of(Silence {
                        n: 0,
                        from: MAINTAINER,
                        words: "",
                    }),
                    None => value_of(Empty::default()),
                };

                (name.to_owned(), value)
            });

            map_of(by_name)
        }

        fn all(&self, workflow: &Workflow) -> Value {
            let by_name = Self::names(workflow).map(|name| {
                let entries = self.remembered.iter().filter(|entry| entry.name() == name);
                let entries: Vec<Value> = entries.map(Remembered::value).collect();

                (name.to_owned(), Value::List(Arc::new(entries)))
            });

            map_of(by_name)
        }

        fn report_and_previous(&self, at: &At<'_>) -> (Option<Value>, Option<Value>) {
            let mut reports = self.remembered.iter().filter_map(|entry| match entry {
                Remembered::Report(report) if !report.is_answer => Some(report),
                Remembered::Report(_) | Remembered::Message(_) => None,
            });
            let sent = self
                .journal
                .iter()
                .rev()
                .find(|entry| matches!(entry.what, What::Restart { .. }));
            let sent = sent.map_or(0, |entry| entry.n);
            let led = |report: Option<&Numbered<'_>>| {
                report.filter(|report| report.n > sent).map(value_of)
            };

            match at {
                At::Guard => (reports.next_back().map(value_of), led(reports.next_back())),
                At::Prompt => (None, led(reports.next_back())),
                At::Check(report) => {
                    let n = self.journal.last().map_or(1, |entry| entry.n + 1);
                    let report = value_of(Numbered {
                        n,
                        report,
                        is_answer: false,
                    });

                    (Some(report), led(reports.next_back()))
                }
            }
        }
    }

    fn map_of(entries: impl Iterator<Item = (String, Value)>) -> Value {
        let map = entries.map(|(name, value)| (Key::String(Arc::new(name)), value));

        Value::Map(Map {
            map: Arc::new(map.collect()),
        })
    }

    /// The kept memory gives the values that a rebuild from `journal` gives.
    fn assert_rebuilt(memory: &Memory, journal: &[Entry], workflow: &Workflow) {
        let rebuilt = Rebuilt::new(journal, workflow);
        let value = |map: &CelMap<'static>| {
            Value::try_from(map as &dyn Val).expect("the memory converts to a value")
        };
        let coming = Report {
            task: "write".to_owned(),
            outcome: Outcome::Done,
            head: "abc".to_owned(),
            summary: "coming".to_owned(),
            points: Vec::new(),
        };
        let at = journal.len();

        assert_eq!(value(&memory.all), rebuilt.all(workflow), "all, at {at}");
        assert_eq!(value(&memory.last), rebuilt.last(workflow), "last, at {at}");

        for place in [At::Guard, At::Prompt, At::Check(&coming)] {
            assert_eq!(
                memory.report_and_previous(&place),
                rebuilt.report_and_previous(&place),
                "report and previous, at {at}"
            );
        }
    }

    #[test]
    fn the_kept_memory_is_the_one_rebuilt_from_the_journal() {
        let workflow = Workflow::parse(WORKFLOW).expect("a workflow");
        let journal = journal();
        let mut memory = workflow.memory();

        for end in 0..=journal.len() {
            memory.follow(&journal[..end]);
            assert_rebuilt(&memory, &journal[..end], &workflow);
        }

        // The memory of the whole journal, taken at once.
        let mut at_once = workflow.memory();

        at_once.follow(&journal);
        assert_rebuilt(&at_once, &journal, &workflow);
    }

    #[test]
    fn a_shorter_journal_is_followed_from_its_first_entry() {
        let workflow = Workflow::parse(WORKFLOW).expect("a workflow");
        let journal = journal();
        let mut memory = workflow.memory();

        memory.follow(&journal);

        // Another run: its entries are not the first ones of the journal followed.
        let other: Vec<Entry> = journal[6..9]
            .iter()
            .zip(1..)
            .map(|(entry, n)| Entry { n, ..entry.clone() })
            .collect();

        memory.follow(&other);
        assert_rebuilt(&memory, &other, &workflow);
    }

    /// The task with no agent says that the work is red with `failed`, and the workflow decides what comes next.
    #[test]
    fn a_failure_is_in_the_memory_only_for_a_task_with_no_agent() {
        let text = WORKFLOW
            .replace("do = \"write\"", "do = \"publish\"")
            .replace("[tasks]", "[tasks]\npublish = { forge = \"publish.md\" }");
        let workflow = Workflow::parse(&text).expect("a workflow");
        let journal: Vec<Entry> = ["check", "publish", "write"]
            .into_iter()
            .zip(1..)
            .map(|(task, n)| Entry {
                n,
                from: "x".to_owned(),
                at: None,
                what: report(task, Outcome::Failed, None),
            })
            .collect();
        let mut memory = workflow.memory();

        // The memory keeps the rule when it starts again too.
        memory.follow(&journal);
        memory.follow(&[]);
        memory.follow(&journal);
        assert_rebuilt(&memory, &journal, &workflow);

        let all = Rebuilt::new(&journal, &workflow).remembered;
        let names: Vec<&str> = all.iter().map(Remembered::name).collect();

        assert_eq!(names, ["publish"]);
        assert_eq!(
            memory.report_and_previous(&At::Prompt).1,
            Some(all[0].value())
        );
    }

    /// `at` is only shown: a guard sees an entry as it did before flow wrote the time.
    #[test]
    fn the_time_of_an_entry_is_not_in_the_memory() {
        let workflow = Workflow::parse(WORKFLOW).expect("a workflow");
        let timed = |what: What, n: i64| Entry {
            n,
            from: MAINTAINER.to_owned(),
            at: Some("2026-12-23T10:04:05Z".to_owned()),
            what,
        };
        let journal = [
            timed(report("write", Outcome::Done, None), 1),
            timed(
                What::Message {
                    to: "writer".to_owned(),
                    words: "go on".to_owned(),
                },
                2,
            ),
        ];
        let mut memory = workflow.memory();

        memory.follow(&journal);

        let mut context = cel::Context::default();

        context.add_variable_from_value(
            LAST,
            Value::try_from(&memory.last as &dyn Val).expect("a value"),
        );
        context.add_variable_from_value(
            ALL,
            Value::try_from(&memory.all as &dyn Val).expect("a value"),
        );

        for (expression, expected) in [
            ("has(last.maintainer.words)", true),
            ("has(last.maintainer.at)", false),
            ("all.maintainer.exists(m, has(m.at))", false),
            ("has(last.write.at)", false),
        ] {
            let program = cel::Program::compile(expression).expect("CEL");

            assert_eq!(
                program.execute(&context),
                Ok(Value::Bool(expected)),
                "{expression}"
            );
        }
    }

    /// A conversation lost is neither a report nor a message: `last`, `all` and `previous` are those of the journal
    /// without it.
    #[test]
    fn a_lost_conversation_is_not_in_the_memory() {
        let workflow = Workflow::parse(WORKFLOW).expect("a workflow");
        let entry = |n: i64, what: What| Entry {
            n,
            from: "writer".to_owned(),
            at: None,
            what,
        };
        let written = [entry(1, report("write", Outcome::Done, None))];
        let lost = What::Lost {
            why: "it no longer had it".to_owned(),
        };
        let journal = [written[0].clone(), entry(2, lost)];
        let value = |map: &CelMap<'static>| {
            Value::try_from(map as &dyn Val).expect("the memory converts to a value")
        };
        let (mut before, mut after) = (workflow.memory(), workflow.memory());

        before.follow(&written);
        after.follow(&journal);

        assert_eq!(value(&after.all), value(&before.all));
        assert_eq!(value(&after.last), value(&before.last));

        for place in [At::Guard, At::Prompt] {
            assert_eq!(
                after.report_and_previous(&place),
                before.report_and_previous(&place)
            );
        }

        assert!(after.report_and_previous(&At::Prompt).1.is_some());
    }
}
