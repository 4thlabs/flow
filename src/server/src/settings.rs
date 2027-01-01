//! The settings of flow, from its file.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use flow_api::Theme;
use quoll::server;
use serde::Deserialize;
use url::Url;

use crate::TokenHash;

/// What the file of the settings holds. A relative path starts from the folder of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where flow listens, on this machine only.
    pub listen: SocketAddr,
    /// The folder of the workflows.
    pub workflows: PathBuf,
    /// The folder where the runs are kept.
    pub runs: PathBuf,
    /// How many runs work at once, until the maintainer wants another number.
    pub parallel: u32,
    /// The language of the maintainer.
    pub language: String,
    /// The program of Orca: its path, or its name in the `PATH`.
    pub orca: PathBuf,
    /// The folder of the page that the build of `web/` writes, `web/dist`, which flow serves. Left out, it serves none.
    #[serde(default)]
    pub page: Option<PathBuf>,
    /// The SHA-256 of the token of flow, in hex, as `flow token` gives it. Left out, every route of the runs refuses.
    #[serde(default)]
    pub token_hash: Option<TokenHash>,
    /// A second address, which serves the routes of the UI alone, and the page. Left out, flow opens none.
    #[serde(default)]
    pub ui: Option<UiSettings>,
    /// The origins of the pages of other origins that may call the routes of the UI at `listen`, such as the one of the
    /// page of a server of development, `http://127.0.0.1:8790`: written as a browser sends them, with no pattern. Left
    /// out, none. The tools still refuse every page.
    #[serde(default)]
    pub origins: Vec<String>,
    /// The file of a theme, such as `theme.toml`, whose colours the window and the page take in the place of flow's.
    #[serde(default, rename = "theme")]
    theme_file: Option<PathBuf>,
    /// The theme of the file `theme`, or flow's when it is left out.
    #[serde(skip)]
    pub theme: Theme,
    /// The runner of the agents of new runs, and what the process runner needs. Left out, Orca runs them.
    #[serde(default)]
    pub runner: RunnerSettings,
}

/// The table `[runner]`: which runner starts the agents of a new run, and where the process runner makes its
/// worktrees. A run goes on with the runner that started it, whatever this says since.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerSettings {
    /// The runner of new runs.
    #[serde(default)]
    pub kind: RunnerKind,
    /// The folder where the process runner makes the worktrees. Needed with `kind = "process"`.
    #[serde(default)]
    pub worktrees: Option<PathBuf>,
    /// Each repository of the process runner, by its name on the forge, such as `4thlabs/flow`, at its path on this
    /// machine.
    #[serde(default)]
    pub repos: BTreeMap<String, PathBuf>,
}

/// A runner of the agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunnerKind {
    /// Orca, which runs each agent in a terminal of its own.
    #[default]
    Orca,
    /// flow itself, which runs each agent as a process of its own, with no terminal.
    Process,
}

impl RunnerKind {
    /// Its name, which each run keeps in its file: it never changes.
    pub fn name(self) -> &'static str {
        match self {
            Self::Orca => "orca",
            Self::Process => "process",
        }
    }
}

/// Why the settings cannot be used, with their file.
#[derive(Debug)]
pub struct SettingsError(String);

impl Settings {
    /// Reads the settings in `file`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, is wrong, has flow listen to other machines, names a page with no `index.html`, an
    /// origin that is no origin, or a theme that cannot be read or is wrong, or has a `[ui]` that is wrong: each problem
    /// is told, with its place.
    pub fn read(file: &Path) -> Result<Self, SettingsError> {
        let wrong = |why: String| SettingsError(format!("{}: {why}", file.display()));
        let text = std::fs::read_to_string(file).map_err(|error| wrong(error.to_string()))?;
        let mut settings: Self = toml::from_str(&text).map_err(|error| wrong(error.to_string()))?;
        let folder = file.parent().unwrap_or(Path::new(""));
        let mut problems = Vec::new();

        // Who reaches flow can have an agent run any command: it asks for no password.
        if !settings.listen.ip().is_loopback() {
            problems.push(
                "other machines could reach flow: `listen` takes 127.0.0.1 or [::1]".to_owned(),
            );
        }

        settings.workflows = folder.join(settings.workflows);
        settings.runs = folder.join(settings.runs);
        settings.page = settings.page.map(|page| folder.join(page));

        // Checked before flow opens its runs, rather than once it serves.
        if let Some(page) = &settings.page {
            let index = page.join("index.html");

            if !index.is_file() {
                problems.push(format!(
                    "`page` has no {}: build the page as docs/web.md says, or leave `page` out",
                    index.display()
                ));
            }
        }

        problems.extend(
            settings
                .origins
                .iter()
                .filter_map(|origin| wrong_origin(origin)),
        );

        if let Some(file) = &settings.theme_file {
            match theme(&folder.join(file)) {
                Ok(theme) => settings.theme = theme,
                Err(found) => problems.extend(found),
            }
        }

        if let Some(ui) = &mut settings.ui {
            problems.extend(ui.check(settings.listen, settings.token_hash.is_some()));
        }

        // A name alone is looked for in the `PATH`.
        if settings.orca.components().count() > 1 {
            settings.orca = folder.join(settings.orca);
        }

        problems.extend(settings.runner.check(folder));

        if problems.is_empty() {
            return Ok(settings);
        }

        let lines: Vec<String> = problems
            .iter()
            .map(|why| format!("{}: {why}", file.display()))
            .collect();

        Err(SettingsError(lines.join("\n")))
    }
}

