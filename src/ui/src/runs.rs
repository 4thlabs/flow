//! The rules of the UI on the runs as flow gives them, with no view: their groups, the search, their repositories, the
//! places they take, what a row says a run does, and for how long, its tone, the task asked that the map lights,
//! whether a workflow can show a run, what the changes of a file count, the questions of a run and their answer, what
//! cleaning it removes, what its story says of each entry of its journal, and the run that the user starts.

use std::collections::BTreeMap;

use flow_api::{
    Colour, NewRun, Outcome, Point, Run, RunDetail, Status, Theme, What, WorkflowDetail,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The three groups of runs, in the order they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    /// A run that waits for the user.
    Waits,
    /// A run that goes on with no one.
    UnderWay,
    /// A run that is over.
    Arrived,
}

impl Group {
    /// The groups, in the order they show.
    const ALL: [Self; 3] = [Self::Waits, Self::UnderWay, Self::Arrived];

    /// The group of a run that does `status`.
    pub(crate) fn of(status: &Status) -> Self {
        match status {
            Status::Asking | Status::Paused { .. } | Status::Ready { .. } => Self::Waits,
            Status::Queued | Status::Working | Status::Waiting => Self::UnderWay,
            Status::Ended | Status::Stopped => Self::Arrived,
        }
    }

    /// What heads the group.
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Self::Waits => "Waits for you",
            Self::UnderWay => "Under way",
            Self::Arrived => "Arrived",
        }
    }
}

/// The runs of `repo` that `search` finds, in their groups, in the order of the groups, then in the order given. A
/// group with no run is left out. With no repository, they are those of every repository.
pub(crate) fn grouped(runs: &[Run], search: &str, repo: Option<&str>) -> Vec<(Group, Vec<Run>)> {
    let found: Vec<&Run> = runs
        .iter()
        .filter(|run| repo.is_none_or(|repo| run.repo == repo) && finds(search, run))
        .collect();

    Group::ALL
        .into_iter()
        .map(|group| {
            let runs = found.iter().filter(|run| Group::of(&run.status) == group);

            (group, runs.map(|run| (*run).clone()).collect::<Vec<_>>())
        })
        .filter(|(_, runs)| !runs.is_empty())
        .collect()
}

/// Whether `search` finds `run`: in its name, its subject, its title, its repository or its workflow, case ignored. An
/// empty search finds every run.
fn finds(search: &str, run: &Run) -> bool {
    let search = search.trim().to_lowercase();
    let title = run.title.as_deref().unwrap_or_default();

    [&run.name, &run.subject, title, &run.repo, &run.workflow]
        .iter()
        .any(|field| field.to_lowercase().contains(&search))
}

/// What `run` is called: its title, else its subject.
pub(crate) fn called(run: &Run) -> &str {
    run.title.as_deref().unwrap_or(&run.subject)
}

/// How many of `runs` wait for the user.
pub(crate) fn waiting(runs: &[Run]) -> usize {
    let waits = |run: &&Run| Group::of(&run.status) == Group::Waits;

    runs.iter().filter(waits).count()
}

/// A repository of the runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    /// Its whole name, as the runs give it, such as `4thlabs/flow`.
    pub(crate) name: String,
    /// What shows of it: the last part of its name, such as `flow`, unless another repository of the runs ends with the
    /// same, and then its whole name.
    pub(crate) shown: String,
    /// How many runs it has.
    pub(crate) runs: usize,
}

/// The repositories of `runs`, each once, in the order of what shows of them.
pub(crate) fn repositories(runs: &[Run]) -> Vec<Repository> {
    let mut counts = BTreeMap::<&str, usize>::new();

    for run in runs {
        *counts.entry(&run.repo).or_default() += 1;
    }

    let last = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
    let mut found: Vec<Repository> = counts
        .iter()
        .map(|(&name, &runs)| {
            let short = last(name);
            let shared = counts.keys().filter(|other| last(other) == short).count() > 1;

            Repository {
                name: name.to_owned(),
                shown: if shared { name.to_owned() } else { short },
                runs,
            }
        })
        .collect();

    found.sort_by(|one, other| one.shown.cmp(&other.shown));
    found
}

/// Whether a run of `runs` is of the repository `repo`.
pub(crate) fn holds(runs: &[Run], repo: &str) -> bool {
    runs.iter().any(|run| run.repo == repo)
}

