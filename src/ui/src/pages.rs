//! The panes of the UI, one file each: the side bar, the list of the runs, the open run, the page of the workflows,
//! and the page that asks for the token.

mod list;
mod run;
mod side;
mod token;
mod workflows;

pub(crate) use list::list;
pub(crate) use run::run;
pub(crate) use side::{Section, side};
pub(crate) use token::token;
pub(crate) use workflows::workflows;
