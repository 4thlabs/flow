//! The routes. Each one of `Api` is a route over HTTP, for the UI, and an MCP tool, for the session of the user,
//! whose description is its doc: one handler for both. Those of `Agents` are the tools of the agents only. `Page` is the
//! document that the page of a browser is written from.

use quoll::{Bytes, Events};

use crate::{
    Change, Changes, Conversation, ConversationPart, JournalPart, NewRun, NewTerminal, NewTicket,
    Parallel, Report, Run, RunDetail, Terminal, TerminalEvent, TerminalSize, Theme, Ticket,
    TicketChange, WorkflowDetail, WorkflowSummary,
};

/// The header that says the run of an agent, in its calls and in its hooks. flow writes it in the settings of the agent,
/// so the model never writes it.
pub const RUN: &str = "X-Flow-Run";

/// The header that says the conversation of an agent, in its calls. flow writes it in the settings of the agent, as it
/// writes [`RUN`]: a report from another conversation than the one that has the run is refused. Its value is the name
/// encoded as in a URL, by `encode_conversation` of `flow_core::runner`.
pub const CONVERSATION: &str = "X-Flow-Conversation";

quoll::api! {
    /// flow takes issues through workflows, with a team of coding agents. The session of the maintainer starts with
    /// `runs_join`, which says how to use it. Each tool of the runs takes flow's token, which the MCP settings of flow
    /// send in the header `Authorization`, as `Bearer <token>`.
    pub api Api = "/api" { Workflows };

    /// What the maintainer does.
    #[auth(Bearer)]
    pub group Runs {
        /// Has flow write to your session from now on, when a run asks, is paused, is ready to be merged or ends: do not
        /// poll. A run that ended waits for the maintainer until `runs_clean`. Call it before
        /// you start a run, and again when `ORCA_TERMINAL_HANDLE` has changed, such as after a restart of Orca. Gives the
        /// runs that wait for the maintainer, the user of your session. Their questions come to you: show each one in
        /// full, and never answer in their place. `body` is your terminal, the value of `ORCA_TERMINAL_HANDLE`.
        POST "/join" => join(terminal: String) -> Vec<String>;
        /// Puts a run in the queue, on an issue or on an instruction, given in its `brief`. It starts as soon as there
        /// is a place, so you can give many at once. For one that must not start yet, or that comes after another, write a
        /// ticket with `runs_add_ticket`. Join first, else nobody is told of its questions. A subject can
        /// have several runs: `flow-12`, then `flow-12-2`. For an issue that spans several repositories, start one run
        /// in each, with the same issue, and say in each brief the part that it takes. Give it a title when you know
        /// one, such as the title of its issue: the lists show it.
        POST "/runs" => start(run: NewRun) -> Run;
        /// How many runs work at once.
        GET "/parallel" => parallel() -> Parallel;
        /// Changes how many runs work at once, from now on and after flow restarts. With no `count`, it is the number of
        /// the settings again. A smaller one stops no run, and 0 only keeps the queue from going on.
        PUT "/parallel?count={count}" => set_parallel(count: Option<u32>) -> Parallel;
        /// Every run, the ended ones too, but the tickets that are not in the queue, as they are to sort, wait for
        /// another run or have a problem: `runs_tickets` gives them.
        GET "/runs" => list() -> Vec<Run>;
        /// A run, with the last report of its agents and the questions that wait for the maintainer. A ticket that is
        /// not in the queue is not found: `runs_tickets` gives it.
        GET "/runs/{run}" => show(run: String) -> RunDetail;
        /// Reads the journal of a run, under way, ended or cleaned, in parts: every report of its agents, every message
        /// of the user and every conversation lost, in order, each numbered by `n` from 1, as flow wrote them. It
        /// summarizes nothing. A cleaned run is named as `runs_clean` named its folder: the last part of the folder that
        /// it gave. With neither `to` nor `points`, it gives the index, from the entry `from`, 1 when it is left out: for
        /// each entry its `n`, who it is from, its time, the task and outcome of a report, and `first`, the first line of
        /// its summary, of the user's words or of why a conversation was lost. With `to` or `points`, it gives
        /// whole entries instead, with `at`, the time flow wrote each one, when it has one, from `from` to `to`, the last
        /// entry when it is left out: a `to` past the last entry reads to the end. With `points`, a list of kinds of
        /// points such as `["question", "finding"]`, it gives only the reports of that range that hold a point of one of
        /// these kinds, in order, each once, with its points of those kinds only, in their own order. An answer holds
        /// 32 KiB of JSON at most, and an entry is never cut: one over that comes alone. When more is left, `next` is the
        /// `n` to give as `from` for the rest, with the other arguments the same. A range that holds no entry gives an
        /// empty part.
        GET "/runs/{run}/journal?from={from}&to={to}&points={points}" => journal(
            run: String,
            from: Option<i64>,
            to: Option<i64>,
            points: Vec<String>,
        ) -> JournalPart;
        /// Gives the words of the maintainer to the agent of a run: the answer to its question, or a message while it
        /// works. `body` is the maintainer's words, as they are. A paused run goes on with them when its agent is still
        /// there, or keeps its conversation: a new process of the agent then goes on with it, and reads them first. Else
        /// they are refused, and the run needs `runs_restart`. Words with nothing but blanks are refused too.
        POST "/runs/{run}/say" => say(run: String, words: String) -> Run;
        /// Starts the task of a paused run again, or goes on from its report when the task was done. An agent that keeps
        /// its conversation goes on with it, in a new process. Another has a new conversation: while the one of the task is
        /// still there, `runs_say` keeps what it knows. With a `state` of its
        /// workflow, the run goes on at that state instead, with its journal, and does its task there: its agent is
        /// stopped first, when one is at work, asks or is paused, and a run that ended goes back to the queue, at the place
        /// it had in its order, and goes on in its worktree, so in its pull request. `body` is then the maintainer's words, as they are, for the agents: why
        /// the run goes there. Only a stopped run is refused. A ticket stays one, and begins at that state once it starts.
        /// A run said merged is merged no more once it goes on after its end: the tickets that come after it wait again,
        /// until `runs_merged` says it again.
        POST "/runs/{run}/restart?state={state}"
            => restart(run: String, state: Option<String>, words: Option<String>) -> Run;
        /// Stops a run and its agents for good, so only when the maintainer says to. Its branch, its worktree and its
        /// pull request stay.
        POST "/runs/{run}/stop" => stop(run: String) -> Run;
        /// The end of a run that ended or was stopped, once the maintainer is done with it: flow removes the worktree that
        /// it made, without force, and the run leaves every list. Its folder, with its journal, is kept in `cleaned/`, in
        /// the folder of the runs. A worktree with changes in no commit stays, and the run with it; a worktree of the
        /// maintainer is never removed. A run that flow could not read is cleaned too, from the worktree that its file
        /// names. Gives the folder where its journal is kept.
        /// It also takes a ticket away, with no stop before, so only when the user says to. A clean does not say that the
        /// work is merged: `runs_merged` does, before or after it.
        POST "/runs/{run}/clean" => clean(run: String) -> String;
        /// Every ticket, in the order in which they start: a ticket is a run that is not started yet, those of the queue
        /// too. Each says whether it is to sort, the runs that it comes after, and those of them that it still waits for.
        /// One that cannot start, such as for a workflow that is wrong, says why in `problem`.
        GET "/tickets" => tickets() -> Vec<Ticket>;
        /// Writes a ticket: a run that flow keeps, and does not start. It is to sort until `runs_change_ticket` lets it
        /// start, which you do only when the user says so, never by yourself. `run` is what `runs_start` takes. `after`
        /// names the runs, started or not, whose work must be merged before this one starts: only `runs_merged` releases
        /// it, not the end of these runs, nor a stop, nor a clean. Write first the one that the others come after: flow
        /// gives each its name.
        POST "/tickets" => add_ticket(ticket: NewTicket) -> Ticket;
        /// Changes a ticket, and gives it as it is then. What you leave out stays as it is. `to_sort: false` lets it
        /// start, once it waits for nothing and has a place: only when the user says so, never by yourself. `to_sort:
        /// true` holds it again. `after` is the whole list of the runs that it comes after, and `place` its place among
        /// the tickets. To change one thing of `run`, send the whole `run` that `runs_tickets` gives, with that thing
        /// changed. A run that is started is refused, and nothing changes. To take a ticket away, use `runs_clean`.
        PATCH "/tickets/{ticket}" => change_ticket(ticket: String, change: TicketChange) -> Ticket;
        /// Says that the work of a run is merged, once the user says that it is: flow never says it by itself, not
        /// even when it saw the merge of the pull request that it opened. The run ended or was stopped, and it is the
        /// same before or after its clean: give the name that the tickets have in `after`, which is the one that the run
        /// had. Gives the names of the tickets that go in the queue by it. When it was said by mistake of a run that
        /// ended, `runs_restart` with a state takes it back, as the run then goes on.
        POST "/runs/{run}/merged" => merged(run: String) -> Vec<String>;
        /// What the branch of a run changes against main, read from git in its worktree, for the UI: no tool. A run
        /// with no worktree, or whose worktree is gone, and a repository with no main, are refused.
        GET "/runs/{run}/changes" => changes(run: String) -> Changes;
        /// Each change of the runs from now on, for the UI: no tool. It carries no state: subscribe, then read what is
        /// needed. The stream ends when the client is too late for the changes that flow keeps, or flow stops: the
        /// client then reads everything again.
        GET "/events" => events() -> Events<Change>;
        /// Every conversation that a run began, in order, for the UI: no tool, as a conversation would fill the context
        /// of a session. Each is of one agent, those whose task ended too: an agent that does not keep its conversation
        /// has one for each task. `live` says that the process of its agent still runs, so that it may grow. A cleaned
        /// run is in no list, and its conversations are not served.
        GET "/runs/{run}/conversations" => conversations(run: String) -> Vec<Conversation>;
        /// A part of a conversation of a run, for the UI: no tool, as a conversation would fill the context of a
        /// session. It starts at `from`, 0 when it is left out: 0, or a `first` or a `next` that flow gave, else it is
        /// refused, and the client reads from 0. A part reads at most 256 KiB of the file that the program of the agent
        /// keeps, and never splits an entry; `more` says that more is there already, from `next`. A text holds 16 KiB
        /// at most, and its `left_out` says how many bytes were cut; a patch past 64 KiB is left out, and `added` and
        /// `removed` still count. Nothing in it is masked, and flow never logs its text.
        GET "/runs/{run}/conversations/{id}?from={from}"
            => conversation(run: String, id: String, from: Option<u64>) -> ConversationPart;
        /// A part of a conversation of a run, read from its end, for the UI: no tool, as a conversation would fill the
        /// context of a session. With no `before`, it is the last part, up to the last line that is whole; with one,
        /// the part that ends there: 0, or a `first` or a `next` that flow gave, else it is refused, and the client
        /// reads the last part again. Its bounds and its cuts are those of a part read from its start. Its `first` is
        /// the `before` of the part before it, until it is 0: a part may hold few entries or none before that. What
        /// comes next is followed live from its `next`.
        GET "/runs/{run}/conversations/{id}/back?before={before}"
            => back(run: String, id: String, before: Option<u64>) -> ConversationPart;
        /// A conversation of a run followed live, for the UI: no tool, as a conversation would fill the context of a
        /// session. It gives what is after `from`, 0 when it is left out, in parts, at once, then each new part as the
        /// conversation grows. Each event is a part with entries, never an empty one, with its `next`. A client whose
        /// stream was cut opens it again with the last `next` it got: it neither misses an entry nor gets one twice. A
        /// failed read ends the stream with its problem.
        GET "/runs/{run}/conversations/{id}/events?from={from}"
            => follow(run: String, id: String, from: Option<u64>) -> Events<ConversationPart>;
    }

    /// What the window and the page look like, for the UI: no tool.
    #[auth(Bearer)]
    pub group Look {
        /// The theme of the settings: its colours, and flow's for each name that it leaves out. The UI draws with
        /// flow's until it has read it.
        GET "/theme" => theme() -> Theme;
    }

    /// The terminals of flow, each with the shell of the user in it, for the UI: no tool, as a terminal runs any command
    /// of the user's. What goes through one is never logged.
    #[auth(Bearer)]
    pub group Terminals {
        /// Every terminal, in the order in which they were opened. One whose program ended stays, with its output, until
        /// it is closed.
        GET "/terminals" => list() -> Vec<Terminal>;
        /// Opens a terminal, with the program of `SHELL` in it, in the worktree of a run or in a folder. A run that is
        /// not there is a 404, one with no worktree a 409, and a path that is not the absolute one of a folder a 422.
        POST "/terminals" => open(terminal: NewTerminal) -> Terminal;
        /// What a terminal prints, followed live from the place `from`, 0 when it is left out: what flow still keeps of
        /// it, at least its last MiB, at once, then the rest as it comes. A client whose stream was cut opens it again
        /// with the place after the last byte that it got: it neither misses a byte nor gets one twice. When that place
        /// is no longer kept, as for a client that is too slow, an event `skipped` comes first, with the place of the
        /// first byte that is, and the client resets its screen. What is before `printed`, which the list gives, was
        /// printed before the client came: it lets go the answers of its emulator to it. The stream ends after the
        /// event `end`, which comes once the program has ended, and without it when flow stops. A place after the last
        /// byte printed is a 422.
        GET "/terminals/{id}/output?from={from}"
            => follow(id: String, from: Option<u64>) -> Events<TerminalEvent>;
        /// Types bytes in a terminal, 1 MiB at most, and answers once the terminal has them all: a program that does not
        /// read makes it wait. Two requests at once come whole, but in any order: a client sends one at a time, with all
        /// that was typed meanwhile in the next one. A program that no longer reads its terminal is a 409.
        POST "/terminals/{id}/input" => write(id: String, bytes: Bytes);
        /// Changes the size of a terminal, and tells its program. Once it has ended, only the list changes.
        PUT "/terminals/{id}/size" => resize(id: String, size: TerminalSize);
        /// Closes a terminal: its program gets `SIGHUP`, and is killed when it has not ended after 5 s. It answers once
        /// the program has ended, and the terminal has left the list, with its output.
        DELETE "/terminals/{id}" => close(id: String);
    }
}