/// What is wrong with `origin`, an entry of `origins`, if anything. The guard of flow compares the `Origin` of a page
/// with it as it is: it must be written as a browser writes it, as quoll's CORS would read it.
fn wrong_origin(origin: &str) -> Option<String> {
    if let Err(error) = server::cors([origin]) {
        return Some(format!("`origins`: {error}"));
    }

    if origin.contains('*') {
        return Some(format!(
            "`origins` takes origins, with no pattern: `{origin}` is one"
        ));
    }

    let written = Url::parse(origin).map(|url| url.origin().ascii_serialization());

    match written {
        Ok(written) if written == origin => None,
        Ok(written) => Some(format!(
            "`origins`: a browser writes `{origin}` as `{written}`: write it so"
        )),
        Err(error) => Some(format!("`origins`: `{origin}` is not an origin: {error}")),
    }
}

/// The theme of `file`, or each of its problems, with its place.
fn theme(file: &Path) -> Result<Theme, Vec<String>> {
    let at = file.display();
    let text =
        std::fs::read_to_string(file).map_err(|error| vec![format!("`theme`, {at}: {error}")])?;

    flow_core::theme::read(&text).map_err(|found| {
        let problems = found.iter();

        problems
            .map(|problem| format!("`theme`, {at}:{problem}"))
            .collect()
    })
}

/// The second address of flow, which serves the routes of the UI alone, and the page: other machines may reach it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSettings {
    /// Where it listens: any address, as a reverse proxy or a tunnel may lead to it.
    pub listen: SocketAddr,
    /// The names of host that it answers to besides those of this machine, in lowercase, such as the name of a reverse
    /// proxy. Left out, it answers this machine only, as for a tunnel to 127.0.0.1.
    #[serde(default)]
    pub hosts: Vec<String>,
}

impl UiSettings {
    /// The problems of these settings, beside the `listen` of flow and whether flow has a token. The names of `hosts`
    /// are put in lowercase.
    fn check(&mut self, listen: SocketAddr, has_token: bool) -> Vec<String> {
        let mut problems = Vec::new();

        if !has_token {
            problems.push(
                "`[ui]` needs `token_hash`, as other machines may reach it: make one with `flow token`".to_owned(),
            );
        }

        // Each one listens on a port of its own when the port is 0.
        if self.listen == listen && listen.port() != 0 {
            problems.push(
                "`ui.listen` is the `listen` of flow: give the UI an address of its own".to_owned(),
            );
        }

        for host in &mut self.hosts {
            let is_name = !host.is_empty()
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'));

            match is_name {
                true => host.make_ascii_lowercase(),
                false => problems.push(format!(
                    "`ui.hosts` takes names of host alone, with no scheme, port or path: {host:?} is not one"
                )),
            }
        }

        problems
    }
}

impl RunnerSettings {
    /// The problems of the table, whose paths start from `folder`, which they are made to, and then from the folder of
    /// flow when `folder` is relative: git reads a relative path from another folder.
    fn check(&mut self, folder: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let mut absolute = |key: &str, path: &Path| match std::path::absolute(folder.join(path)) {
            Ok(path) => path,
            Err(error) => {
                problems.push(format!("`{key}`, {}: {error}", path.display()));
                path.to_owned()
            }
        };

        self.worktrees = self
            .worktrees
            .take()
            .map(|worktrees| absolute("runner.worktrees", &worktrees));

        for (repo, path) in &mut self.repos {
            *path = absolute(&format!("runner.repos.\"{repo}\""), path);
        }

        if self.kind == RunnerKind::Process && self.worktrees.is_none() {
            problems.push(
                "`runner.worktrees` is needed with `kind = \"process\"`: the folder where it makes the worktrees".to_owned(),
            );
        }

        for (repo, path) in &self.repos {
            // Only the folder of git: a call of git could be long, and would take the start of flow with it.
            if !path.join(".git").exists() {
                problems.push(format!(
                    "`runner.repos.\"{repo}\"`: {} is no repository of git",
                    path.display()
                ));
            }
        }

        problems
    }
}

