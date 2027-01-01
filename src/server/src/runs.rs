//! What the maintainer does.

use flow_api::{Change, JournalPart, NewRun, Parallel, Run as RunView, RunDetail, RunsServer};
use flow_core::channel::ChannelError;
use flow_core::run::Opening;
use flow_core::{Brief, Channel, OpeningError, Subject, Title};
use futures_util::stream;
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
        let checked = (
            Subject::try_from(new.subject),
            new.title.map(Title::try_from).transpose(),
            Brief::try_from(new.brief),
        );
        let opening = match checked {
            (Ok(subject), Ok(title), Ok(brief)) => Opening {
                workflow: new.workflow,
                repo: new.repo,
                subject,
                title,
                brief,
                worktree: new.worktree.map(Into::into),
                language: self.language.clone(),
            },
            // Every problem at once: the subject, the title and the brief are checked apart.
            (subject, title, brief) => {
                let problems: Vec<String> = [subject.err(), title.err(), brief.err()]
                    .into_iter()
                    .flatten()
                    .map(|problem: OpeningError| problem.to_string())
                    .collect();

                return Err(Error::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    problems.join("; "),
                ));
            }
        };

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
        let detail = self.runs.detail(&name).ok_or_else(|| no_run(&name))?;

        Ok(Response::new(detail))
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
}
