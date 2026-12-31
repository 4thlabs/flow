//! The rules of the UI on the runs as flow gives them, with no view: their groups, the search, the places they take,
//! and what a card says a run does.

use flow_api::{Run, Status};

/// The three groups of runs, in the order they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    /// A run that waits for the maintainer.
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
            Status::Asking | Status::Paused { .. } => Self::Waits,
            Status::Queued | Status::Working => Self::UnderWay,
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

/// The runs that `search` finds, in their groups, in the order of the groups, then in the order given. A group with no
/// run is left out.
pub(crate) fn grouped(runs: &[Run], search: &str) -> Vec<(Group, Vec<Run>)> {
    let found: Vec<&Run> = runs.iter().filter(|run| finds(search, run)).collect();

    Group::ALL
        .into_iter()
        .map(|group| {
            let runs = found.iter().filter(|run| Group::of(&run.status) == group);

            (group, runs.map(|run| (*run).clone()).collect::<Vec<_>>())
        })
        .filter(|(_, runs)| !runs.is_empty())
        .collect()
}

/// Whether `search` finds `run`: in its name, its subject, its repository or its workflow, case ignored. An empty
/// search finds every run.
fn finds(search: &str, run: &Run) -> bool {
    let search = search.trim().to_lowercase();

    [&run.name, &run.subject, &run.repo, &run.workflow]
        .iter()
        .any(|field| field.to_lowercase().contains(&search))
}

/// How many of `runs` take a place.
pub(crate) fn taken(runs: &[Run]) -> u32 {
    let taking = runs.iter().filter(|run| run.status.takes_place()).count();

    u32::try_from(taking).unwrap_or(u32::MAX)
}

/// What the card of `run` says it does.
pub(crate) fn doing(run: &Run) -> String {
    match &run.status {
        Status::Asking => "Asks you a question".to_owned(),
        Status::Paused { why } => format!("Paused: {why}"),
        Status::Working => format!("{}, at work", run.state),
        Status::Queued => "In the queue".to_owned(),
        Status::Ended => "Ended".to_owned(),
        Status::Stopped => "Stopped".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{run, runs};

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
        let groups: Vec<_> = grouped(&runs(), "")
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
        assert_eq!(grouped(&runs(), "nothing"), []);
    }

    #[test]
    fn a_card_says_what_its_run_does() {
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
}