quoll::api! {
    /// flow gives you a task of a run. Report it with `task_report`, and read the journal of your run, or of another one,
    /// with `task_journal`.
    pub api Agents = "/agent";

    /// What an agent does. The header `X-Flow-Run` is the name of its run, and `X-Flow-Conversation` the name of its
    /// conversation, which flow both writes in its settings: neither is an argument of a tool.
    pub group Task {
        /// Reads the journal of a run, in parts: every report of its agents, every message of the maintainer and
        /// every conversation lost, in order, each numbered by `n` from 1. With no `run`, it reads your own run. With
        /// the name of a run, it reads that one, under way, ended or cleaned, named as `runs_journal` names it: a
        /// cleaned run by the last part of its folder in `cleaned/`. It only reads: your report still goes to your own
        /// run alone. The rest is the same for any run. With neither
        /// `to` nor `points`, it gives the index, from the entry `from`, 1 when it is left out: for each entry its `n`,
        /// who it is from, its time, the task and outcome of a report, and `first`, the first line of its summary, of
        /// the maintainer's words or of why a conversation was lost. With `to` or `points`, it gives whole entries
        /// instead, from `from` to `to`, the last entry when it is left out: a `to` past the last entry reads to the
        /// end. With `points`, a list of kinds of points such as `["question", "finding"]`, it gives only the reports
        /// of that range that hold a point of one of these kinds, in order, each once, with its points of those kinds
        /// only, in their own order. An answer holds 32 KiB of JSON at most, and an entry is never cut: one over that
        /// comes alone. When more is left, `next` is the `n` to give as `from` for the rest, with the other arguments
        /// the same. A range that holds no entry gives an empty part.
        GET "/journal?run={run}&from={from}&to={to}&points={points}" => journal(
            header("X-Flow-Run") own: String,
            run: Option<String>,
            from: Option<i64>,
            to: Option<i64>,
            points: Vec<String>,
        ) -> JournalPart;
        /// Ends your task, or asks the maintainer. When it is refused, mend the report and give it again, unless the
        /// refusal says to send no other. Taken, it says the ids that flow gave to the points that left theirs out.
        POST "/report" => report(
            header("X-Flow-Run") run: String,
            header("X-Flow-Conversation") conversation: String,
            report: Report,
        ) -> String;
    }
}

quoll::group! {
    /// The workflows, for the user and the page. They take the token, and the page of a browser reads them with
    /// none.
    #[auth(Bearer, optional)]
    pub group Workflows {
        /// The workflows that a run can take, with what each one is for.
        GET "/workflows" => list() -> Vec<WorkflowSummary>;
        /// A workflow as its files are now: its states, and the ways out of each one, with their guards.
        GET "/workflows/{workflow}" => show(workflow: String) -> WorkflowDetail;
    }
}

quoll::api! {
    /// What the page of flow reads, which `Api` serves: this api is only the document that the page is written from.
    pub api Page = "/api" { Workflows };
}
