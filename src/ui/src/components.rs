//! What the shell and the pages share: the search, the refusals of flow, a region that folds, and the map of a
//! workflow.

mod folded;
mod map;
mod refusals;
mod search;

pub(crate) use folded::folded;
pub(crate) use map::map;
pub(crate) use refusals::{refusals, refused};
pub(crate) use search::search;