/// How many of `runs` take a place.
pub(crate) fn taken(runs: &[Run]) -> u32 {
    let taking = runs.iter().filter(|run| run.status.takes_place()).count();

    u32::try_from(taking).unwrap_or(u32::MAX)
}

/// What the row of `run` says it does.
pub(crate) fn doing(run: &Run) -> String {
    match &run.status {
        Status::Asking => "Asks you a question".to_owned(),
        Status::Paused { why } => format!("Paused: {why}"),
        Status::Working => format!("{}, at work", run.state),
        Status::Queued => "In the queue".to_owned(),
        Status::Waiting => "Waiting for its checks".to_owned(),
        Status::Ready { link } => format!("Ready to be merged: {link}"),
        Status::Ended => "Ended".to_owned(),
        Status::Stopped => "Stopped".to_owned(),
    }
}

/// How long ago `since`, the time since when a run is in its status, or at the task of its state while it works, as
/// flow writes it, was at `now_ms`, in milliseconds since the epoch: `now` under a minute, then in whole minutes, hours
/// or days. `None` when `since` is not a time.
pub(crate) fn age(since: &str, now_ms: f64) -> Option<String> {
    let since = since.parse::<Timestamp>().ok()?;
    // A clock a little behind flow's makes a run of the last seconds a little ahead: it is `now` too.
    let minutes = ((now_ms - since.as_millisecond() as f64) / 60_000.0).floor();

    Some(match minutes {
        ..1.0 => "now".to_owned(),
        ..60.0 => format!("{minutes} min"),
        ..1440.0 => format!("{} h", (minutes / 60.0).floor()),
        _ => format!("{} d", (minutes / 1440.0).floor()),
    })
}

/// The colour of the theme that tells what a run that does `status` is at: `working` while it works, `attention` while
/// it waits for the user, and `quiet` otherwise, in the queue and while it waits for its checks too. The one rule of
/// the colour of a status: the mark of a row, the heading of the open run and the train of the map take it.
pub(crate) fn tone(status: &Status) -> fn(&Theme) -> Colour {
    match (status, Group::of(status)) {
        (Status::Working, _) => |theme| theme.working,
        (_, Group::Waits) => |theme| theme.attention,
        _ => |theme| theme.quiet,
    }
}

/// The task that the agent of `run` asked, while the task asked works: none while the run does anything else.
pub(crate) fn lit(run: &Run) -> Option<&str> {
    run.asked
        .as_deref()
        .filter(|_| run.status == Status::Working)
}

/// Whether the map of `workflow` can show `run`: the state of the run is one of its states, and the task that it
/// asked, if any, is one that the task of that state may ask. Else the workflow is older than its file.
pub(crate) fn shows(workflow: &WorkflowDetail, run: &Run) -> bool {
    let Some(state) = workflow.states.iter().find(|state| state.name == run.state) else {
        return false;
    };
    let Some(asked) = &run.asked else {
        return true;
    };

    workflow
        .tasks
        .iter()
        .find(|task| Some(&task.name) == state.task.as_ref())
        .is_some_and(|task| task.asks.iter().any(|ask| ask.task == *asked))
}

/// The lines that a file adds and removes, as `+N −M`, each count left out when it is 0.
pub(crate) fn counts(added: u32, removed: u32) -> String {
    let added = (added > 0).then(|| format!("+{added}"));
    let removed = (removed > 0).then(|| format!("\u{2212}{removed}"));

    [added, removed]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The kind of point that asks the user, flow's own, and its keys: what it asks, what explains it, and the choices.
const QUESTION: &str = "question";
const ASKED: &str = "text";
const DETAIL: &str = "detail";
const OPTIONS: &str = "options";

/// What a question asks, which stands on its own.
pub(crate) fn asked(question: &Point) -> &str {
    question.text(ASKED).unwrap_or_default()
}

/// What explains a question, when it says it.
pub(crate) fn detail(question: &Point) -> Option<&str> {
    question.text(DETAIL)
}

/// The choices of a question, the recommended one first: none when it gives none.
pub(crate) fn options(question: &Point) -> &[String] {
    question.texts(OPTIONS)
}

/// The questions of `detail`: the points `question` of its last report, in their order, while its run asks. None once
/// it asks no more.
pub(crate) fn questions(detail: &RunDetail) -> Vec<Point> {
    if detail.run.status != Status::Asking {
        return Vec::new();
    }

    let points = detail.last_report.iter().flat_map(|report| &report.points);

    points
        .filter(|point| point.kind == QUESTION)
        .cloned()
        .collect()
}

/// What cleaning `detail` removes, as the route `clean` does it, said before it is done.
pub(crate) fn cleaning(detail: &RunDetail) -> String {
    let worktree = match &detail.worktree {
        Some(worktree) => format!(
            "The worktree of the run, {worktree}, is removed if flow made it, without force: one with changes in no \
             commit stays, and the run with it."
        ),
        None => "The run has no worktree left.".to_owned(),
    };

    format!("{worktree} The run leaves every list, and its journal is kept.")
}

/// What the user gives to one question: the option chosen, and the words typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) chosen: Option<String>,
    pub(crate) typed: String,
}

