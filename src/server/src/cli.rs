//! The command line of flow: a command, and its flags.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use flow_test::Seeds;

/// flow takes issues through workflows, with a team of coding agents.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// What to run.
    #[command(subcommand)]
    pub command: Command,
}

/// What flow runs.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Serves the runs, with no window: the tools, the routes of the UI, and the page when the settings name one.
    Serve(Serve),
    /// The window of the UI, on the runs of the settings, served in its process, or on the flow that `--server` names.
    Window(Window),
    /// Tests the workflow of a folder: each case of its `cases.toml`, then its random runs.
    Test(Test),
    /// Makes the token of the routes of the runs, and prints it with the line of the settings that holds its hash.
    Token,
}

/// The flags of `flow serve`.
#[derive(Debug, Args)]
pub struct Serve {
    /// The file of the settings, such as `flow.toml`.
    pub settings: PathBuf,
}

/// The flags of `flow window`.
#[derive(Debug, Args)]
pub struct Window {
    /// The file of the settings, whose runs the window serves in its process.
    #[arg(conflicts_with = "server", required_unless_present = "server")]
    pub settings: Option<PathBuf>,

    /// The URL of a flow that runs elsewhere, which the window calls in the place of its own.
    #[arg(long)]
    pub server: Option<String>,

    /// The file that holds the token of the flow of `--server`. Never on the command line, which other users of the
    /// machine can read. The flow in process takes none: its settings hold the hash of its token.
    #[arg(long, conflicts_with = "settings")]
    pub token_file: Option<PathBuf>,
}

/// The flags of `flow test`.
#[derive(Debug, Args)]
pub struct Test {
    /// The folder of the workflow.
    pub folder: PathBuf,

    /// The number of seeds, from 1, in the place of the 40 of the default.
    #[arg(long, conflicts_with = "seed")]
    pub runs: Option<u64>,

    /// The one seed to run, such as the one of a failure.
    #[arg(long)]
    pub seed: Option<u64>,
}

impl Test {
    /// The seeds of its runs.
    pub fn seeds(&self) -> Seeds {
        match (self.runs, self.seed) {
            (Some(runs), _) => Seeds::Runs(runs),
            (None, Some(seed)) => Seeds::One(seed),
            (None, None) => Seeds::Default,
        }
    }
}

/// What `flow window` says, in a flow built without its window.
pub const NO_WINDOW: &str = "this flow was built without its window: build it with `cargo build -p flow-server --features window`";

#[cfg(test)]
mod tests {
    use std::path::Path;

    use clap::CommandFactory;
    use clap::error::ErrorKind;

    use super::*;

    fn parse(args: &[&str]) -> Result<Command, clap::Error> {
        let args = ["flow"].iter().chain(args);

        Cli::try_parse_from(args).map(|cli| cli.command)
    }

    fn refused(args: &[&str]) -> ErrorKind {
        parse(args).expect_err("it is refused").kind()
    }

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn a_command_is_needed() {
        assert_eq!(
            refused(&[]),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    #[test]
    fn serve_takes_its_settings() {
        let Ok(Command::Serve(serve)) = parse(&["serve", "flow.toml"]) else {
            panic!("`flow serve` serves");
        };

        assert_eq!(serve.settings, Path::new("flow.toml"));
        assert_eq!(refused(&["serve"]), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn a_window_takes_settings_or_a_server() {
        let Ok(Command::Window(window)) = parse(&["window", "flow.toml"]) else {
            panic!("`flow window` is the window");
        };

        assert_eq!(window.settings.as_deref(), Some(Path::new("flow.toml")));
        assert_eq!(window.server, None);

        let Ok(Command::Window(window)) = parse(&[
            "window",
            "--server",
            "http://127.0.0.1:4170",
            "--token-file",
            "token",
        ]) else {
            panic!("`flow window` is the window");
        };

        assert_eq!(window.settings, None);
        assert_eq!(window.server.as_deref(), Some("http://127.0.0.1:4170"));
        assert_eq!(window.token_file.as_deref(), Some(Path::new("token")));

        assert_eq!(refused(&["window"]), ErrorKind::MissingRequiredArgument);
        assert_eq!(
            refused(&["window", "flow.toml", "--server", "http://127.0.0.1:4170"]),
            ErrorKind::ArgumentConflict
        );
        // The flow in process takes no token file.
        assert_eq!(
            refused(&["window", "flow.toml", "--token-file", "token"]),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            refused(&[
                "window",
                "--server",
                "http://127.0.0.1:4170",
                "--token",
                "x"
            ]),
            ErrorKind::UnknownArgument
        );
    }

    #[test]
    fn test_takes_a_number_of_runs_or_a_seed() {
        let seeds = |args: &[&str]| {
            let Ok(Command::Test(test)) = parse(args) else {
                panic!("`flow test` tests");
            };

            assert_eq!(test.folder, Path::new("workflows/a"));
            test.seeds()
        };

        assert_eq!(seeds(&["test", "workflows/a"]), Seeds::Default);
        assert_eq!(
            seeds(&["test", "workflows/a", "--runs", "300"]),
            Seeds::Runs(300)
        );
        assert_eq!(
            seeds(&["test", "workflows/a", "--seed", "12"]),
            Seeds::One(12)
        );

        assert_eq!(
            refused(&["test", "workflows/a", "--runs", "3", "--seed", "1"]),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            refused(&["test", "workflows/a", "--runs", "many"]),
            ErrorKind::ValueValidation
        );
        assert_eq!(refused(&["test"]), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn token_takes_nothing() {
        assert!(matches!(parse(&["token"]), Ok(Command::Token)));
        assert_eq!(refused(&["token", "x"]), ErrorKind::UnknownArgument);
    }
}
