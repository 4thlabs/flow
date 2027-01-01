//! What the shell and the pages share: the search, the card of a run and the map of a workflow.

mod card;
mod map;
mod search;

pub(crate) use card::card;
pub(crate) use map::map;
pub(crate) use search::search;
