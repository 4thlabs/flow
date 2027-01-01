//! What the maintainer does.

use flow_api::{
    Change, Changes, Conversation, ConversationPart, JournalPart, NewRun, NewTicket, Parallel,
    Run as RunView, RunDetail, RunsServer, Ticket, TicketChange,
};
use flow_core::channel::ChannelError;
use flow_core::run::{Opening, RunError};
use flow_core::runner::RunnerError;
use flow_core::{Brief, ChangesError, Channel, OpeningError, Reading, Subject, TicketEdit, Title};
use futures_util::{StreamExt, stream};
use http::StatusCode;
use quoll::{Error, Events, Response, Result};

use crate::utils::{no_run, refused, to_its_end};
use crate::{App, User};

impl RunsServer for App {
    async fn join(&self, _: &User, terminal: String) -> Result<Response<Vec<String>>> {
        let failed = |error: ChannelError| Error::new(StatusCode::CONFLICT, error.to_string());
        let mut names = Vec::new();

        self.mail.join(terminal.trim()).await.map_err(failed)?;

        for news in self.runs.waiting().await {
            self.mail.tell(&news).await.map_err(failed)?;
            names.push(news.run);
        }

        Ok(Response::new(names))
    }

    async fn start(&self, _: &User, new: NewRun) -> Result<Response<RunView>> {
        let app = self.clone();
        let opening = self.opening(new)?;

        to_its_end(async move {
            let (name, run) = app.runs.queue(opening).await.map_err(refused)?;

            Ok(Response::new(run.detail(&name).run))
        })
        .await
    }

    async fn parallel(&self, _: &User) -> Result<Response<Parallel>> {
        Ok(Response::new(self.runs.parallel().await))
    }

    async fn set_parallel(&self, _: &User, count: Option<u32>) -> Result<Response<Parallel>> {
        let app = self.clone();

        to_its_end(async move {
            let parallel = app.runs.set_parallel(count).await.map_err(refused)?;

            Ok(Response::new(parallel))
        })
        .await
    }

    async fn list(&self, _: &User) -> Result<Response<Vec<RunView>>> {
        Ok(Response::new(self.runs.views()))
    }

    async fn show(&self, _: &User, name: String) -> Result<Response<RunDetail>> {
        if let Some(detail) = self.runs.detail(&name) {
            return Ok(Response::new(detail));
        }

        let is_ticket = self.runs.tickets().iter().any(|ticket| ticket.name == name);

        Err(match is_ticket {
            true => Error::not_found(format!(
                "{name:?} is a ticket that is not in the queue: `runs_tickets` gives it"
            )),
            false => no_run(&name),
        })
    }

    async fn journal(
        &self,
        _: &User,
        name: String,
        from: Option<i64>,
        to: Option<i64>,
        points: Vec<String>,
    ) -> Result<Response<JournalPart>> {
        self.journal_part(&name, true, from, to, &points).await
    }

    async fn changes(&self, _: &User, name: String) -> Result<Response<Changes>> {
        // It says why, as `refused` does. A 409, not a 404: the UI takes a 404 for a run that left the list.
        let refused = |error: ChangesError| {
            let status = match error {
                ChangesError::Git(_) => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::CONFLICT,
            };

            Error::new(status, error.to_string())
        };
        let changes = self.runs.changes_of(&name).await;
        let changes = changes.ok_or_else(|| no_run(&name))?.map_err(refused)?;

        Ok(Response::new(changes))
    }

