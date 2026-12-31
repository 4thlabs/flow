//! What the maintainer does.

use flow_api::{Change, JournalPart, NewRun, Parallel, Run as RunView, RunDetail, RunsServer};
use flow_core::channel::ChannelError;
use flow_core::journal::moment;
use flow_core::run::Opening;
use flow_core::{Channel, OpeningError, Run, Runner};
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
        let wrong =
            |error: OpeningError| Error::new(StatusCode::UNPROCESSABLE_ENTITY, error.to_string());
        let opening = Opening {
            workflow: new.workflow,
            repo: new.repo,
            subject: new.subject.try_into().map_err(wrong)?,
            brief: new.brief.try_into().map_err(wrong)?,
            worktree: new.worktree.map(Into::into),
            language: self.language.clone(),
        };

        to_its_end(async move {
            let (name, run) = app.runs.queue(opening).await.map_err(refused)?;

            Ok(Response::new(view(&name, &run)))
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
        let mut views = Vec::new();

        // One cleaned meanwhile is no longer there.
        for name in self.runs.names() {
            if let Some(run) = self.runs.run(&name).await {
                views.push(view(&name, &run));
            }
        }

        Ok(Response::new(views))
    }

    async fn show(&self, _: &User, name: String) -> Result<Response<RunDetail>> {
        let run = self.run(&name).await?;
        Ok(Response::new(RunDetail {
            run: view(&name, &run),
            last_report: run.last_report(),
            worktree: run.worktree().map(|path| path.display().to_string()),
            folder: run.folder().display().to_string(),
        }))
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
            Ok(Response::new(view(&name, &run)))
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

            Ok(Response::new(view(&name, &run)))
        })
        .await
    }

    async fn stop(&self, _: &User, name: String) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.stop().await.map_err(refused)?;
            Ok(Response::new(view(&name, &run)))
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

fn view<R: Runner>(name: &str, run: &Run<R>) -> RunView {
    let opening = run.opening();

    RunView {
        name: name.to_owned(),
        workflow: opening.workflow.clone(),
        repo: opening.repo.clone(),
        subject: opening.subject.to_string(),
        state: run.state().to_owned(),
        status: run.status().clone(),
        since: moment(run.since()),
    }
}
