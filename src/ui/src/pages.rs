//! The panes of the UI, one file each: the list of the runs, the open run, and the page that asks for the token.

mod list;
mod run;
mod token;

pub(crate) use list::list;
pub(crate) use run::run;
pub(crate) use token::token;
