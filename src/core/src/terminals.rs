//! The terminals that the user opened, each with their shell. They end with flow, which writes nothing of them.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use flow_api::{NewTerminal, StartIn, TerminalSize};
use uuid::Uuid;

use crate::forge::Forge;
use crate::runner::Host;
use crate::runs::Runs;
use crate::source_control::SourceControl;
use crate::terminal::{Program, Terminal, TerminalError};
use crate::{git, orca};

/// The shell of a user whose environment names none.
const SHELL: &str = "/bin/sh";

/// Why a terminal is not opened.
#[derive(Debug)]
pub enum TerminalsError {
    /// No run has this name.
    NoRun(String),
    /// The run has no worktree yet, or no longer.
    NoWorktree(String),
    /// The worktree of the run is no longer a folder.
    Gone(PathBuf),
    /// The path is not the absolute one of a folder.
    NoFolder(PathBuf),
    /// flow stops, and closes its terminals.
    Stops,
    /// The shell did not start.
    Terminal(TerminalError),
}

impl fmt::Display for TerminalsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRun(run) => write!(f, "flow has no run {run:?}"),
            Self::NoWorktree(run) => write!(f, "the run {run} has no worktree"),
            Self::Gone(worktree) => write!(f, "the worktree {} is gone", worktree.display()),
            Self::NoFolder(path) => write!(
                f,
                "{:?} is not the absolute path of a folder",
                path.display().to_string()
            ),
            Self::Stops => f.write_str("flow stops: it opens no terminal"),
            Self::Terminal(error) => error.fmt(f),
        }
    }
}

impl Error for TerminalsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Terminal(error) => error.source(),
            _ => None,
        }
    }
}

/// The terminals of the user, in the order in which they were opened. One whose program ended stays until it is closed.
#[derive(Debug)]
pub struct Terminals {
    /// The names of the variables of flow's environment that no shell gets.
    without: Vec<OsString>,
    list: Mutex<List>,
}

#[derive(Debug, Default)]
struct List {
    opened: Vec<Opened>,
    /// Whether flow stops: no terminal opens any more.
    is_over: bool,
}

#[derive(Debug)]
struct Opened {
    id: String,
    folder: PathBuf,
    run: Option<String>,
    size: TerminalSize,
    terminal: Arc<Terminal>,
}

impl Opened {
    fn view(&self) -> flow_api::Terminal {
        flow_api::Terminal {
            id: self.id.clone(),
            folder: self.folder.display().to_string(),
            run: self.run.clone(),
            size: self.size,
            printed: self.terminal.printed(),
            end: self.terminal.end(),
        }
    }
}

impl Terminals {
    /// No terminal yet. The shells get the environment of flow without the variables of these names, such as those that
    /// hold a token, and without those that tie a program to the terminal of Orca or to the repository where flow was
    /// started: a command would act there, and not in the folder of its shell.
    pub fn new(mut without: Vec<OsString>) -> Self {
        let caller = orca::CALLER.iter().chain(&git::CALLER);

        without.extend(caller.map(Into::into));

        Self {
            without,
            list: Mutex::default(),
        }
    }

    /// Opens a terminal with the program of `SHELL` in it, in the worktree of a run of `runs` or in a folder.
    ///
    /// # Errors
    ///
    /// When the run is not there or has no worktree, the folder is none, flow stops, or the shell does not start.
    pub async fn open<H: Host, S: SourceControl, F: Forge>(
        &self,
        new: NewTerminal,
        runs: &Runs<H, S, F>,
    ) -> Result<flow_api::Terminal, TerminalsError> {
        let (run, folder) = match new.start_in {
            StartIn::Run(run) => {
                let Some(detail) = runs.detail(&run) else {
                    return Err(TerminalsError::NoRun(run));
                };
                let Some(worktree) = detail.worktree else {
                    return Err(TerminalsError::NoWorktree(run));
                };

                (Some(run), PathBuf::from(worktree))
            }
            StartIn::Folder(folder) => (None, PathBuf::from(folder)),
        };
        let found = tokio::fs::metadata(&folder).await;

        if !folder.is_absolute() || !found.is_ok_and(|found| found.is_dir()) {
            return Err(match run {
                Some(_) => TerminalsError::Gone(folder),
                None => TerminalsError::NoFolder(folder),
            });
        }

        let shell = std::env::var_os("SHELL").filter(|shell| !shell.is_empty());
        let program = Program {
            name: shell.unwrap_or_else(|| SHELL.into()),
            arguments: Vec::new(),
            folder: folder.clone(),
            without: self.without.clone(),
        };
        // Held while the shell starts: once flow closes its terminals, no other one opens.
        let mut list = self.list();

        if list.is_over {
            return Err(TerminalsError::Stops);
        }

        let terminal = Terminal::open(program, new.size).map_err(TerminalsError::Terminal)?;
        let opened = Opened {
            id: Uuid::new_v4().to_string(),
            folder,
            run,
            size: new.size,
            terminal: Arc::new(terminal),
        };
        let view = opened.view();

        list.opened.push(opened);
        Ok(view)
    }

    /// Every terminal, in the order in which they were opened.
    pub fn views(&self) -> Vec<flow_api::Terminal> {
        self.list().opened.iter().map(Opened::view).collect()
    }

    /// The terminal `id`, `None` when it is not in the list.
    pub fn get(&self, id: &str) -> Option<Arc<Terminal>> {
        let list = self.list();
        let opened = list.opened.iter().find(|opened| opened.id == id)?;

        Some(Arc::clone(&opened.terminal))
    }

    /// Changes the size of the terminal `id`, `None` when it is not in the list.
    pub fn resize(&self, id: &str, size: TerminalSize) -> Option<()> {
        let mut list = self.list();
        let opened = list.opened.iter_mut().find(|opened| opened.id == id)?;

        opened.size = size;
        opened.terminal.resize(size);
        Some(())
    }

    /// Closes the terminal `id`, as [`Terminal::close`] does, then takes it out of the list. `None` when it is not there.
    pub async fn close(&self, id: &str) -> Option<()> {
        self.get(id)?.close().await;
        self.list().opened.retain(|opened| opened.id != id);
        Some(())
    }

    /// Closes every terminal, all at once, and opens no other: flow can then stop.
    pub async fn close_all(&self) {
        let terminals: Vec<Arc<Terminal>> = {
            let mut list = self.list();

            list.is_over = true;
            list.opened
                .iter()
                .map(|opened| Arc::clone(&opened.terminal))
                .collect()
        };

        // Each is asked before any is waited for.
        for terminal in &terminals {
            terminal.hang_up();
        }

        for terminal in &terminals {
            terminal.close().await;
        }
    }

    fn list(&self) -> MutexGuard<'_, List> {
        // A terminal enters it and leaves it whole, whatever panicked.
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
