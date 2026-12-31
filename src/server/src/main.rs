//! The program flow: it reads its command line, and calls the library, `flow_server`.

use clap::Parser;
use flow_server::{Cli, Command, Flow, NO_WINDOW, Settings};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

fn main() -> anyhow::Result<()> {
    let log = fmt::layer().with_writer(|| quoll::log::Scrubbed::new(std::io::stderr()));
    // rmcp writes three lines for each call.
    let levels = Targets::new()
        .with_default(LevelFilter::INFO)
        .with_target("rmcp", LevelFilter::WARN);

    tracing_subscriber::registry().with(log).with(levels).init();

    // Not `#[tokio::main]`: the window will hold the main thread, and `flow serve` makes its runtime.
    match Cli::parse().command {
        Command::Serve(serve) => {
            let runtime = tokio::runtime::Runtime::new()?;

            runtime.block_on(async {
                let settings = Settings::read(&serve.settings)?;

                Flow::open(settings).await?.serve().await
            })
        }
        Command::Window(_) => anyhow::bail!(NO_WINDOW),
        Command::Test(test) => Ok(flow_server::test(&test.folder, test.seeds())?),
        Command::Token => Ok(flow_server::print_token()?),
    }
}
