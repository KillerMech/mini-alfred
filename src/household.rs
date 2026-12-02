//! The household: who lives here, how they log in, what they share, and the suggestions they pass
//! to one another.
//!
//! Each person has their own SQLite database (tasks, schedule, lists, journal…), so nothing is
//! visible to anyone else unless it is explicitly shared here. This small directory database holds
//! only accounts, sessions, shares and suggestions.

use crate::config::{Config, PlannerConfig, ScheduleConfig};
use crate::store::Store;
use anyhow::{Result, anyhow, bail};
use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    address TEXT NOT NULL DEFAULT 'ma''am',
    password_hash TEXT NOT NULL DEFAULT '',
    telegram_chat_id INTEGER UNIQUE,
    email TEXT NOT NULL DEFAULT '',
    db_path TEXT NOT NULL,
    settings TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    token TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL
);
-- kind: 'calendar' (ref = '') or 'list' (ref = the owner's list id)
CREATE TABLE IF NOT EXISTS shares (
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    grantee_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('calendar','list')),
    ref TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (owner_id, grantee_id, kind, ref)
);
CREATE TABLE IF NOT EXISTS suggestions (
    id INTEGER PRIMARY KEY,
    from_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    item TEXT NOT NULL DEFAULT '{}',          -- TaskInput JSON used if accepted
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','accepted','declined')),
    task_id INTEGER,                          -- the task created in the recipient's database
    created_at TEXT NOT NULL,
    answered_at TEXT
);
CREATE TABLE IF NOT EXISTS kv (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Per-person settings that used to live in config.toml.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub planner: PlannerConfig,
    pub schedule: ScheduleConfig,
}

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub address: String,
    pub telegram_chat_id: Option<i64>,
    pub email: String,
    #[serde(skip)]
    pub db_path: PathBuf,
    pub settings: Settings,
}

/// The public face of a member, as other members see it.
#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Share {
    pub owner_id: i64,
    pub grantee_id: i64,
    pub kind: String,
    #[serde(rename = "ref")]
    pub ref_: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub id: i64,
    pub from_id: i64,
    pub from_name: String,
    pub to_id: i64,
    pub to_name: String,
    pub title: String,
    pub notes: String,
    pub item: serde_json::Value,
    pub status: String,
    pub task_id: Option<i64>,
    pub created_at: String,
    pub answered_at: Option<String>,
}

pub struct Directory {
    conn: Mutex<Connection>,
    stores: Mutex<HashMap<i64, Arc<Store>>>,
    pub tz: Tz,
}

fn hash_password(pw: &str) -> Result<String> {
    Ok(Argon2::default().hash_password(pw.as_bytes()).map_err(|e| anyhow!("hashing password: {e}"))?.to_string())
}

fn user_row(r: &rusqlite::Row) -> rusqlite::Result<User> {
    let settings: String = r.get("settings")?;
    Ok(User {
        id: r.get("id")?,
        username: r.get("username")?,
        name: r.get("name")?,
        address: r.get("address")?,
        telegram_chat_id: r.get("telegram_chat_id")?,
        email: r.get("email")?,
        db_path: PathBuf::from(r.get::<_, String>("db_path")?),
        settings: serde_json::from_str(&settings).unwrap_or_default(),
    })
}

