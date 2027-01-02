//! What the shell and the pages share: the search, the workflows that flow lists, the refusals of flow, what is asked
//! once more before an action, a region that folds, the map of a workflow, and the state of the stream.

mod confirm;
mod folded;
mod listed;
mod map;
mod refusals;
mod search;
mod stream;

pub(crate) use confirm::{Asked, Words, confirm};
pub(crate) use folded::{Opened, folded};
pub(crate) use listed::listed;
pub(crate) use map::{Viewed, map};
pub(crate) use refusals::{refusals, refused};
pub(crate) use search::search;
pub(crate) use stream::stream;
