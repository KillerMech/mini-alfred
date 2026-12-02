//! Shared application state.

use crate::agent::Agent;
use crate::config::Config;
use crate::llm::Llm;
use crate::store::Store;
use crate::telegram::Telegram;
use crate::{mailer, reports};
use anyhow::Result;
use std::sync::Arc;

pub struct App {
    pub cfg: Config,
    pub store: Arc<Store>,
    pub llm: Arc<Llm>,
    pub agent: Agent,
    pub telegram: Telegram,
}

impl App {
    pub fn new(cfg: Config) -> Result<Arc<Self>> {
        let conn = crate::db::open(&cfg.db_path)?;
        let store = Arc::new(Store::new(conn, cfg.tz()));
        let llm = Arc::new(Llm::new(cfg.llm.clone()));
        let agent = Agent { store: store.clone(), llm: llm.clone(), cfg: cfg.clone(), turn: Default::default(), inflight: Default::default(), planned: Default::default(), added: Default::default() };
        let telegram = Telegram::new(cfg.telegram.clone());
        Ok(Arc::new(Self { cfg, store, llm, agent, telegram }))
    }

    /// Link used in emails. Defaults to the Mac's Bonjour name, which resolves on the home network.
    pub fn web_url(&self) -> String {
        if !self.cfg.web.public_url.is_empty() {
            return self.cfg.web.public_url.clone();
        }
        let host = std::process::Command::new("scutil")
            .args(["--get", "LocalHostName"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| format!("{}.local", s.trim()))
            .filter(|s| s.len() > 6)
            .unwrap_or_else(|| "localhost".into());
        format!("http://{host}:{}", self.cfg.web.port)
    }

    pub fn planner(&self) -> crate::planner::Ctx<'_> {
        crate::planner::Ctx { store: &self.store, llm: &self.llm, cfg: &self.cfg }
    }

    pub async fn build_report(&self, kind: &str) -> Result<reports::Report> {
        reports::build(&self.store, &self.llm, &self.cfg.name, &self.cfg.address, kind, &self.web_url()).await
    }

    /// Build, email and archive a report. Returns the subject.
    pub async fn send_report(&self, kind: &str) -> Result<String> {
        let r = self.build_report(kind).await?;
        let result = mailer::send(&self.cfg.email, &r.subject, r.html.clone(), r.text.clone()).await;
        self.store.save_report(kind, &r.subject, &r.html, result.is_ok())?;
        result?;
        tracing::info!("sent {kind} report: {}", r.subject);
        Ok(r.subject)
    }
}
