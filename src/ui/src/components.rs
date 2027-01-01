//! What the shell and the pages share: the search, the places taken, the line of the stream, the card of a run and the
//! map of a workflow.

mod card;
mod map;
mod places;
mod search;
mod stream;

pub(crate) use card::card;
pub(crate) use map::map;
pub(crate) use places::places;
pub(crate) use search::search;
pub(crate) use stream::stream;