impl SettingsError {
    pub(crate) fn new(why: &str) -> Self {
        Self(why.to_owned())
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for SettingsError {}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = "
listen    = '127.0.0.1:0'
workflows = 'workflows'
runs      = 'runs'
parallel  = 1
language  = 'French'
orca      = 'orca'
";

    /// The settings of `text` after [`SETTINGS`], in a file of the folder `folder`.
    fn read(folder: &Path, text: &str) -> Result<Settings, SettingsError> {
        let file = folder.join("flow.toml");

        std::fs::write(&file, format!("{SETTINGS}{text}")).expect("it writes");
        Settings::read(&file)
    }

    #[test]
    fn with_no_table_the_runner_is_orca() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = read(folder.path(), "").expect("they are right");

        assert_eq!(settings.runner, RunnerSettings::default());
        assert_eq!(settings.runner.kind, RunnerKind::Orca);
        assert_eq!(RunnerKind::Orca.name(), "orca");

        let settings = read(folder.path(), "[runner]\nkind = 'orca'\n").expect("they are right");

        assert_eq!(settings.runner.kind, RunnerKind::Orca);
    }

    #[test]
    fn the_process_runner_reads_its_paths_from_the_file() {
        let folder = tempfile::tempdir().expect("a folder");
        let repo = folder.path().join("repos/flow");

        std::fs::create_dir_all(repo.join(".git")).expect("a folder");

        let text = "[runner]\nkind = 'process'\nworktrees = 'worktrees'\n\n[runner.repos]\n'4thlabs/flow' = 'repos/flow'\n";
        let settings = read(folder.path(), text).expect("they are right");

        assert_eq!(settings.runner.kind, RunnerKind::Process);
        assert_eq!(settings.runner.kind.name(), "process");
        assert_eq!(
            settings.runner.worktrees,
            Some(folder.path().join("worktrees"))
        );
        assert_eq!(
            settings.runner.repos,
            BTreeMap::from([("4thlabs/flow".to_owned(), repo)])
        );
    }

    #[test]
    fn the_paths_of_the_runner_are_absolute_from_a_relative_file() {
        let folder = tempfile::tempdir().expect("a folder");

        std::fs::create_dir_all(folder.path().join("repos/flow/.git")).expect("a folder");

        let text = "[runner]\nkind = 'process'\nworktrees = 'worktrees'\n\n[runner.repos]\n'4thlabs/flow' = 'repos/flow'\n";
        let file = folder.path().join("flow.toml");

        std::fs::write(&file, format!("{SETTINGS}{text}")).expect("it writes");

        // As `flow serve flow.toml` gives it: the file from the folder of flow.
        let here = std::env::current_dir().expect("a folder");
        let up: PathBuf = here.components().skip(1).map(|_| "..").collect();
        let relative = up.join(file.strip_prefix("/").expect("an absolute path"));
        let settings = Settings::read(&relative).expect("they are right");
        let worktrees = settings.runner.worktrees.expect("a folder");
        let repo = &settings.runner.repos["4thlabs/flow"];

        assert!(worktrees.is_absolute(), "{}", worktrees.display());
        assert!(repo.is_absolute(), "{}", repo.display());
        assert!(repo.join(".git").is_dir());
    }

    #[test]
    fn a_wrong_runner_says_each_problem_with_its_place() {
        let folder = tempfile::tempdir().expect("a folder");
        let text = "[runner]\nkind = 'process'\n\n[runner.repos]\n'4thlabs/flow' = 'nowhere'\n";
        let error = read(folder.path(), text)
            .expect_err("it is wrong")
            .to_string();
        let file = folder.path().join("flow.toml");
        let file = file.display();

        assert!(
            error.contains(&format!("{file}: `runner.worktrees` is needed")),
            "{error}"
        );
        assert!(
            error.contains(&format!("{file}: `runner.repos.\"4thlabs/flow\"`:")),
            "{error}"
        );

        for wrong in ["[runner]\nkind = 'terminal'\n", "[runner]\nwhere = 'x'\n"] {
            read(folder.path(), wrong).expect_err(wrong);
        }
    }
}