impl Reply {
    /// Its answer: the words typed, as they are, unless they are only blanks; else the option chosen.
    fn answer(&self) -> Option<&str> {
        match self.typed.trim().is_empty() {
            false => Some(&self.typed),
            true => self.chosen.as_deref(),
        }
    }
}

/// The words that answer `questions` with `replies`, one each, in order: one question takes its answer as it is;
/// several, each its question, a line break and its answer, with a blank line between two. Nothing while a question
/// has no answer.
pub(crate) fn answer(questions: &[Point], replies: &[Reply]) -> Option<String> {
    let answers: Vec<&str> = replies.iter().map(Reply::answer).collect::<Option<_>>()?;

    if answers.is_empty() || answers.len() != questions.len() {
        return None;
    }

    if let [one] = answers.as_slice() {
        return Some((*one).to_owned());
    }

    let each: Vec<String> = questions
        .iter()
        .zip(answers)
        .map(|(question, answer)| format!("{}\n{answer}", asked(question)))
        .collect();

    Some(each.join("\n\n"))
}

/// Who the user's words are from, as the journal names them.
const USER: &str = "maintainer";

/// How many characters of a text the story shows, at most, before it is folded.
const FOLD: usize = 600;

/// How many lines of a text the story shows, at most, before it is folded.
const FOLD_LINES: usize = 8;

/// Who an entry of a journal is from, as the story says it: `You` for the user's words, else the agent, as flow names
/// it, or `flow` for the report of a task that no agent does.
pub(crate) fn who(from: &str) -> &str {
    match from {
        USER => "You",
        agent => agent,
    }
}

/// When `at` was, the time flow wrote an entry, at `now_ms`, in milliseconds since the epoch: its hour, with its day
/// when it is not the day of `now_ms`, and its year when it is not its year, in UTC, which it says. `None` when `at`
/// is not a time.
pub(crate) fn when(at: &str, now_ms: f64) -> Option<String> {
    let at = at
        .parse::<Timestamp>()
        .ok()?
        .to_zoned_datetime(TimeZone::UTC);
    let now = Timestamp::from_millisecond(now_ms as i64)
        .ok()?
        .to_zoned_datetime(TimeZone::UTC);
    let format = match (at.date() == now.date(), at.year() == now.year()) {
        (true, _) => "%H:%M UTC",
        (false, true) => "%b %-d, %H:%M UTC",
        (false, false) => "%b %-d %Y, %H:%M UTC",
    };

    Some(at.strftime(format).to_string())
}

/// What an entry of a journal is, as the story says it under who it is from, and its text: the summary of a report, the
/// user's words, or why a conversation was lost.
pub(crate) fn said(what: &What) -> (String, &str) {
    match what {
        What::Report { report, answers } => {
            let ended = ended(report.outcome);
            let line = match answers {
                Some(asker) => format!("{}, {ended}, to the question of {asker}", report.task),
                None => format!("{}, {ended}", report.task),
            };

            (line, &report.summary)
        }
        What::Message { to, words } => (format!("To {to}"), words),
        What::Answer { answers, words } => (format!("The answer to {answers}"), words),
        What::Restart { state, words } => (format!("Sent to {state}"), words),
        What::Lost { why } => ("A conversation was lost".to_owned(), why),
    }
}