    async fn say(&self, _: &User, name: String, words: String) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.say(&words).await.map_err(refused)?;
            Ok(Response::new(run.detail(&name).run))
        })
        .await
    }

    async fn restart(
        &self,
        _: &User,
        name: String,
        state: Option<String>,
        words: Option<String>,
    ) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let restarted = app
                .runs
                .restart(&name, state.as_deref(), words.as_deref())
                .await;
            let run = restarted.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(run.detail(&name).run))
        })
        .await
    }

    async fn stop(&self, _: &User, name: String) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.stop().await.map_err(refused)?;
            Ok(Response::new(run.detail(&name).run))
        })
        .await
    }

    async fn clean(&self, _: &User, name: String) -> Result<Response<String>> {
        let app = self.clone();

        to_its_end(async move {
            let cleaned = app.runs.clean(&name).await;
            let folder = cleaned.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(folder.display().to_string()))
        })
        .await
    }

    async fn tickets(&self, _: &User) -> Result<Response<Vec<Ticket>>> {
        Ok(Response::new(self.runs.tickets()))
    }

    async fn add_ticket(&self, _: &User, new: NewTicket) -> Result<Response<Ticket>> {
        let app = self.clone();
        let opening = self.opening(new.run)?;

        to_its_end(async move {
            let ticket = app.runs.add_ticket(opening, new.after).await;

            Ok(Response::new(ticket.map_err(refused)?))
        })
        .await
    }

    async fn change_ticket(
        &self,
        _: &User,
        name: String,
        change: TicketChange,
    ) -> Result<Response<Ticket>> {
        let app = self.clone();
        let edit = TicketEdit {
            opening: change.run.map(|run| self.opening(run)).transpose()?,
            to_sort: change.to_sort,
            after: change.after,
            place: change.place,
        };

        to_its_end(async move {
            let changed = app.runs.change_ticket(&name, edit).await;
            let ticket = changed.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(ticket))
        })
        .await
    }

    async fn merged(&self, _: &User, name: String) -> Result<Response<Vec<String>>> {
        let app = self.clone();

        to_its_end(async move {
            let merged = app.runs.merged(&name).await;
            let released = merged.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(released))
        })
        .await
    }

    async fn events(&self, _: &User) -> Result<Response<Events<Change>>> {
        // Before the answer: what the client reads once it has it is no older than the stream.
        let changes = self.runs.changes();
        // It ends once the client is too late, or flow stops: the client then reads everything again.
        let changes = stream::unfold(changes, async |mut changes| {
            let change = changes.recv().await.ok()?;

            Some((change, changes))
        });

        Ok(Response::new(Events::new(changes)))
    }

    async fn conversations(&self, _: &User, name: String) -> Result<Response<Vec<Conversation>>> {
        let conversations = self.runs.conversations(&name);

        Ok(Response::new(conversations.ok_or_else(|| no_run(&name))?))
    }

    async fn conversation(
        &self,
        _: &User,
        name: String,
        id: String,
        from: Option<u64>,
    ) -> Result<Response<ConversationPart>> {
        let part = self
            .part(&name, &id, Reading::From(from.unwrap_or(0)))
            .await?;

        Ok(Response::new(part))
    }

    async fn back(
        &self,
        _: &User,
        name: String,
        id: String,
        before: Option<u64>,
    ) -> Result<Response<ConversationPart>> {
        let part = self.part(&name, &id, before.map_or(Reading::Last, Reading::Before));

        Ok(Response::new(part.await?))
    }

    async fn follow(
        &self,
        _: &User,
        name: String,
        id: String,
        from: Option<u64>,
    ) -> Result<Response<Events<ConversationPart>>> {
        let following = self.runs.follow(&name, &id, from.unwrap_or(0));
        let mut following = following.ok_or_else(|| no_run(&name))?.map_err(unread)?;

        // The first read is before the 200, so that a place that is none is refused as a part would be. After it, a
        // failure ends the stream with its problem.
        let first = following.step().await.map_err(unread)?;
        let rest = stream::unfold(following, async |mut following| {
            let part = following.next().await?;

            Some((part.map_err(unread), following))
        });
        let parts = stream::iter(first.map(Ok)).chain(rest);

        Ok(Response::new(Events::try_new(parts)))
    }
}

impl App {
    /// What a run works on, checked, with the language of the settings.
    fn opening(&self, new: NewRun) -> Result<Opening> {
        let checked = (
            Subject::try_from(new.subject),
            new.title.map(Title::try_from).transpose(),
            Brief::try_from(new.brief),
        );

        match checked {
            (Ok(subject), Ok(title), Ok(brief)) => Ok(Opening {
                workflow: new.workflow,
                repo: new.repo,
                subject,
                title,
                brief,
                worktree: new.worktree.map(Into::into),
                language: self.language.clone(),
            }),
            // Every problem at once: the subject, the title and the brief are checked apart.
            (subject, title, brief) => {
                let problems: Vec<String> = [subject.err(), title.err(), brief.err()]
                    .into_iter()
                    .flatten()
                    .map(|problem: OpeningError| problem.to_string())
                    .collect();

                Err(Error::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    problems.join("; "),
                ))
            }
        }
    }

    /// The part of the conversation `id` of the run `name` that `reading` says.
    async fn part(&self, name: &str, id: &str, reading: Reading) -> Result<ConversationPart> {
        let part = self.runs.conversation(name, id, reading).await;

        part.ok_or_else(|| no_run(name))?.map_err(unread)
    }
}

/// The answer to a conversation that was not read. It holds no text of the conversation.
fn unread(error: RunError) -> Error {
    match &error {
        RunError::NoConversation(_) => Error::not_found(error.to_string()),
        RunError::Runner(RunnerError::Refused { code, .. }) if code == "no_such_place" => {
            Error::new(StatusCode::UNPROCESSABLE_ENTITY, error.to_string())
        }
        _ => refused(error),
    }
}
