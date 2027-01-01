//! What the user does about a thing of a run, such as an answer half given: kept for each thing, apart from the part
//! that shows it and from what the store holds of the run open, which go as the user looks at something else.

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;

/// What is kept of each thing, `V` for its key `K`. It lives as long as what makes it, such as the shell: nothing is
/// forgotten before, as it is a few words for each run opened.
#[derive(Debug, Clone)]
pub(crate) struct Kept<K, V> {
    owner: Owner,
    known: Rc<RefCell<Vec<(K, V)>>>,
}

impl<K: PartialEq, V: Clone> Kept<K, V> {
    /// Nothing yet, kept under the owner of what runs now.
    pub(crate) fn here() -> Self {
        Self {
            owner: Owner::current(),
            known: Rc::default(),
        }
    }

    /// What is kept for `key`, which `make` makes the first time. Its signals are of the owner, not of the computation
    /// that asks, which would take them with it as it runs again.
    pub(crate) fn of(&self, key: K, make: impl FnOnce() -> V) -> V {
        let mut known = self.known.borrow_mut();

        if let Some((_, kept)) = known.iter().find(|(of, _)| *of == key) {
            return kept.clone();
        }

        let made = self.owner.run(make);

        known.push((key, made.clone()));
        made
    }
}