/// Whether the text of an entry is Markdown: the summary of a report is, of an agent or of flow. The user's words and
/// why a conversation was lost are shown as they were written, each line on its own, as an answer puts each question on
/// a line of its own.
pub(crate) fn in_markdown(what: &What) -> bool {
    matches!(what, What::Report { .. })
}

/// How a task ended, as the story says it.
fn ended(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Done => "done",
        Outcome::NothingToDo => "nothing to do",
        Outcome::NeedsDecision => "asks you",
        Outcome::NeedsAnswer => "asks another task",
        Outcome::Failed => "failed",
    }
}

/// The beginning of `text` that the story shows while it is folded, with `…` where it is cut: none when it is short
/// enough to show whole. It is cut at the end of a line that keeps half of what fits at least, else of a word, so that
/// a short first line is not all that shows. `…` takes the place of a final `.`, `,`, `;` or `:`, which would read
/// `.…`; a final `!` or `?` stays.
pub(crate) fn beginning(text: &str) -> Option<String> {
    let text = text.trim_end();
    let chars = text.char_indices().nth(FOLD).map(|(at, _)| at);
    let lines = text
        .match_indices('\n')
        .nth(FOLD_LINES - 1)
        .map(|(at, _)| at);
    let end = chars.into_iter().chain(lines).min()?;
    let kept = &text[..end];
    let cut = match text[end..].starts_with('\n') {
        true => kept,
        false => kept
            .rfind('\n')
            .filter(|at| at * 2 >= kept.len())
            .or_else(|| kept.rfind(char::is_whitespace))
            .map_or(kept, |at| &kept[..at]),
    };

    Some(format!(
        "{}…",
        cut.trim_end().trim_end_matches(['.', ',', ';', ':'])
    ))
}

/// The run that what the user typed, `typed`, starts: each of its words with no blank around it, and the subject as the
/// brief when the brief is empty, as the issue is then what to do, and no title when it is empty. None while the
/// workflow, the repository or the subject is missing.
pub(crate) fn new_run(typed: &NewRun) -> Option<NewRun> {
    let [workflow, repo, subject, brief] =
        [&typed.workflow, &typed.repo, &typed.subject, &typed.brief].map(|typed| typed.trim());

    if [workflow, repo, subject]
        .iter()
        .any(|typed| typed.is_empty())
    {
        return None;
    }

    let title = typed.title.as_deref().map(str::trim);

    Some(NewRun {
        workflow: workflow.to_owned(),
        repo: repo.to_owned(),
        subject: subject.to_owned(),
        title: title.filter(|title| !title.is_empty()).map(str::to_owned),
        brief: match brief {
            "" => subject,
            brief => brief,
        }
        .to_owned(),
        worktree: None,
    })
}

