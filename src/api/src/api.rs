//! The routes. Each one is an MCP tool, whose description is its doc: the agents get those of `Task`, and the maintainer
//! those of `Runs`.

use crate::{NewRun, Parallel, Report, Run, RunDetail};

quoll::api! {
    /// flow takes issues through workflows, with a team of coding agents.
    pub api Api = "/api";

    /// What an agent does. Its token is the name of its run.
    #[auth(Bearer)]
    pub group Task {
        /// Ends your task, or asks the maintainer. When it is refused, mend the report and give it again.
        POST "/report" => report(report: Report) -> String;
    }

    /// What the maintainer does.
    pub group Runs {
        /// Has flow write to your session from now on, when a run asks, is paused or ends. Gives the runs that wait for
        /// the maintainer, whose questions come to you. `body` is your terminal, the value of `ORCA_TERMINAL_HANDLE`.
        POST "/join" => join(terminal: String) -> Vec<String>;
        /// Puts a run in the queue. It starts as soon as there is a place, so you can give many issues at once.
        POST "/runs" => start(run: NewRun) -> Run;
        /// How many runs work at once.
        GET "/parallel" => parallel() -> Parallel;
        /// Changes how many runs work at once, from now on and after flow restarts. With no `count`, it is the number of
        /// the settings again. A smaller one stops no run, and 0 only keeps the queue from going on.
        PUT "/parallel?count={count}" => set_parallel(count: Option<u32>) -> Parallel;
        /// Every run, the ended ones too.
        GET "/runs" => list() -> Vec<Run>;
        /// A run, with the last report of its agents and the questions that wait for the maintainer.
        GET "/runs/{run}" => show(run: String) -> RunDetail;
        /// Gives the words of the maintainer to the agent of a run: the answer to its question, or a message while it
        /// works. `body` is the maintainer's words, as they are.
        POST "/runs/{run}/say" => say(run: String, words: String) -> Run;
        /// Starts the task of a paused run again, or goes on from its report when the task was done.
        POST "/runs/{run}/restart" => restart(run: String) -> Run;
        /// Stops a run and its agents for good. Its branch, its worktree and its pull request stay.
        POST "/runs/{run}/stop" => stop(run: String) -> Run;
    }
}
