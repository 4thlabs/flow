//! What flow knows of the tickets, the runs that are not started yet, beyond each run: which are still to sort, what
//! each one waits for, their order, and the runs whose work is merged.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::time::SystemTime;

use flow_api::Place;
use serde::{Deserialize, Serialize};

use crate::run::{Opening, RunError, in_file, replace};

/// What the user changes of a ticket. What is `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketEdit {
    /// What the run works on.
    pub opening: Option<Opening>,
    /// Whether it is to sort: `false` lets it start.
    pub to_sort: Option<bool>,
    /// The names of all the runs whose work must be merged before it starts.
    pub after: Option<Vec<String>>,
    /// Its place in the order.
    pub place: Option<Place>,
}

/// The tickets, by the name of their run. It looks at no run: [`crate::Runs`] gives it names that it knows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tickets {
    /// Those that the user did not let start yet.
    #[serde(default)]
    to_sort: BTreeSet<String>,
    /// What each one waits for. One that waits for nothing has no key.
    #[serde(default)]
    after: BTreeMap<String, Vec<String>>,
    /// The runs whose work is merged. A name stays once its run is cleaned, as a ticket may still name it.
    #[serde(default)]
    merged: BTreeSet<String>,
    /// The runs of the list in the order of the user, started or not, as one that ended may go back to the queue. Empty
    /// until the user moves a ticket, and a run made later is not in it.
    #[serde(default)]
    order: Vec<String>,
    /// How many times they were written since flow started: who read them sees whether they changed since.
    #[serde(skip)]
    writes: u64,
}

impl Tickets {
    /// Those of `file`, or none when it is not there.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or is wrong: what is to sort would else start.
    pub(crate) async fn load(file: &Path) -> Result<Self, RunError> {
        let text = match tokio::fs::read(file).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            text => text.map_err(in_file(file))?,
        };

