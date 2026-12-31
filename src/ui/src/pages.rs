//! The panes of the UI, one file each: the list of the runs, and the open run.

mod list;
mod run;

pub(crate) use list::list;
pub(crate) use run::run;
