//! Application state. `Household` is the server: the people who live here, the model and the bot.
//! `App` is one person's Alfred: their settings, database and conversation.

use crate::agent::Agent;
use crate::config::Config;
use crate::household::{Directory, User, config_for};
use crate::llm::Llm;
use crate::store::Store;
use crate::telegram::Telegram;
use crate::{mailer, reports};
use anyhow::Result;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct App {
    pub cfg: Config,
    pub user: User,
    pub store: Arc<Store>,
    pub llm: Arc<Llm>,
    pub agent: Agent,
    /// Sends to this person's Telegram chat by default.
    pub telegram: Telegram,
    pub dir: Arc<Directory>,
}

impl App {
    pub fn for_user(base: &Config, dir: Arc<Directory>, llm: Arc<Llm>, user: User) -> Result<Arc<Self>> {
        let cfg = config_for(base, &user);
        let store = dir.store_of(user.id)?;
        let agent = Agent {
            store: store.clone(), llm: llm.clone(), cfg: cfg.clone(), dir: dir.clone(), uid: user.id,
            turn: Default::default(), inflight: Default::default(), planned: Default::default(), added: Default::default(),
        };
        let telegram = Telegram::new(cfg.telegram.clone());
        Ok(Arc::new(Self { cfg, user, store, llm, agent, telegram, dir }))
    }

    /// A one-person Alfred on its own (tests and `alfred eval`): the config's owner, no household file.
    pub fn new(cfg: Config) -> Result<Arc<Self>> {
        let dir = Arc::new(Directory::open(std::path::Path::new(":memory:"), cfg.tz())?);
        dir.migrate_from_config(&cfg)?;
        let user = dir.users()?.remove(0);
        App::for_user(&cfg, dir, Arc::new(Llm::new(cfg.llm.clone())), user)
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

    /// Build, email and archive a report. Returns the subject. Without an email address the report
    /// is only archived (it shows under Reports).
    pub async fn send_report(&self, kind: &str) -> Result<String> {
        let r = self.build_report(kind).await?;
        if self.cfg.email.to.trim().is_empty() {
            self.store.save_report(kind, &r.subject, &r.html, false)?;
            tracing::info!("{kind} report for {} archived (no email address set)", self.user.username);
            return Ok(r.subject);
        }
        let result = mailer::send(&self.cfg.email, &r.subject, r.html.clone(), r.text.clone()).await;
        self.store.save_report(kind, &r.subject, &r.html, result.is_ok())?;
        result?;
        tracing::info!("sent {kind} report to {}: {}", self.user.username, r.subject);
        Ok(r.subject)
    }
}

pub struct Household {
    pub base: Config,
    pub dir: Arc<Directory>,
    pub llm: Arc<Llm>,
    /// The bot, for polling; it has no default chat.
    pub bot: Telegram,
    apps: Mutex<HashMap<i64, Arc<App>>>,
}

impl Household {
    pub fn open(base: Config) -> Result<Arc<Self>> {
        let path = base.db_path.parent().map(|p| p.join("household.db")).unwrap_or_else(|| "household.db".into());
        let dir = Arc::new(Directory::open(&path, base.tz())?);
        dir.migrate_from_config(&base)?;
        let llm = Arc::new(Llm::new(base.llm.clone()));
        let mut bot_cfg = base.telegram.clone();
        bot_cfg.chat_ids.clear();
        let bot = Telegram::new(bot_cfg);
        Ok(Arc::new(Self { base, dir, llm, bot, apps: Mutex::new(HashMap::new()) }))
    }

    /// One person's Alfred (built on first use, then kept).
    pub fn app(&self, uid: i64) -> Result<Arc<App>> {
        if let Some(a) = self.apps.lock().unwrap().get(&uid) {
            return Ok(a.clone());
        }
        let app = App::for_user(&self.base, self.dir.clone(), self.llm.clone(), self.dir.user(uid)?)?;
        Ok(self.apps.lock().unwrap().entry(uid).or_insert(app).clone())
    }

    /// Rebuild a person's Alfred after their profile or settings change.
    pub fn refresh(&self, uid: i64) {
        self.apps.lock().unwrap().remove(&uid);
    }

    pub fn apps(&self) -> Result<Vec<Arc<App>>> {
        self.dir.users()?.into_iter().map(|u| self.app(u.id)).collect()
    }

    pub fn app_by_chat(&self, chat_id: i64) -> Option<Arc<App>> {
        let u = self.dir.user_by_chat(chat_id).ok()??;
        self.app(u.id).ok()
    }
}
