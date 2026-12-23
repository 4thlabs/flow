//! `flow test`: the cases of a workflow, then its random runs, as the tests of the repository go through them, for who
//! has the binary and not the sources.

use std::error::Error;
use std::fmt;
use std::path::Path;

use flow_core::workflow::{LoadError, Loaded};
use flow_test::{Cases, Seeds, simulate};

/// Why the tests of a workflow fail.
#[derive(Debug)]
pub enum TestError {
    /// The workflow cannot be read: its files have problems. It says them, with no text of its own.
    Load(LoadError),
    /// Cases are wrong, or the simulation fails.
    Failed {
        /// The cases that are wrong.
        cases: usize,
        /// The failures of `cases.toml` and of the simulation.
        failures: usize,
    },
}

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(error) => error.fmt(f),
            Self::Failed { cases, failures } => {
                let plural = |n: &usize| if *n == 1 { "" } else { "s" };

                write!(
                    f,
                    "{cases} wrong case{} and {failures} failure{}",
                    plural(cases),
                    plural(failures)
                )
            }
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            // Its text is the one of the problems, as they are what the maintainer must mend.
            Self::Load(error) => error.source(),
            Self::Failed { .. } => None,
        }
    }
}

/// Tests the workflow of `folder`, named by the last part of its path: each case of its `cases.toml`, then the runs of
/// `seeds`, even when cases are wrong. It prints each case that is wrong, the summary of the runs and each failure,
/// with its place and its seed. A `cases.toml` that cannot be read stops it: without its `stuck` and its `most`, the
/// runs would fail for nothing. It blocks, on several cores.
///
/// # Errors
///
/// When the workflow or its `cases.toml` cannot be read, or anything is wrong or fails.
pub fn test(folder: &Path, seeds: Seeds) -> Result<(), TestError> {
    let loaded = Loaded::open(folder).map_err(TestError::Load)?;
    let name = name_of(folder);
    let cases = match Cases::open(folder) {
        Ok(cases) => cases,
        Err(failure) => {
            println!("{failure}");
            return Err(TestError::Failed {
                cases: 0,
                failures: 1,
            });
        }
    };
    let wrong = cases.wrong(&name, &loaded.workflow);

    for wrong in &wrong {
        println!("{wrong}");
    }

    let failed = match simulate(&name, &loaded, &cases, seeds) {
        Ok(summary) => {
            println!("{summary}");
            summary.never_taken().into_iter().collect()
        }
        Err(failed) => failed,
    };

    for failure in &failed {
        println!("{failure}");
    }

    if wrong.is_empty() && failed.is_empty() {
        return Ok(());
    }

    Err(TestError::Failed {
        cases: wrong.len(),
        failures: failed.len(),
    })
}

/// The name of the workflow of `folder`: the last part of its path, even when the path is `.` or ends with `..`.
fn name_of(folder: &Path) -> String {
    let canonical = folder.canonicalize().ok();
    let name = folder
        .file_name()
        .or_else(|| canonical.as_deref()?.file_name());

    name.map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
