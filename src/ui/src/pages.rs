//! The panes of the UI, one file each: the side bar, the list of the runs, the open run, the page that starts a
//! run, the pages of the workflows and of the settings, and the page that asks for the token.

mod list;
mod run;
mod settings;
mod side;
mod start;
mod token;
mod workflows;

pub(crate) use list::list;
pub(crate) use run::{Place, asking, run, stuck};
#[cfg(test)]
pub(crate) use run::{Pressed, changes, findings};
pub(crate) use settings::settings;
pub(crate) use side::{Section, side};
pub(crate) use start::{Draft, form, start};
pub(crate) use token::token;
pub(crate) use workflows::workflows;
