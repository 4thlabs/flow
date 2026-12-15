//! What the maintainer does.

use flow_api::{NewRun, Run as RunView, RunDetail, RunsServer};
use flow_core::journal::What;
use flow_core::run::Opening;
use flow_core::{Run, Runner};
use quoll::{Response, Result};

use crate::App;
use crate::utils::{refused, to_its_end};

impl RunsServer for App {
    async fn start(&self, new: NewRun) -> Result<Response<RunView>> {
        let app = self.clone();
        let opening = Opening {
            workflow: new.workflow,
            repo: new.repo,
            subject: new.subject,
            worktree: new.worktree.into(),
            language: self.language.clone(),
        };

        to_its_end(async move {
            let name = app.runs.start(opening).await.map_err(refused)?;
            let run = app.run(&name).await?;

            Ok(Response::new(view(&name, &run)))
        })
        .await
    }

    async fn list(&self) -> Result<Response<Vec<RunView>>> {
        let mut views = Vec::new();

        for name in self.runs.names() {
            views.push(view(&name, &*self.run(&name).await?));
        }

        Ok(Response::new(views))
    }

    async fn show(&self, name: String) -> Result<Response<RunDetail>> {
        let run = self.run(&name).await?;
        let last_report = run
            .entries()
            .into_iter()
            .rev()
            .find_map(|entry| match entry.what {
                What::Report { report } => Some(report),
                _ => None,
            });

        Ok(Response::new(RunDetail {
            run: view(&name, &run),
            last_report,
            worktree: run.opening().worktree.display().to_string(),
            folder: run.folder().display().to_string(),
        }))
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

    async fn restart(&self, name: String) -> Result<Response<RunView>> {
        let app = self.clone();

        to_its_end(async move {
            let mut run = app.run(&name).await?;

            run.restart().await.map_err(refused)?;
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
}

fn view<R: Runner>(name: &str, run: &Run<R>) -> RunView {
    let opening = run.opening();

    RunView {
        name: name.to_owned(),
        workflow: opening.workflow.clone(),
        repo: opening.repo.clone(),
        subject: opening.subject.clone(),
        state: run.state().to_owned(),
        status: run.status().clone(),
    }
}