impl Directory {
    pub fn open(path: &Path, tz: Tz) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(30))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Mutex::new(conn), stores: Mutex::new(HashMap::new()), tz })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stamp(&self) -> String {
        chrono::Utc::now().with_timezone(&self.tz).format("%Y-%m-%d %H:%M").to_string()
    }

    /// The (shared, cached) store for one member's personal database.
    pub fn store_of(&self, uid: i64) -> Result<Arc<Store>> {
        if let Some(s) = self.stores.lock().unwrap().get(&uid) {
            return Ok(s.clone());
        }
        let u = self.user(uid)?;
        let store = Arc::new(Store::new(crate::db::open(&u.db_path)?, self.tz));
        Ok(self.stores.lock().unwrap().entry(uid).or_insert(store).clone())
    }

    // ----- users -----
    pub fn users(&self) -> Result<Vec<User>> {
        let db = self.db();
        let mut st = db.prepare("SELECT * FROM users ORDER BY id")?;
        Ok(st.query_map([], user_row)?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn user(&self, id: i64) -> Result<User> {
        self.db().query_row("SELECT * FROM users WHERE id=?1", [id], user_row).optional()?.ok_or_else(|| anyhow!("no such user"))
    }
    pub fn user_by_username(&self, username: &str) -> Result<Option<User>> {
        Ok(self.db().query_row("SELECT * FROM users WHERE username=?1", [username.trim()], user_row).optional()?)
    }
    pub fn user_by_chat(&self, chat_id: i64) -> Result<Option<User>> {
        Ok(self.db().query_row("SELECT * FROM users WHERE telegram_chat_id=?1", [chat_id], user_row).optional()?)
    }
    pub fn members(&self) -> Result<Vec<Member>> {
        Ok(self.users()?.into_iter().map(|u| Member { id: u.id, name: u.name }).collect())
    }

    /// Find another member by name or username ("Jane", "jane").
    pub fn member_named(&self, name: &str) -> Result<Option<User>> {
        let n = name.trim().to_lowercase();
        Ok(self.users()?.into_iter().find(|u| u.name.to_lowercase() == n || u.username.to_lowercase() == n
            || u.name.to_lowercase().split_whitespace().next() == Some(n.as_str())))
    }

    pub fn add_user(&self, username: &str, name: &str, address: &str, password: &str, db_path: &Path, settings: &Settings) -> Result<User> {
        let username = username.trim().to_lowercase();
        if username.is_empty() || !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') {
            bail!("usernames are letters, digits, '-', '_' or '.'");
        }
        if self.user_by_username(&username)?.is_some() {
            bail!("there is already a user called {username}");
        }
        self.db().execute(
            "INSERT INTO users(username,name,address,password_hash,db_path,settings,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![username, name.trim(), address.trim(), hash_password(password)?, db_path.to_string_lossy(),
                    serde_json::to_string(settings)?, self.stamp()],
        )?;
        let id = self.db().last_insert_rowid();
        self.user(id)
    }

    pub fn set_password(&self, uid: i64, password: &str) -> Result<()> {
        if password.chars().count() < 8 {
            bail!("passwords need at least 8 characters");
        }
        self.db().execute("UPDATE users SET password_hash=?1 WHERE id=?2", params![hash_password(password)?, uid])?;
        Ok(())
    }

    pub fn verify_password(&self, uid: i64, password: &str) -> bool {
        let hash: Option<String> = self.db().query_row("SELECT password_hash FROM users WHERE id=?1", [uid], |r| r.get(0)).ok();
        hash.is_some_and(|h| !h.is_empty() && Argon2::default().verify_password(password.as_bytes(), h.as_str()).is_ok())
    }

    pub fn update_profile(&self, uid: i64, name: Option<&str>, address: Option<&str>, email: Option<&str>) -> Result<User> {
        let db = self.db();
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
            db.execute("UPDATE users SET name=?1 WHERE id=?2", params![n, uid])?;
        }
        if let Some(a) = address.map(str::trim).filter(|a| !a.is_empty()) {
            db.execute("UPDATE users SET address=?1 WHERE id=?2", params![a, uid])?;
        }
        if let Some(e) = email {
            db.execute("UPDATE users SET email=?1 WHERE id=?2", params![e.trim(), uid])?;
        }
        drop(db);
        self.user(uid)
    }

    pub fn set_settings(&self, uid: i64, s: &Settings) -> Result<()> {
        self.db().execute("UPDATE users SET settings=?1 WHERE id=?2", params![serde_json::to_string(s)?, uid])?;
        Ok(())
    }

    pub fn link_telegram(&self, uid: i64, chat_id: Option<i64>) -> Result<()> {
        if let Some(c) = chat_id {
            self.db().execute("UPDATE users SET telegram_chat_id=NULL WHERE telegram_chat_id=?1", [c])?;
        }
        self.db().execute("UPDATE users SET telegram_chat_id=?1 WHERE id=?2", params![chat_id, uid])?;
        Ok(())
    }

    // ----- sessions -----
    pub fn create_session(&self, uid: i64) -> Result<String> {
        let token = crate::config::random_token(24);
        let db = self.db();
        db.execute("INSERT INTO sessions(token,user_id,created_at) VALUES(?1,?2,?3)", params![token, uid, self.stamp()])?;
        // Keep the 20 most recent sessions per person.
        db.execute(
            "DELETE FROM sessions WHERE user_id=?1 AND token NOT IN (SELECT token FROM sessions WHERE user_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 20)",
            [uid],
        )?;
        Ok(token)
    }
    pub fn session_user(&self, token: &str) -> Option<i64> {
        self.db().query_row("SELECT user_id FROM sessions WHERE token=?1", [token], |r| r.get(0)).optional().ok()?
    }
    pub fn end_session(&self, token: &str) -> Result<()> {
        self.db().execute("DELETE FROM sessions WHERE token=?1", [token])?;
        Ok(())
    }
    fn import_session(&self, token: &str, uid: i64) -> Result<()> {
        self.db().execute("INSERT OR IGNORE INTO sessions(token,user_id,created_at) VALUES(?1,?2,?3)", params![token, uid, self.stamp()])?;
        Ok(())
    }

    // ----- shares -----
    pub fn set_share(&self, owner: i64, grantee: i64, kind: &str, ref_: &str, on: bool) -> Result<()> {
        if owner == grantee {
            bail!("you can't share with yourself");
        }
        if !matches!(kind, "calendar" | "list") {
            bail!("can only share a calendar or a list");
        }
        self.user(grantee)?;
        let db = self.db();
        if on {
            db.execute("INSERT OR IGNORE INTO shares(owner_id,grantee_id,kind,ref) VALUES(?1,?2,?3,?4)", params![owner, grantee, kind, ref_])?;
        } else {
            db.execute("DELETE FROM shares WHERE owner_id=?1 AND grantee_id=?2 AND kind=?3 AND ref=?4", params![owner, grantee, kind, ref_])?;
        }
        Ok(())
    }
    fn shares_where(&self, clause: &str, id: i64) -> Result<Vec<Share>> {
        let db = self.db();
        let mut st = db.prepare(&format!("SELECT owner_id, grantee_id, kind, ref FROM shares WHERE {clause}=?1 ORDER BY owner_id, kind, ref"))?;
        Ok(st.query_map([id], |r| Ok(Share { owner_id: r.get(0)?, grantee_id: r.get(1)?, kind: r.get(2)?, ref_: r.get(3)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// What `owner` has shared with others.
    pub fn shares_from(&self, owner: i64) -> Result<Vec<Share>> {
        self.shares_where("owner_id", owner)
    }
    /// What others have shared with `grantee`.
    pub fn shares_to(&self, grantee: i64) -> Result<Vec<Share>> {
        self.shares_where("grantee_id", grantee)
    }
    pub fn can_see_calendar(&self, owner: i64, viewer: i64) -> bool {
        owner == viewer || self.shares_to(viewer).is_ok_and(|v| v.iter().any(|s| s.owner_id == owner && s.kind == "calendar"))
    }
    pub fn can_use_list(&self, owner: i64, list_id: i64, user: i64) -> bool {
        owner == user
            || self.shares_to(user).is_ok_and(|v| v.iter().any(|s| s.owner_id == owner && s.kind == "list" && s.ref_ == list_id.to_string()))
    }
    /// Forget shares of a list that no longer exists.
    pub fn drop_list_shares(&self, owner: i64, list_id: i64) -> Result<()> {
        self.db().execute("DELETE FROM shares WHERE owner_id=?1 AND kind='list' AND ref=?2", params![owner, list_id.to_string()])?;
        Ok(())
    }

    // ----- suggestions -----
    pub fn add_suggestion(&self, from: i64, to: i64, title: &str, notes: &str, item: &serde_json::Value) -> Result<Suggestion> {
        if from == to {
            bail!("a suggestion goes to someone else in the household");
        }
        self.user(to)?;
        self.db().execute(
            "INSERT INTO suggestions(from_id,to_id,title,notes,item,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![from, to, title.trim(), notes.trim(), item.to_string(), self.stamp()],
        )?;
        let id = self.db().last_insert_rowid();
        self.suggestion(id)
    }
    fn suggestions_where(&self, clause: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Suggestion>> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "SELECT s.*, f.name AS from_name, t.name AS to_name FROM suggestions s
             JOIN users f ON f.id=s.from_id JOIN users t ON t.id=s.to_id WHERE {clause} ORDER BY s.id DESC LIMIT 50"
        ))?;
        Ok(st.query_map(args, |r| {
            let item: String = r.get("item")?;
            Ok(Suggestion {
                id: r.get("id")?, from_id: r.get("from_id")?, from_name: r.get("from_name")?, to_id: r.get("to_id")?, to_name: r.get("to_name")?,
                title: r.get("title")?, notes: r.get("notes")?, item: serde_json::from_str(&item).unwrap_or_default(),
                status: r.get("status")?, task_id: r.get("task_id")?, created_at: r.get("created_at")?, answered_at: r.get("answered_at")?,
            })
        })?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn suggestion(&self, id: i64) -> Result<Suggestion> {
        self.suggestions_where("s.id=?1", &[&id])?.pop().ok_or_else(|| anyhow!("no such suggestion"))
    }
    /// Suggestions to `uid` still awaiting an answer, and recent ones `uid` made.
    pub fn suggestions_for(&self, uid: i64) -> Result<(Vec<Suggestion>, Vec<Suggestion>)> {
        Ok((self.suggestions_where("s.to_id=?1 AND s.status='pending'", &[&uid])?,
            self.suggestions_where("s.from_id=?1 AND s.created_at >= date('now','-14 days')", &[&uid])?))
    }
    pub fn answer_suggestion(&self, id: i64, accepted: bool, task_id: Option<i64>) -> Result<Suggestion> {
        let n = self.db().execute(
            "UPDATE suggestions SET status=?1, task_id=?2, answered_at=?3 WHERE id=?4 AND status='pending'",
            params![if accepted { "accepted" } else { "declined" }, task_id, self.stamp(), id],
        )?;
        if n == 0 {
            bail!("that suggestion has already been answered");
        }
        self.suggestion(id)
    }

    // ----- kv (household-wide: telegram offset, link codes) -----
    pub fn kv_get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let v: Option<String> = self.db().query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0)).optional().ok()??;
        serde_json::from_str(&v?).ok()
    }
    pub fn kv_set<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.db().execute(
            "INSERT INTO kv(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }
    pub fn kv_del(&self, key: &str) -> Result<()> {
        self.db().execute("DELETE FROM kv WHERE key=?1", [key])?;
        Ok(())
    }

    /// First run after upgrading from single-user Alfred: the config's owner becomes the first member,
    /// keeping their database, settings, password, Telegram chat, email and logged-in browsers.
    pub fn migrate_from_config(&self, cfg: &Config) -> Result<()> {
        if !self.users()?.is_empty() {
            return Ok(());
        }
        let username: String = cfg.name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let username = if username.is_empty() { "owner".to_string() } else { username };
        let password = if cfg.web.password.is_empty() { crate::config::random_token(12) } else { cfg.web.password.clone() };
        let settings = Settings { planner: cfg.planner.clone(), schedule: cfg.schedule.clone() };
        let u = self.add_user(&username, &cfg.name, &cfg.address, &password, &cfg.db_path, &settings)?;
        let email = if cfg.email.to.trim().is_empty() { &cfg.email.username } else { &cfg.email.to };
        self.update_profile(u.id, None, None, Some(email))?;
        if let Some(chat) = cfg.telegram.chat_ids.first() {
            self.link_telegram(u.id, Some(*chat))?;
        }
        let store = self.store_of(u.id)?;
        for token in store.kv_get::<Vec<String>>("web_sessions").unwrap_or_default() {
            self.import_session(&token, u.id)?;
        }
        if let Some(off) = store.kv_get::<i64>("telegram_offset") {
            self.kv_set("telegram_offset", &off)?;
        }
        tracing::info!("household created: {} is the first member (username {username})", cfg.name);
        Ok(())
    }
}

// ------------------------------------------------------------ suggestions between members

/// Send a Telegram message to one member (silently skipped if they haven't linked Telegram).
pub async fn notify(dir: &Directory, tg: &crate::config::TelegramConfig, uid: i64, html: &str, buttons: Option<serde_json::Value>) -> Result<()> {
    let Some(chat) = dir.user(uid)?.telegram_chat_id else { return Ok(()) };
    let one = crate::config::TelegramConfig { bot_token: tg.bot_token.clone(), chat_ids: vec![chat] };
    crate::telegram::Telegram::new(one).send_html(html, buttons, None).await
}

pub fn suggestion_buttons(id: i64) -> serde_json::Value {
    serde_json::json!({"inline_keyboard": [[
        {"text": "✅ I'll see to it", "callback_data": format!("sg_yes:{id}")},
        {"text": "✖ Not this time", "callback_data": format!("sg_no:{id}")},
    ]]})
}

fn when_text(item: &serde_json::Value) -> String {
    let d = item["due_date"].as_str().or(item["do_date"].as_str());
    let d = d.and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).map(|d| d.format("%a %-d %b").to_string());
    match (d, item["due_time"].as_str()) {
        (Some(d), Some(t)) => format!(" · {d}, {t}"),
        (Some(d), None) => format!(" · {d}"),
        (None, Some(t)) => format!(" · {t}"),
        _ => String::new(),
    }
}

/// Pass something along from one member to another. It is only a suggestion: nothing lands on the
/// recipient's list unless they accept.
pub async fn propose(dir: &Directory, tg: &crate::config::TelegramConfig, from: i64, to: i64, title: &str, notes: &str, item: &serde_json::Value)
    -> Result<Suggestion> {
    let s = dir.add_suggestion(from, to, title, notes, item)?;
    let recipient = dir.user(to)?;
    let esc = crate::telegram::esc;
    let mut msg = format!("🛎 Pardon the interruption, {}. {} wonders whether you might see to this:
<b>{}</b>{}",
                          esc(&recipient.address), esc(&s.from_name), esc(&s.title), when_text(&s.item));
    if !s.notes.is_empty() {
        msg += &format!("
<i>{}</i>", esc(&s.notes));
    }
    msg += "
Entirely your decision, of course.";
    if let Err(e) = notify(dir, tg, to, &msg, Some(suggestion_buttons(s.id))).await {
        tracing::warn!("couldn't deliver suggestion {}: {e:#}", s.id);
    }
    Ok(s)
}

/// The recipient accepts (the item is added to their own list) or declines; the proposer is told
/// either way. Returns a confirmation for the person answering.
pub async fn answer(dir: &Directory, tg: &crate::config::TelegramConfig, uid: i64, id: i64, accept: bool) -> Result<String> {
    let s = dir.suggestion(id)?;
    if s.to_id != uid {
        bail!("that suggestion isn't addressed to you");
    }
    if s.status != "pending" {
        bail!("already answered");
    }
    let me = dir.user(uid)?;
    let proposer = dir.user(s.from_id)?;
    let esc = crate::telegram::esc;
    if accept {
        let mut input: crate::store::TaskInput = serde_json::from_value(s.item.clone()).unwrap_or_default();
        input.title = Some(s.title.clone());
        if input.notes.as_deref().unwrap_or("").is_empty() && !s.notes.is_empty() {
            input.notes = Some(s.notes.clone());
        }
        let t = dir.store_of(uid)?.add_task(&input)?;
        dir.answer_suggestion(id, true, Some(t.id))?;
        let _ = notify(dir, tg, s.from_id, &format!("✅ {} has kindly agreed to see to <b>{}</b>, {}.", esc(&me.name), esc(&s.title), esc(&proposer.address)), None).await;
        Ok(format!("Very good, {}. “{}” is on your list.", me.address, s.title))
    } else {
        dir.answer_suggestion(id, false, None)?;
        let _ = notify(dir, tg, s.from_id, &format!("{} isn't able to take on <b>{}</b>, {}. It remains with you; shall I find a time for it?",
                                                    esc(&me.name), esc(&s.title), esc(&proposer.address)), None).await;
        Ok(format!("Quite all right, {}. I'll let {} know.", me.address, proposer.name))
    }
}

/// The config a member's Alfred runs with: the household's shared setup (model, bot, mail server)
/// with this person's name, address, settings, Telegram chat, email and database.
pub fn config_for(base: &Config, u: &User) -> Config {
    let mut c = base.clone();
    c.name = u.name.clone();
    c.address = u.address.clone();
    c.db_path = u.db_path.clone();
    c.planner = u.settings.planner.clone();
    c.schedule = u.settings.schedule.clone();
    c.telegram.chat_ids = u.telegram_chat_id.into_iter().collect();
    c.email.to = u.email.clone();
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> (Directory, tempdir::Tmp) {
        let t = tempdir::Tmp::new();
        let d = Directory::open(&t.path.join("household.db"), chrono_tz::America::Chicago).unwrap();
        (d, t)
    }

    mod tempdir {
        pub struct Tmp {
            pub path: std::path::PathBuf,
        }
        impl Tmp {
            pub fn new() -> Self {
                let path = std::env::temp_dir().join(format!("alfred-test-{}", crate::config::random_token(6)));
                std::fs::create_dir_all(&path).unwrap();
                Tmp { path }
            }
        }
        impl Drop for Tmp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.path);
            }
        }
    }

    #[test]
    fn members_are_isolated_and_share_only_what_they_choose() {
        let (d, t) = dir();
        let a = d.add_user("sam", "Sam", "sir", "password-a", &t.path.join("sam.db"), &Settings::default()).unwrap();
        let b = d.add_user("jo", "Jo", "ma'am", "password-b", &t.path.join("jo.db"), &Settings::default()).unwrap();
        assert!(d.verify_password(a.id, "password-a"));
        assert!(!d.verify_password(a.id, "password-b"));
        assert!(!d.verify_password(b.id, "password-a"));

        // Separate databases: Sam's list is invisible in Jo's store.
        let sa = d.store_of(a.id).unwrap();
        let sb = d.store_of(b.id).unwrap();
        sa.add_list_items("Groceries", &["milk".into()], None).unwrap();
        sa.add_list_items("Gift ideas", &["watch".into()], None).unwrap();
        assert!(sb.lists().unwrap().is_empty());

        // Sharing one list grants that list only.
        let groceries = sa.list_id("Groceries", false, None).unwrap();
        let gifts = sa.list_id("Gift ideas", false, None).unwrap();
        d.set_share(a.id, b.id, "list", &groceries.to_string(), true).unwrap();
        assert!(d.can_use_list(a.id, groceries, b.id));
        assert!(!d.can_use_list(a.id, gifts, b.id));
        assert!(!d.can_see_calendar(a.id, b.id));
        d.set_share(a.id, b.id, "calendar", "", true).unwrap();
        assert!(d.can_see_calendar(a.id, b.id));
        assert!(!d.can_see_calendar(b.id, a.id), "sharing is one-way");
        d.set_share(a.id, b.id, "calendar", "", false).unwrap();
        assert!(!d.can_see_calendar(a.id, b.id));

        // Sessions map to the right person.
        let tok = d.create_session(b.id).unwrap();
        assert_eq!(d.session_user(&tok), Some(b.id));
        d.end_session(&tok).unwrap();
        assert_eq!(d.session_user(&tok), None);

        // Suggestions wait for an answer and can only be answered once.
        let s = d.add_suggestion(a.id, b.id, "Pick up the dry cleaning", "", &serde_json::json!({})).unwrap();
        assert_eq!(d.suggestions_for(b.id).unwrap().0.len(), 1);
        d.answer_suggestion(s.id, false, None).unwrap();
        assert!(d.answer_suggestion(s.id, true, None).is_err());
        assert!(d.suggestions_for(b.id).unwrap().0.is_empty());
    }

    #[test]
    fn migration_keeps_the_owner() {
        let (d, t) = dir();
        let mut cfg = Config::default();
        cfg.name = "Sam".into();
        cfg.address = "sir".into();
        cfg.web.password = "old-web-password".into();
        cfg.db_path = t.path.join("alfred.db");
        cfg.telegram.chat_ids = vec![42];
        cfg.planner.day_start = "05:00".into();
        let s = Store::new(crate::db::open(&cfg.db_path).unwrap(), d.tz);
        s.kv_set("web_sessions", &vec!["tok123".to_string()]).unwrap();
        drop(s);
        d.migrate_from_config(&cfg).unwrap();
        let u = d.user_by_chat(42).unwrap().unwrap();
        assert_eq!((u.username.as_str(), u.address.as_str(), u.settings.planner.day_start.as_str()), ("sam", "sir", "05:00"));
        assert!(d.verify_password(u.id, "old-web-password"));
        assert_eq!(d.session_user("tok123"), Some(u.id));
        d.migrate_from_config(&cfg).unwrap(); // idempotent
        assert_eq!(d.users().unwrap().len(), 1);
    }
}
