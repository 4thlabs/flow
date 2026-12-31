//! The program flow: it reads its command line, and calls the library, `flow_server`.

use std::process::ExitCode;

use clap::Parser;
use flow_server::{Cli, Command, Flow, Settings};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

fn main() -> anyhow::Result<ExitCode> {
    let log = fmt::layer().with_writer(|| quoll::log::Scrubbed::new(std::io::stderr()));
    // rmcp writes three lines for each call.
    let levels = Targets::new()
        .with_default(LevelFilter::INFO)
        .with_target("rmcp", LevelFilter::WARN);

    tracing_subscriber::registry().with(log).with(levels).init();

    // Not `#[tokio::main]`: the window holds the main thread, and `serve` and `window` make their runtime.
    match Cli::parse().command {
        Command::Serve(serve) => {
            let runtime = tokio::runtime::Runtime::new()?;

            runtime.block_on(async {
                let settings = Settings::read(&serve.settings)?;

                Flow::open(settings).await?.serve(None).await
            })?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Window(window) => flow_server::window(window),
        Command::Test(test) => {
            flow_server::test(&test.folder, test.seeds())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Token => {
            flow_server::print_token()?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