        serde_json::from_slice(&text).map_err(|error| in_file(file)(error.into()))
    }

    /// Writes them in `file`, and counts it.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub(crate) async fn write(&mut self, file: &Path) -> Result<(), RunError> {
        let text = serde_json::to_vec_pretty(self).map_err(|error| in_file(file)(error.into()))?;

        replace(file, text).await.map_err(in_file(file))?;
        self.writes += 1;
        Ok(())
    }

    /// How many times they were written since flow started.
    pub(crate) fn writes(&self) -> u64 {
        self.writes
    }

    /// Counts on from the writes of `kept`, which it is about to replace: it may be a copy of older ones.
    pub(crate) fn count_from(&mut self, kept: &Self) {
        self.writes = kept.writes;
    }

    /// Takes the new run `name`: a ticket to sort that waits for `after`, or else one that may start. What was kept of an
    /// old run of this name, such as its merge, is not its own.
    ///
    /// # Errors
    ///
    /// As [`Tickets::set_after`].
    pub(crate) fn add(&mut self, name: &str, after: Option<&[String]>) -> Result<(), RunError> {
        self.forget(name);
        self.merged.remove(name);

        match after {
            Some(after) => {
                self.set_to_sort(name, true);
                self.set_after(name, after)
            }
            None => Ok(()),
        }
    }

    /// Has the ticket `name` be to sort, or lets it start.
    pub(crate) fn set_to_sort(&mut self, name: &str, to_sort: bool) {
        match to_sort {
            true => self.to_sort.insert(name.to_owned()),
            false => self.to_sort.remove(name),
        };
    }

    /// Has the ticket `name` wait for the runs `after`, each one named once, in place of those before.
    ///
    /// # Errors
    ///
    /// When it would wait for itself, alone or through others. Nothing changes then.
    pub(crate) fn set_after(&mut self, name: &str, after: &[String]) -> Result<(), RunError> {
        let mut once: Vec<String> = Vec::new();

        for other in after {
            if !once.contains(other) {
                once.push(other.clone());
            }
        }

        if let Some(way) = self.way(&once, name) {
            return Err(RunError::NotNow(format!(
                "{name} waits for {}",
                way.join(", which waits for ")
            )));
        }

        match once.is_empty() {
            true => self.after.remove(name),
            false => self.after.insert(name.to_owned(), once),
        };
        Ok(())
    }

    /// The names from one of `from` to `to`, each waiting for the next one, when there is such a way. What is merged is
    /// waited for no more.
    fn way(&self, from: &[String], to: &str) -> Option<Vec<String>> {
        let mut seen = BTreeSet::new();
        let mut ways: Vec<Vec<String>> = self
            .unmerged(from)
            .into_iter()
            .map(|name| vec![name])
            .collect();

        while let Some(way) = ways.pop() {
            let last = way.last().expect("a way has a name at least");

            if last == to {
                return Some(way);
            }

            if !seen.insert(last.clone()) {
                continue;
            }

            for next in self.waits_for(last) {
                let mut longer = way.clone();

                longer.push(next);
                ways.push(longer);
            }
        }

        None
    }

    /// Whether `name` is still to sort.
    pub(crate) fn is_to_sort(&self, name: &str) -> bool {
        self.to_sort.contains(name)
    }

    /// The runs that `name` comes after, merged or not.
    pub(crate) fn after(&self, name: &str) -> &[String] {
        self.after.get(name).map_or(&[], Vec::as_slice)
    }

    /// The runs that `name` comes after and whose work is not merged yet.
    pub(crate) fn waits_for(&self, name: &str) -> Vec<String> {
        self.unmerged(self.after(name))
    }

    fn unmerged(&self, names: &[String]) -> Vec<String> {
        let unmerged = names.iter().filter(|name| !self.merged.contains(*name));

        unmerged.cloned().collect()
    }

    /// Whether `name` may start: it is not to sort, and waits for nothing. So may a run that they do not name.
    pub(crate) fn is_free(&self, name: &str) -> bool {
        !self.is_to_sort(name) && self.waits_for(name).is_empty()
    }

    /// What sorts the run `name`, put in the queue at `queued`, among the others: those that the user ordered go first, in
    /// that order, then the oldest.
    pub(crate) fn rank(&self, name: &str, queued: SystemTime) -> (usize, SystemTime) {
        let ordered = self.order.iter().position(|ordered| ordered == name);

        (ordered.unwrap_or(usize::MAX), queued)
    }

    /// Puts the ticket `name` at `place` among `runs`, every run of the list in its order of now: the others keep it.
    pub(crate) fn put(&mut self, name: &str, place: &Place, mut runs: Vec<String>) {
        runs.retain(|run| run != name);

        let at = match place {
            Place::Before(other) => runs.iter().position(|run| run == other),
            Place::Last => None,
        };

        runs.insert(at.unwrap_or(runs.len()), name.to_owned());
        self.order = runs;
    }

    /// Keeps that the work of the run `name` is merged. Gives the names that become free by it.
    pub(crate) fn merge(&mut self, name: &str) -> Vec<String> {
        let held = self.after.keys().filter(|name| !self.is_free(name));
        let held: Vec<String> = held.cloned().collect();

        self.merged.insert(name.to_owned());
        held.into_iter().filter(|name| self.is_free(name)).collect()
    }

    /// Whether the work of the run `name` is merged.
    pub(crate) fn is_merged(&self, name: &str) -> bool {
        self.merged.contains(name)
    }

    /// Takes back that the work of the run `name` is merged: what comes after it waits again.
    pub(crate) fn unmerge(&mut self, name: &str) {
        self.merged.remove(name);
    }

    /// Forgets the ticket `name`. What waits for it still does, and its work stays merged when it is.
    pub(crate) fn forget(&mut self, name: &str) {
        self.to_sort.remove(name);
        self.after.remove(name);
        self.order.retain(|ordered| ordered != name);
    }

    /// Forgets each ticket that `is_there` does not find.
    pub(crate) fn forget_gone(&mut self, is_there: impl Fn(&str) -> bool) {
        self.to_sort.retain(|name| is_there(name));
        self.after.retain(|name, _| is_there(name));
        self.order.retain(|name| is_there(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tickets that the user let start, each with what it waits for.
    fn sorted(after: &[(&str, &[&str])]) -> Tickets {
        let mut tickets = Tickets::default();

        for (name, after) in after {
            tickets
                .set_after(name, &names(after))
                .expect("there is no cycle");
        }

        tickets
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn a_ticket_is_added_to_sort() {
        let mut tickets = Tickets::default();

        tickets
            .add("b", Some(&names(&["a", "a"])))
            .expect("it is added");
        assert!(tickets.is_to_sort("b"));
        assert_eq!(tickets.after("b"), ["a"], "each name once");

        // What it waits for is merged, and it still is to sort.
        assert_eq!(tickets.merge("a"), Vec::<String>::new());
        assert_eq!(tickets.waits_for("b"), Vec::<String>::new());
        assert!(!tickets.is_free("b"));
        assert!(tickets.is_free("a"), "a run that they do not name");
    }

    #[test]
    fn a_ticket_is_free_once_all_that_it_waits_for_is_merged() {
        let mut tickets = sorted(&[("c", &["a", "b"]), ("d", &["a"]), ("e", &["c"])]);

        assert_eq!(tickets.merge("a"), ["d"]);
        assert_eq!(tickets.waits_for("c"), ["b"]);
        assert_eq!(tickets.after("c"), ["a", "b"]);
        assert_eq!(tickets.merge("a"), Vec::<String>::new(), "said twice");
        assert_eq!(tickets.merge("b"), ["c"]);
        assert!(!tickets.is_free("e"));
    }

    #[test]
    fn a_ticket_waits_again_for_what_is_merged_no_more() {
        let mut tickets = sorted(&[("b", &["a"])]);

        tickets.merge("a");
        tickets.unmerge("a");
        assert_eq!(tickets.waits_for("b"), ["a"]);

        // Nor is a new run of its name merged.
        for after in [None, Some(&[][..])] {
            tickets.merge("a");
            tickets.add("a", after).expect("it is added");
            assert!(!tickets.is_merged("a"));
            assert_eq!(tickets.is_to_sort("a"), after.is_some());
            assert_eq!(tickets.waits_for("b"), ["a"]);
        }
    }

    #[test]
    fn a_cycle_is_refused_with_its_names() {
        let mut tickets = sorted(&[("a", &["b"]), ("b", &["x", "c"])]);
        let before = tickets.clone();

        for (name, after, why) in [
            ("a", "a", "a waits for a"),
            ("b", "a", "b waits for a, which waits for b"),
            (
                "c",
                "a",
                "c waits for a, which waits for b, which waits for c",
            ),
        ] {
            let error = tickets
                .set_after(name, &names(&["y", after]))
                .expect_err("it is a cycle");

            assert_eq!(error.to_string(), why);
            assert_eq!(tickets, before);
        }

        // What is merged is waited for no more.
        tickets.merge("b");
        tickets.set_after("c", &names(&["a"])).expect("no cycle");
    }

    /// Two ways to one ticket are no cycle.
    #[test]
    fn two_tickets_may_wait_for_the_same_one() {
        let tickets = sorted(&[("b", &["a"]), ("c", &["a"]), ("d", &["b", "c"])]);

        assert_eq!(tickets.waits_for("d"), ["b", "c"]);
    }

    #[test]
    fn what_waits_for_a_forgotten_ticket_still_does() {
        let mut tickets = sorted(&[("b", &["a"]), ("c", &["b"])]);

        tickets.merge("a");
        tickets.forget("b");
        tickets.forget("a");
        assert_eq!(tickets.waits_for("c"), ["b"]);
        assert!(tickets.after("b").is_empty());

        // The work of `a` stays merged.
        tickets.set_after("d", &names(&["a"])).expect("no cycle");
        assert!(tickets.is_free("d"));

        tickets.forget_gone(|name| name == "d");
        assert!(tickets.is_free("c"));
        assert_eq!(tickets.after("d"), ["a"]);
    }

    #[test]
    fn the_order_of_the_user_goes_before_the_age() {
        let queued = |age: u64| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(age);
        let order = |tickets: &Tickets| {
            let mut runs = [("a", 1), ("b", 2), ("c", 3), ("d", 4)];

            runs.sort_by_key(|(name, age)| tickets.rank(name, queued(*age)));
            runs.map(|(name, _)| name)
        };
        let mut tickets = Tickets::default();

        assert_eq!(order(&tickets), ["a", "b", "c", "d"]);

        // `d` is made after the move.
        tickets.put("c", &Place::Before("a".to_owned()), names(&["a", "b", "c"]));
        assert_eq!(order(&tickets), ["c", "a", "b", "d"]);
        tickets.put("c", &Place::Last, names(&["c", "a", "b", "d"]));
        assert_eq!(order(&tickets), ["a", "b", "d", "c"]);

        tickets.forget("b");
        tickets.forget_gone(|name| name != "a");
        assert_eq!(tickets.order, ["d", "c"]);
    }

    #[tokio::test]
    async fn they_are_read_as_they_were_written() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("tickets.json");
        let mut tickets = Tickets::load(&file).await.expect("there are none");

        assert_eq!(tickets, Tickets::default());
        tickets.add("b", Some(&names(&["a"]))).expect("it is added");
        tickets.merge("x");
        tickets.write(&file).await.expect("it writes");
        assert_eq!(tickets.writes(), 1);

        let read = Tickets::load(&file).await.expect("it reads");

        assert_eq!(read.writes(), 0, "the count is not in the file");
        assert_eq!(Tickets { writes: 1, ..read }, tickets);

        let mut older = Tickets::default();

        older.count_from(&tickets);
        older.write(&file).await.expect("it writes");
        assert_eq!(older.writes(), 2, "who read the ones before sees it");

        std::fs::write(&file, "{").expect("it writes");

        let error = Tickets::load(&file).await.expect_err("it is wrong");

        assert!(error.to_string().contains("tickets.json"), "{error}");
    }
}