/// Forgets of what the user typed, `typed`, once flow has taken `run`, each word that is still what was sent: what the
/// user typed meanwhile stays.
pub(crate) fn forget_started(typed: &mut NewRun, run: &NewRun) {
    for (field, sent) in [
        (&mut typed.subject, &run.subject),
        (&mut typed.brief, &run.brief),
    ] {
        if field.trim() == sent.as_str() {
            field.clear();
        }
    }

    if typed.title.as_deref().map(str::trim) == run.title.as_deref() {
        typed.title = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{question, run, runs, says, shown, workflow};

    #[test]
    fn a_run_is_in_the_group_of_its_status() {
        let groups: Vec<_> = runs().iter().map(|run| Group::of(&run.status)).collect();

        assert_eq!(
            groups,
            [
                Group::Arrived,
                Group::UnderWay,
                Group::Waits,
                Group::UnderWay,
                Group::Waits,
                Group::Arrived,
            ]
        );
    }

    #[test]
    fn the_groups_keep_their_order_and_the_order_of_their_runs() {
        let names = |runs: &[Run]| runs.iter().map(|run| run.name.clone()).collect::<Vec<_>>();
        let groups: Vec<_> = grouped(&runs(), "", None)
            .into_iter()
            .map(|(group, runs)| (group, names(&runs)))
            .collect();

        assert_eq!(
            groups,
            [
                (Group::Waits, vec!["flow-3".to_owned(), "flow-5".to_owned()]),
                (
                    Group::UnderWay,
                    vec!["flow-2".to_owned(), "flow-4".to_owned()]
                ),
                (
                    Group::Arrived,
                    vec!["flow-1".to_owned(), "api-6".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn the_search_finds_a_run_by_its_name_subject_repo_or_workflow() {
        let login = run("api-6", "fix-login", Status::Stopped);

        for search in ["", "API-6", "Login", "4THLABS/", "review", " login "] {
            assert!(finds(search, &login), "{search:?}");
        }

        assert!(!finds("flow-1", &login));
        assert_eq!(grouped(&runs(), "nothing", None), []);
    }

    /// The names of the runs of `groups`, in their order.
    fn names(groups: &[(Group, Vec<Run>)]) -> Vec<&str> {
        let runs = groups.iter().flat_map(|(_, runs)| runs);

        runs.map(|run| run.name.as_str()).collect()
    }

    #[test]
    fn a_repository_keeps_its_runs_and_the_search_still_filters_them() {
        let runs = runs();

        assert_eq!(names(&grouped(&runs, "", Some("4thlabs/api"))), ["api-6"]);
        assert!(names(&grouped(&runs, "flow-", Some("4thlabs/api"))).is_empty());
        assert_eq!(
            names(&grouped(&runs, "#3", Some("4thlabs/flow"))),
            ["flow-3"]
        );
        assert_eq!(names(&grouped(&runs, "", None)).len(), 6);
        assert!(!holds(&runs, "4thlabs/gone"));
        assert!(holds(&runs, "4thlabs/api"));
    }

    #[test]
    fn a_repository_shows_by_the_last_part_of_its_name_unless_another_ends_the_same() {
        let of = |repo: &str| Run {
            repo: repo.to_owned(),
            ..run("a-1", "#1", Status::Working)
        };
        let runs = [
            of("4thlabs/quoll"),
            of("other/flow"),
            of("4thlabs/flow"),
            of("4thlabs/flow"),
            of("lone"),
        ];
        let shown: Vec<_> = repositories(&runs)
            .into_iter()
            .map(|repo| (repo.name, repo.shown, repo.runs))
            .collect();
        let expected = [
            ("4thlabs/flow", "4thlabs/flow", 2),
            ("lone", "lone", 1),
            ("other/flow", "other/flow", 1),
            ("4thlabs/quoll", "quoll", 1),
        ]
        .map(|(name, shown, runs)| (name.to_owned(), shown.to_owned(), runs));

        assert_eq!(shown, expected);
    }

    #[test]
    fn the_runs_that_wait_are_those_that_ask_or_are_paused() {
        assert_eq!(waiting(&runs()), 2);
        assert_eq!(waiting(&[]), 0);
    }

    #[test]
    fn a_run_is_called_by_its_title_else_by_its_subject() {
        let called: Vec<_> = runs().iter().map(|run| called(run).to_owned()).collect();

        assert_eq!(
            called,
            [
                "#1",
                "The runs as light rows",
                "The workflow as a metro map",
                "#4",
                "#5",
                "fix-login",
            ]
        );
        assert!(finds("METRO", &runs()[2]));
        assert!(!finds("metro", &runs()[0]));
    }

    #[test]
    fn a_row_says_what_its_run_does() {
        let said: Vec<_> = runs().iter().map(doing).collect();

        assert_eq!(
            said,
            [
                "Ended",
                "write, at work",
                "Asks you a question",
                "In the queue",
                "Paused: a limit of the API",
                "Stopped",
            ]
        );
    }

    /// The time of `since` in milliseconds since the epoch, `seconds` later.
    fn after(since: &str, seconds: f64) -> f64 {
        let since: Timestamp = since.parse().expect("a time");

        since.as_millisecond() as f64 + seconds * 1000.0
    }

    #[test]
    fn the_age_of_a_run_is_in_its_largest_whole_unit() {
        let since = "2026-12-23T10:04:05Z";

        for (seconds, said) in [
            (-30.0, "now"),
            (0.0, "now"),
            (59.9, "now"),
            (60.0, "1 min"),
            (22.0 * 60.0 + 59.0, "22 min"),
            (3599.0, "59 min"),
            (3600.0, "1 h"),
            (7.0 * 3600.0 + 1800.0, "7 h"),
            (86_399.0, "23 h"),
            (86_400.0, "1 d"),
            (40.0 * 86_400.0, "40 d"),
        ] {
            assert_eq!(
                age(since, after(since, seconds)).as_deref(),
                Some(said),
                "{seconds} s"
            );
        }
    }

    #[test]
    fn a_time_that_does_not_read_has_no_age() {
        for since in ["", "yesterday", "2026-12-23"] {
            assert_eq!(age(since, 0.0), None, "{since}");
        }
    }

    #[test]
    fn a_run_takes_the_tone_of_what_it_does() {
        let theme = Theme::default();
        let tones: Vec<_> = runs().iter().map(|run| tone(&run.status)(&theme)).collect();

        assert_eq!(
            tones,
            [
                theme.quiet,
                theme.working,
                theme.attention,
                theme.quiet,
                theme.attention,
                theme.quiet,
            ]
        );
    }

    #[test]
    fn a_run_waits_for_the_user_only_once_it_can_be_merged() {
        let theme = Theme::default();
        let ready = Status::Ready {
            link: "https://example.com/1".to_owned(),
        };
        let shown = |status: Status| {
            let run = run("flow-2", "#2", status);

            (
                Group::of(&run.status),
                tone(&run.status)(&theme),
                doing(&run),
            )
        };

        assert_eq!(
            shown(Status::Waiting),
            (
                Group::UnderWay,
                theme.quiet,
                "Waiting for its checks".to_owned()
            )
        );
        assert_eq!(
            shown(ready),
            (
                Group::Waits,
                theme.attention,
                "Ready to be merged: https://example.com/1".to_owned()
            )
        );
    }

    #[test]
    fn the_task_asked_is_lit_only_while_the_run_works() {
        let asked = |status| Run {
            asked: Some("advise".to_owned()),
            ..run("flow-2", "#2", status)
        };

        assert_eq!(lit(&asked(Status::Working)), Some("advise"));
        assert_eq!(lit(&asked(Status::Asking)), None);
        assert_eq!(lit(&run("flow-2", "#2", Status::Working)), None);
    }

    /// The made-up run `flow-2` at `state`, having asked `asked`.
    fn at(state: &str, asked: Option<&str>) -> Run {
        Run {
            state: state.to_owned(),
            asked: asked.map(str::to_owned),
            ..run("flow-2", "#2", Status::Working)
        }
    }

    #[test]
    fn a_workflow_shows_a_run_at_one_of_its_states() {
        assert!(shows(&workflow(), &at("check", None)));
        assert!(!shows(&workflow(), &at("gone", None)));
    }

    #[test]
    fn a_workflow_shows_a_run_that_asked_a_task_that_its_state_may_ask() {
        assert!(shows(&workflow(), &at("write", Some("search"))));
        assert!(!shows(&workflow(), &at("write", Some("gone"))));
        assert!(!shows(&workflow(), &at("check", Some("search"))));
    }

    #[test]
    fn the_counts_of_a_file_leave_out_what_is_0() {
        assert_eq!(counts(184, 0), "+184");
        assert_eq!(counts(3, 1), "+3 \u{2212}1");
        assert_eq!(counts(0, 7), "\u{2212}7");
        assert_eq!(counts(0, 0), "");
    }

    #[test]
    fn the_questions_are_those_of_the_last_report_while_the_run_asks() {
        let points = vec![
            question("Which one?", &["a", "b"]),
            Point::new("finding", [("text", "x".into())]),
            question("Why?", &[]),
        ];
        let mut detail = shown(Status::Asking, points);
        let shown = questions(&detail);
        let asks: Vec<&str> = shown.iter().map(asked).collect();

        assert_eq!(asks, ["Which one?", "Why?"]);

        detail.run.status = Status::Working;
        assert_eq!(questions(&detail), []);
    }

    /// What the user typed to start a run.
    fn typed(workflow: &str, repo: &str, subject: &str, brief: &str) -> NewRun {
        NewRun {
            workflow: workflow.to_owned(),
            repo: repo.to_owned(),
            subject: subject.to_owned(),
            title: None,
            brief: brief.to_owned(),
            worktree: None,
        }
    }

    #[test]
    fn a_run_starts_with_the_words_typed_and_the_subject_as_the_brief_left_empty() {
        assert_eq!(
            new_run(&typed(
                " team ",
                "4thlabs/flow\n",
                " #12 ",
                " Only the UI. "
            )),
            Some(typed("team", "4thlabs/flow", "#12", "Only the UI."))
        );
        assert_eq!(
            new_run(&typed("team", "4thlabs/flow", "#12", "  \n ")),
            Some(typed("team", "4thlabs/flow", "#12", "#12"))
        );
    }

    #[test]
    fn once_a_run_is_started_only_the_words_that_were_sent_go() {
        let sent = typed("team", "4thlabs/flow", "#12", "Only the UI.");
        let mut same = typed("team", "4thlabs/flow", " #12 ", "Only the UI.\n");

        forget_started(&mut same, &sent);
        assert_eq!(same, typed("team", "4thlabs/flow", "", ""));

        // Typed while flow took the run: the new words stay.
        let mut changed = typed("team", "4thlabs/flow", "#13", "Only the UI.");

        forget_started(&mut changed, &sent);
        assert_eq!(changed, typed("team", "4thlabs/flow", "#13", ""));
    }

    #[test]
    fn nothing_starts_without_a_workflow_a_repository_and_a_subject() {
        assert_eq!(new_run(&typed("", "4thlabs/flow", "#12", "")), None);
        assert_eq!(new_run(&typed("team", " ", "#12", "Do it.")), None);
        assert_eq!(new_run(&typed("team", "4thlabs/flow", "", "Do it.")), None);
    }

    #[test]
    fn a_title_is_given_when_it_is_typed_and_goes_once_it_was_sent() {
        let titled = |title: &str| NewRun {
            title: Some(title.to_owned()),
            ..typed("team", "4thlabs/flow", "#12", "#12")
        };

        assert_eq!(new_run(&titled(" The map ")), Some(titled("The map")));
        assert_eq!(
            new_run(&titled("  ")),
            Some(typed("team", "4thlabs/flow", "#12", "#12"))
        );

        let mut same = titled(" The map ");
        let mut changed = titled("The map of a run");

        forget_started(&mut same, &titled("The map"));
        forget_started(&mut changed, &titled("The map"));
        assert_eq!(same.title, None);
        assert_eq!(changed.title.as_deref(), Some("The map of a run"));
    }

    #[test]
    fn the_user_is_you_and_an_agent_is_as_flow_names_it() {
        assert_eq!(who("maintainer"), "You");
        assert_eq!(who("write"), "write");
    }

    #[test]
    fn an_entry_says_its_hour_then_its_day_and_year_when_they_are_not_now() {
        let now = after("2026-12-23T18:00:00Z", 0.0);

        assert_eq!(
            when("2026-12-23T09:04:05Z", now).as_deref(),
            Some("09:04 UTC")
        );
        assert_eq!(
            when("2026-12-22T23:59:00Z", now).as_deref(),
            Some("Dec 22, 23:59 UTC")
        );
        assert_eq!(
            when("2025-03-07T10:00:00Z", now).as_deref(),
            Some("Mar 7 2025, 10:00 UTC")
        );
        assert_eq!(when("yesterday", now), None);
    }

    #[test]
    fn an_entry_says_what_it_is_and_its_text() {
        let mut asked = says(3, "write", "It asks.");

        assert_eq!(said(&asked.what), ("write, done".to_owned(), "It asks."));

        if let What::Report { report, answers } = &mut asked.what {
            report.outcome = Outcome::NeedsDecision;
            *answers = Some("lead".to_owned());
        }

        assert_eq!(
            said(&asked.what).0,
            "write, asks you, to the question of lead"
        );
        assert_eq!(
            said(&says(4, "maintainer", "Go on.").what),
            ("To write".to_owned(), "Go on.")
        );
        assert_eq!(
            said(&What::Lost {
                why: "It had none.".to_owned()
            }),
            ("A conversation was lost".to_owned(), "It had none.")
        );
    }

    #[test]
    fn only_the_summary_of_a_report_is_markdown() {
        assert!(in_markdown(&says(3, "write", "It is **so**.").what));
        assert!(!in_markdown(&says(4, "maintainer", "Which one? a").what));
        assert!(!in_markdown(&What::Lost {
            why: "the agent was cut".to_owned()
        }));
    }

    #[test]
    fn a_short_text_is_not_folded() {
        assert_eq!(beginning("It is so.\n\nAnd so.\n"), None);
        assert_eq!(beginning(&"word ".repeat(120)), None);
    }

    #[test]
    fn a_long_text_is_folded_at_the_end_of_a_line() {
        let lines: Vec<String> = (1..=12).map(|n| format!("Line {n}.")).collect();
        let text = lines.join("\n");

        assert_eq!(
            beginning(&text),
            Some(format!("{}\nLine 8…", lines[..7].join("\n")))
        );

        let long = format!("{}\n{}", "a".repeat(400), "b".repeat(400));

        assert_eq!(beginning(&long), Some(format!("{}…", "a".repeat(400))));
    }

    #[test]
    fn a_short_first_line_is_not_all_that_a_long_text_shows() {
        let folded = beginning(&format!("Summary\n\n{}", "word ".repeat(150))).expect("it is long");

        assert!(folded.starts_with("Summary\n\nword word"), "{folded}");
        assert!(folded.ends_with("word…"), "{folded}");
        assert!(folded.chars().count() > FOLD / 2, "{folded}");

        // Past the half, the end of a line is still the cut.
        let past = "a".repeat(310);

        assert_eq!(
            beginning(&format!("{past}\n{}", "word ".repeat(150))),
            Some(format!("{past}…"))
        );
    }

    #[test]
    fn the_cut_ends_with_no_stop_before_its_mark() {
        let text = |last: &str| {
            format!(
                "{}The end{last}\n{}",
                "Go on.\n".repeat(7),
                "More.\n".repeat(4)
            )
        };

        assert_eq!(
            beginning(&text(".")),
            Some(format!("{}The end…", "Go on.\n".repeat(7)))
        );
        assert_eq!(
            beginning(&text(":")),
            Some(format!("{}The end…", "Go on.\n".repeat(7)))
        );
        assert_eq!(
            beginning(&text("?")),
            Some(format!("{}The end?…", "Go on.\n".repeat(7)))
        );
    }

    #[test]
    fn a_long_line_is_folded_at_the_end_of_a_word() {
        let text = "word ".repeat(200);
        let folded = beginning(&text).expect("it is long");

        assert!(folded.ends_with("word…"), "{folded}");
        assert!(folded.chars().count() <= FOLD + 1, "{folded}");
    }

    #[test]
    fn cleaning_says_what_it_removes() {
        let mut detail = shown(Status::Stopped, Vec::new());

        assert_eq!(
            cleaning(&detail),
            "The run has no worktree left. The run leaves every list, and its journal is kept."
        );

        detail.worktree = Some("/work/flow-3".to_owned());
        assert_eq!(
            cleaning(&detail),
            "The worktree of the run, /work/flow-3, is removed if flow made it, without force: one with changes in no \
             commit stays, and the run with it. The run leaves every list, and its journal is kept."
        );
    }

    #[test]
    fn an_answer_is_the_words_typed_else_the_option_chosen() {
        let asked = [question("Which one?", &["a", "b"])];
        let reply = |chosen: Option<&str>, typed: &str| Reply {
            chosen: chosen.map(str::to_owned),
            typed: typed.to_owned(),
        };

        assert_eq!(
            answer(&asked, &[reply(Some("a"), "")]).as_deref(),
            Some("a")
        );
        assert_eq!(
            answer(&asked, &[reply(Some("a"), " c ")]).as_deref(),
            Some(" c ")
        );
        assert_eq!(
            answer(&asked, &[reply(Some("b"), " \n ")]).as_deref(),
            Some("b")
        );
        assert_eq!(answer(&asked, &[reply(None, "  ")]), None);
        assert_eq!(answer(&asked, &[]), None);
        assert_eq!(answer(&[], &[]), None);
    }

    #[test]
    fn several_questions_are_answered_together_each_under_its_question() {
        let asked = [question("Which one?", &["a", "b"]), question("Why?", &[])];
        let chosen = Reply {
            chosen: Some("a".to_owned()),
            typed: String::new(),
        };
        let typed = Reply {
            chosen: None,
            typed: "Because.".to_owned(),
        };

        assert_eq!(
            answer(&asked, &[chosen.clone(), typed]).as_deref(),
            Some("Which one?\na\n\nWhy?\nBecause.")
        );
        assert_eq!(answer(&asked, &[chosen, Reply::default()]), None);
    }
}
