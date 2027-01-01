//! What the maintainer must know of a run.

use std::fmt;
use std::path::PathBuf;

use flow_api::{Report, Status};

use crate::workflow::QUESTION;

/// A run that asks, is paused, is ready to be merged, or has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// The name of the run.
    pub run: String,
    /// What it works on, such as `4thlabs/flow #12`.
    pub subject: String,
    /// What it does.
    pub status: Status,
    /// The last report of its agents.
    pub last_report: Option<Report>,
    /// Its worktree, of flow or of the maintainer, while the run has one.
    pub worktree: Option<PathBuf>,
}

impl News {
    /// What can be done about it, with the tools of flow.
    fn todo(&self) -> &'static str {
        match self.status {
            Status::Asking => "Give their answer with `runs_say`, in their own words.",
            Status::Paused { .. } => {
                "`runs_say` gives their words to its agent, when it is still there, `runs_restart` starts its task again, or sends the run to another state with their words, and `runs_stop` stops the run. It keeps its place until then, and the queue waits for it."
            }
            Status::Ready { .. } => {
                "The merge is theirs: flow sees it on its own, and the run goes on. `runs_restart` with a state of its workflow sends the run back instead, with their words, and `runs_stop` stops it."
            }
            Status::Ended => {
                "Once they looked at its work, `runs_restart` with a state of its workflow sends it on, with their words, in its worktree, so in its pull request. Once they are done with it, `runs_clean` removes the worktree that flow made, and the run: it waits for them until then."
            }
            _ => "There is nothing to do.",
        }
    }
}

/// The text for the session of the maintainer, which an agent reads first.
impl fmt::Display for News {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { run, subject, .. } = self;
        let report = self.last_report.as_ref();

        match &self.status {
            Status::Asking => {
                writeln!(f, "{run} ({subject}) asks:\n")?;

                for point in report.iter().flat_map(|report| &report.points) {
                    if point.kind == QUESTION {
                        writeln!(f, "{}", point.text("text").unwrap_or_default())?;

                        for option in point.texts("options") {
                            writeln!(f, "- {option}")?;
                        }

                        writeln!(f, "{}", point.text("detail").unwrap_or_default())?;
                    }
                }
            }
            status => {
                let verb = if *status == Status::Ended {
                    "has"
                } else {
                    "is"
                };

                // A link ends at a blank: a period would be a part of it.
                let end = match status {
                    Status::Ready { .. } => "",
                    _ => ".",
                };

                writeln!(f, "{run} ({subject}) {verb} {status}{end}\n")?;

                if let Some(report) = report {
                    writeln!(f, "Its last report: {}\n", report.summary)?;
                }

                if let (Status::Ended, Some(worktree)) = (status, &self.worktree) {
                    writeln!(f, "Its worktree: {}\n", worktree.display())?;
                }
            }
        }

        write!(
            f,
            "---\nFrom flow, for the maintainer. Show them all that is above, and do not answer in their place. {} \
             This message waits for no reply.",
            self.todo()
        )
    }
}
