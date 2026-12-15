//! What the maintainer must know of a run.

use std::fmt;

use flow_api::{Point, Report, Status};

/// A run that asks, is paused, or has ended.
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
}

impl News {
    /// What can be done about it, with the tools of flow.
    fn todo(&self) -> &'static str {
        match self.status {
            Status::Asking => "Give their answer with `runs_say`, in their own words.",
            Status::Paused { .. } => {
                "`runs_say` gives their words to its agent, when it is still there, `runs_restart` starts its task again, and `runs_stop` stops the run."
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
                    if let Point::Question {
                        text,
                        options,
                        detail,
                    } = point
                    {
                        writeln!(f, "{text}")?;

                        for option in options {
                            writeln!(f, "- {option}")?;
                        }

                        writeln!(f, "{}", detail.as_deref().unwrap_or_default())?;
                    }
                }
            }
            status => {
                let verb = if *status == Status::Ended {
                    "has"
                } else {
                    "is"
                };

                writeln!(f, "{run} ({subject}) {verb} {status}.\n")?;

                if let Some(report) = report {
                    writeln!(f, "Its last report: {}\n", report.summary)?;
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
