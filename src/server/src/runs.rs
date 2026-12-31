//! What the maintainer does.

use flow_api::{Entry, NewRun, Parallel, Run as RunView, RunDetail, RunsServer};
use flow_core::channel::ChannelError;
use flow_core::journal::moment;
use flow_core::run::Opening;
use flow_core::{Channel, OpeningError, Run, Runner};
use http::StatusCode;
use quoll::{Error, Response, Result};

use crate::App;
use crate::utils::{kinds_of_points, no_run, refused, to_its_end};

impl RunsServer for App {
    async fn join(&self, terminal: String) -> Result<Response<Vec<String>>> {
        let failed = |error: ChannelError| Error::new(StatusCode::CONFLICT, error.to_string());
        let mut names = Vec::new();

        self.mail.join(terminal.trim()).await.map_err(failed)?;

        for news in self.runs.waiting().await {
            self.mail.tell(&news).await.map_err(failed)?;
            names.push(news.run);
        }

        Ok(Response::new(names))
    }

    async fn start(&self, new: NewRun) -> Result<Response<RunView>> {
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

    async fn parallel(&self) -> Result<Response<Parallel>> {
        Ok(Response::new(self.runs.parallel().await))
    }

    async fn set_parallel(&self, count: Option<u32>) -> Result<Response<Parallel>> {
        let app = self.clone();

        to_its_end(async move {
            let parallel = app.runs.set_parallel(count).await.map_err(refused)?;

            Ok(Response::new(parallel))
        })
        .await
    }

    async fn list(&self) -> Result<Response<Vec<RunView>>> {
        let mut views = Vec::new();

        // One cleaned meanwhile is no longer there.
        for name in self.runs.names() {
            if let Some(run) = self.runs.run(&name).await {
                views.push(view(&name, &run));
            }
        }

        Ok(Response::new(views))
    }

    async fn show(&self, name: String) -> Result<Response<RunDetail>> {
        let run = self.run(&name).await?;
        Ok(Response::new(RunDetail {
            run: view(&name, &run),
            last_report: run.last_report(),
            worktree: run.worktree().map(|path| path.display().to_string()),
            folder: run.folder().display().to_string(),
        }))
    }

    async fn journal(&self, name: String, points: Vec<String>) -> Result<Response<Vec<Entry>>> {
        kinds_of_points(&points)?;

        let journal = self.runs.journal(&name, &points).await;
        let entries = journal.ok_or_else(|| no_run(&name))?.map_err(refused)?;

        Ok(Response::new(entries))
    }

    async fn say(&self, name: String, words: String) -> Result<Response<RunView>> {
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

    async fn stop(&self, name: String) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.stop().await.map_err(refused)?;
            Ok(Response::new(view(&name, &run)))
        })
        .await
    }

    async fn clean(&self, name: String) -> Result<Response<String>> {
        let app = self.clone();

        to_its_end(async move {
            let cleaned = app.runs.clean(&name).await;
            let folder = cleaned.ok_or_else(|| no_run(&name))?.map_err(refused)?;

            Ok(Response::new(folder.display().to_string()))
        })
        .await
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
