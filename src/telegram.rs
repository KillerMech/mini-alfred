//! Telegram bot: two-way chat with Alfred, reminder pings with buttons, quick commands.

use crate::app::{App, Household};
use crate::config::TelegramConfig;
use anyhow::{Result, anyhow};
use chrono::Duration;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

const API: &str = "https://api.telegram.org";

pub const HELP: &str = "<b>Alfred</b> — just talk to me normally:
• “weighed 211 this morning”
• “remind me to call the plumber Thu at 2pm”
• “add milk and eggs to groceries”
• “mow the lawn every Saturday”
• “finished the invoice”

Shortcuts:
/today — today's tasks
/plan — today's schedule (/plan tomorrow)
/lists — your checklists
/goals — goal progress
/done 3 — complete item 3 from /today
/checkin — end-of-day check-in now
/report — email me the briefing now
/help — this message";

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

static BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*(.+?)\*\*").unwrap());
static ITAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^\w*])\*([^\s*][^*]*?)\*").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]+)`").unwrap());
static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#+\s*(.+)$").unwrap());

/// Convert the model's light markdown into Telegram HTML.
pub fn md_to_html(text: &str) -> String {
    let t = esc(text);
    let t = BOLD.replace_all(&t, "<b>$1</b>");
    let t = ITAL.replace_all(&t, "$1<i>$2</i>");
    let t = CODE.replace_all(&t, "<code>$1</code>");
    HEAD.replace_all(&t, "<b>$1</b>").into_owned()
}

pub fn reminder_buttons(task_id: i64) -> Value {
    json!({"inline_keyboard": [[
        {"text": "✅ Done", "callback_data": format!("done:{task_id}")},
        {"text": "⏰ 1h", "callback_data": format!("snooze:{task_id}:60")},
        {"text": "🌅 Tomorrow", "callback_data": format!("tomorrow:{task_id}")},
    ]]})
}

pub fn block_buttons(block_id: i64) -> Value {
    json!({"inline_keyboard": [[
        {"text": "✅ Done", "callback_data": format!("bdone:{block_id}")},
        {"text": "⏭ Skip", "callback_data": format!("bskip:{block_id}")},
    ]]})
}

pub fn checkin_buttons(t: &crate::store::Task) -> Value {
    let id = t.id;
    let b = |text: &str, code: &str| json!({"text": text, "callback_data": format!("{code}:{id}")});
    let rows = match t.kind.as_str() {
        // Habits: it happened today or it didn't — the next one comes round on its own.
        "habit" => vec![vec![b("✅ Done", "ci_done"), b("⏭ Skip today", "ci_cancel")]],
        "todo" => vec![
            vec![b("✅ Done", "ci_done"), b("➡️ Tomorrow", "ci_tmrw")],
            vec![b("📋 Back on the list", "ci_back"), b("✖ Cancel", "ci_cancel")],
        ],
        _ => vec![
            vec![b("✅ Done", "ci_done"), b(if t.recur.is_some() { "⏭ Skip" } else { "✖ Cancel" }, "ci_cancel")],
            vec![b("➡️ Tomorrow", "ci_tmrw"), b("📅 In a week", "ci_week")],
        ],
    };
    json!({"inline_keyboard": rows})
}

/// Send the end-of-day check-in: a header, then one message per open item with Done / Push / Cancel buttons.
pub async fn send_checkin(app: &App, chat_id: Option<i64>) -> Result<usize> {
    let store = &app.store;
    let items = store.checkin_items(store.today())?;
    let done = store.agenda(None)?.done_today.len();
    if items.is_empty() {
        app.telegram.send_html(&format!("🌙 <b>Good evening, {}.</b>\n{done} item(s) seen to today, and nothing outstanding. A tidy day, if I may say so.", app.cfg.address), None, chat_id).await?;
        return Ok(0);
    }
    let shown = items.len().min(15);
    let mut head = format!("🌙 <b>Good evening, {}.</b>\n{done} item(s) seen to today; {} still outstanding. If you would be so kind as to tell me what became of each:", app.cfg.address, items.len());
    if items.len() > shown {
        head += &format!("\n<i>(showing the {shown} most important)</i>");
    }
    app.telegram.send_html(&head, None, chat_id).await?;
    let today = store.today().to_string();
    for t in items.iter().take(shown) {
        let mut line = format!("{} <b>{}</b>", t.area_icon.as_deref().unwrap_or("•"), esc(&t.title));
        let mut meta = vec![];
        if let Some(d) = t.due_date.as_deref().filter(|d| *d < today.as_str()) {
            meta.push(format!("overdue since {}", &d[5..]));
        }
        if let Some(r) = &t.recur_text { meta.push(format!("🔁 {r}")); }
        if crate::store::effective_weight(t) >= 0.8 { meta.push("important".into()); }
        if !meta.is_empty() { line += &format!("\n<i>{}</i>", meta.join(" · ")); }
        app.telegram.send_html(&line, Some(checkin_buttons(t)), chat_id).await?;
    }
    Ok(shown)
}

pub struct Telegram {
    cfg: TelegramConfig,
    http: reqwest::Client,
}

impl Telegram {
    pub fn new(cfg: TelegramConfig) -> Self {
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(80)).build().unwrap();
        Self { cfg, http }
    }

    pub fn enabled(&self) -> bool {
        !self.cfg.bot_token.is_empty()
    }

    pub(crate) async fn api(&self, method: &str, params: Value) -> Result<Value> {
        let r: Value = self
            .http
            .post(format!("{API}/bot{}/{method}", self.cfg.bot_token))
            .json(&params)
            .send()
            .await
            // reqwest errors carry the URL, which contains the bot token: never let it reach a log.
            .map_err(|e| anyhow!("telegram {method}: {}", e.without_url()))?
            .json()
            .await
            .map_err(|e| anyhow!("telegram {method}: {}", e.without_url()))?;
        if r["ok"].as_bool() != Some(true) {
            return Err(anyhow!("telegram {method}: {}", r["description"].as_str().unwrap_or("unknown error")));
        }
        Ok(r["result"].clone())
    }

    /// Send HTML to one chat (or every configured chat). Falls back to plain text if Telegram rejects the HTML.
    pub async fn send_html(&self, html: &str, buttons: Option<Value>, chat_id: Option<i64>) -> Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        let targets = chat_id.map(|c| vec![c]).unwrap_or_else(|| self.cfg.chat_ids.clone());
        for cid in targets {
            let body: String = html.chars().take(4000).collect();
            let mut p = json!({"chat_id": cid, "text": body, "parse_mode": "HTML", "link_preview_options": {"is_disabled": true}});
            if let Some(b) = &buttons {
                p["reply_markup"] = b.clone();
            }
            if let Err(e) = self.api("sendMessage", p.clone()).await {
                tracing::warn!("{e}; retrying as plain text");
                p.as_object_mut().unwrap().remove("parse_mode");
                self.api("sendMessage", p).await?;
            }
        }
        Ok(())
    }

    pub async fn send_md(&self, text: &str, chat_id: Option<i64>) -> Result<()> {
        self.send_html(&md_to_html(text), None, chat_id).await
    }

    // ------------------------------------------------------------ receiving

    pub async fn run(hh: Arc<Household>) {
        let tg = &hh.bot;
        if !tg.enabled() {
            tracing::info!("Telegram disabled (no bot_token)");
            return;
        }
        match tg.api("getMe", json!({})).await {
            Ok(me) => tracing::info!("Telegram bot @{} polling", me["username"].as_str().unwrap_or("?")),
            Err(e) => {
                tracing::error!("Telegram token rejected: {e}");
                return;
            }
        }
        let _ = tg
            .api("setMyCommands", json!({"commands": [
                {"command":"today","description":"Today's tasks"},
                {"command":"plan","description":"Today's schedule (or /plan tomorrow)"},
                {"command":"lists","description":"Checklists"},
                {"command":"goals","description":"Goal progress"},
                {"command":"checkin","description":"End-of-day check-in"},
                {"command":"report","description":"Email the briefing now"},
                {"command":"help","description":"How to talk to Alfred"},
            ]}))
            .await;
        let mut offset: i64 = hh.dir.kv_get("telegram_offset").unwrap_or(0);
        loop {
            let updates = match tg
                .api("getUpdates", json!({"offset": offset, "timeout": 60, "allowed_updates": ["message", "callback_query"]}))
                .await
            {
                Ok(Value::Array(u)) => u,
                Ok(_) => vec![],
                Err(e) => {
                    tracing::warn!("getUpdates: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    continue;
                }
            };
            for u in updates {
                offset = u["update_id"].as_i64().unwrap_or(offset) + 1;
                let _ = hh.dir.kv_set("telegram_offset", &offset);
                let hh = hh.clone();
                tokio::spawn(async move {
                    let r = if u.get("callback_query").is_some() {
                        on_callback(&hh, &u["callback_query"]).await
                    } else {
                        on_message(&hh, &u["message"]).await
                    };
                    if let Err(e) = r {
                        tracing::error!("telegram update failed: {e:#}");
                    }
                });
            }
        }
    }
}

/// A chat that isn't linked to a member yet: only `/link <code>` (from Settings in the web app) works.
async fn on_stranger(hh: &Arc<Household>, chat_id: i64, text: &str) -> Result<()> {
    let tg = &hh.bot;
    let (cmd, arg) = text.split_once(' ').unwrap_or((text, ""));
    if cmd.split('@').next() == Some("/link") {
        let key = format!("link:{}", arg.trim());
        let found: Option<(i64, i64)> = hh.dir.kv_get(&key);
        let now = chrono::Utc::now().timestamp();
        if let Some((uid, _)) = found.filter(|(_, exp)| *exp > now) {
            hh.dir.kv_del(&key)?;
            hh.dir.link_telegram(uid, Some(chat_id))?;
            hh.refresh(uid);
            let u = hh.dir.user(uid)?;
            tg.send_html(&format!("Very good, {}. This chat is now yours: reminders, your schedule and the evening check-in will come here. Just talk to me as you would to anyone. /help shows the shortcuts.", esc(&u.address)), None, Some(chat_id)).await?;
            tracing::info!("linked Telegram for {}", u.username);
        } else {
            tg.send_html("I'm afraid that code isn't valid, or has expired. Settings in the web app will give you a fresh one.", None, Some(chat_id)).await?;
        }
        return Ok(());
    }
    tracing::warn!("ignoring message from unlinked chat {chat_id}");
    if cmd.starts_with("/start") {
        tg.send_html("Good day. I serve the members of this household. To link this chat, open <b>Settings</b> in Alfred's web app and send me the code shown there, like <code>/link 123456</code>.", None, Some(chat_id)).await?;
    }
    Ok(())
}

async fn on_message(hh: &Arc<Household>, msg: &Value) -> Result<()> {
    let Some(chat_id) = msg["chat"]["id"].as_i64() else { return Ok(()) };
    let text = msg["text"].as_str().or(msg["caption"].as_str()).unwrap_or("").trim().to_string();
    let Some(app) = hh.app_by_chat(chat_id) else {
        return on_stranger(hh, chat_id, &text).await;
    };
    let app = &app;
    let tg = &app.telegram;
    if text.is_empty() {
        return Ok(());
    }
    let (cmd, arg) = text.split_once(' ').unwrap_or((&text, ""));
    let cmd = cmd.split('@').next().unwrap_or("").to_lowercase();
    let store = &app.store;
    match cmd.as_str() {
        "/start" | "/help" => tg.send_html(HELP, None, Some(chat_id)).await?,
        "/today" => tg.send_html(&today_text(app)?, None, Some(chat_id)).await?,
        "/lists" => tg.send_html(&lists_text(app)?, None, Some(chat_id)).await?,
        "/plan" | "/schedule" => {
            let date = crate::store::parse_date(Some(if arg.trim().is_empty() { "today" } else { arg.trim() }), store.today())
                .ok().flatten().and_then(|d| chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()).unwrap_or(store.today());
            tg.send_html(&plan_text(app, date)?, None, Some(chat_id)).await?
        }
        "/goals" => tg.send_html(&goals_text(app)?, None, Some(chat_id)).await?,
        "/done" if arg.trim().parse::<usize>().is_ok() => {
            let n: usize = arg.trim().parse().unwrap();
            let ids: Vec<i64> = store.kv_get("today_index").unwrap_or_default();
            match ids.get(n.wrapping_sub(1)) {
                Some(id) => tg.send_md(&store.complete_task(*id)?.1, Some(chat_id)).await?,
                None => tg.send_md("No item with that number — send /today first.", Some(chat_id)).await?,
            }
        }
        "/checkin" => {
            send_checkin(app, Some(chat_id)).await?;
        }
        "/report" => {
            tg.send_md("Putting your briefing together… 📬", Some(chat_id)).await?;
            let msg = match app.send_report("morning").await {
                Ok(_) => "Sent — check your inbox.".to_string(),
                Err(e) => format!("Couldn't send the email: {e}"),
            };
            tg.send_md(&msg, Some(chat_id)).await?;
        }
        _ => {
            let typing = {
                let app = app.clone();
                tokio::spawn(async move {
                    loop {
                        let _ = app.telegram.api("sendChatAction", json!({"chat_id": chat_id, "action": "typing"})).await;
                        tokio::time::sleep(std::time::Duration::from_millis(4500)).await;
                    }
                })
            };
            let result = app.agent.handle(&text, "telegram").await;
            typing.abort();
            match result {
                Ok(r) => tg.send_md(&r.reply, Some(chat_id)).await?,
                Err(e) => tg.send_md(&format!("Something went wrong: {e}"), Some(chat_id)).await?,
            }
        }
    }
    Ok(())
}

async fn on_callback(hh: &Arc<Household>, cq: &Value) -> Result<()> {
    let chat_id = cq["message"]["chat"]["id"].as_i64().unwrap_or(0);
    let Some(app) = hh.app_by_chat(chat_id) else { return Ok(()) };
    let app = &app;
    let tg = &app.telegram;
    let store = &app.store;
    let data = cq["data"].as_str().unwrap_or("");
    let parts: Vec<&str> = data.split(':').collect();
    // Suggestions from another member: accepting puts the item on this person's own list.
    let sg = match (parts[0], parts.get(1).and_then(|p| p.parse::<i64>().ok())) {
        ("sg_yes", Some(id)) => Some(crate::household::answer(&hh.dir, &hh.base.telegram, app.user.id, id, true).await),
        ("sg_no", Some(id)) => Some(crate::household::answer(&hh.dir, &hh.base.telegram, app.user.id, id, false).await),
        _ => None,
    };
    let outcome: Result<String> = if let Some(r) = sg { r } else { (|| {
        let id: i64 = parts.get(1).ok_or_else(|| anyhow!("bad button"))?.parse()?;
        Ok(match parts[0] {
            "done" => store.complete_task(id)?.1,
            "ci_done" => store.complete_task(id)?.1,
            "ci_tmrw" => store.push_task(id, store.today() + Duration::days(1))?.1,
            "ci_week" => store.push_task(id, store.today() + Duration::days(7))?.1,
            "ci_cancel" => store.cancel_task(id)?.1,
            "ci_back" => store.back_to_list(id)?.1,
            "bdone" => {
                let (b, msg) = store.set_block_status(id, "done")?;
                msg.unwrap_or_else(|| format!("✅ {} done.", b.title))
            }
            "bskip" => {
                let (b, _) = store.set_block_status(id, "skipped")?;
                format!("⏭ Skipped {}.", b.title)
            }
            "snooze" => {
                let mins = parts.get(2).and_then(|m| m.parse().ok()).unwrap_or(60);
                let t = store.snooze_task(id, Some(mins), None)?;
                format!("⏰ I'll remind you again at {}.", &t.remind_at.unwrap_or_default()[11..])
            }
            "tomorrow" => {
                let t = store.task(id)?;
                let hhmm = t.remind_at.as_deref().map(|r| r[11..16].to_string()).unwrap_or_else(|| "09:00".into());
                let when = format!("{} {hhmm}", store.today() + Duration::days(1));
                let t = store.snooze_task(id, None, Some(&when))?;
                format!("🌅 Moved to tomorrow, {}.", &t.remind_at.unwrap_or_default()[11..])
            }
            _ => "Unknown action".into(),
        })
    })() };
    let note = outcome.unwrap_or_else(|e| format!("Couldn't do that: {e}"));
    let _ = tg
        .api("answerCallbackQuery", json!({"callback_query_id": cq["id"], "text": note.chars().take(190).collect::<String>()}))
        .await;
    let original = cq["message"]["text"].as_str().unwrap_or("");
    let _ = tg
        .api("editMessageText", json!({"chat_id": chat_id, "message_id": cq["message"]["message_id"],
                                       "text": format!("{original}\n\n{note}")}))
        .await;
    Ok(())
}

// ------------------------------------------------------------ formatted views

pub fn today_text(app: &App) -> Result<String> {
    let store = &app.store;
    let ag = store.agenda(None)?;
    let mut index: Vec<i64> = vec![];
    let mut lines = vec![format!("<b>📋 {}</b>", store.today().format("%A, %B %-d"))];
    let mut block = |title: &str, items: &[crate::store::Task], late: bool, lines: &mut Vec<String>| {
        if items.is_empty() {
            return;
        }
        lines.push(format!("\n<b>{title}</b>"));
        for t in items {
            index.push(t.id);
            let when = t.due_time.as_ref().map(|x| format!(" · {x}")).unwrap_or_default();
            let was = if late { format!(" · was due {}", &t.due_date.as_deref().unwrap_or("")[5..]) } else { String::new() };
            let rep = match t.streak {
                Some(s) if s >= 2 => format!(" 🔥{s}"),
                _ if t.recur.is_some() => " 🔁".into(),
                _ => String::new(),
            };
            lines.push(format!("{}. {} {}{when}{was}{rep}", index.len(), t.area_icon.as_deref().unwrap_or("•"), esc(&t.title)));
        }
    };
    block("⚠️ Overdue", &ag.overdue, true, &mut lines);
    block("Today", &ag.today, false, &mut lines);
    if index.is_empty() {
        lines.push("\nNothing due today. A clear deck — pick something from the someday pile, or rest. ☕".into());
    }
    if !ag.done_today.is_empty() {
        lines.push(format!("\n<b>✅ Done today:</b> {}", ag.done_today.len()));
    }
    let unlogged: Vec<String> = store
        .metrics()?
        .into_iter()
        .filter(|m| m.remind_time.is_some() && !m.logged_today)
        .map(|m| esc(&m.name))
        .collect();
    if !unlogged.is_empty() {
        lines.push(format!("📏 Not logged yet: {}", unlogged.join(", ")));
    }
    if !index.is_empty() {
        lines.push("\n<i>Reply “/done 2” or just tell me what you finished.</i>".into());
    }
    store.kv_set("today_index", &index)?;
    Ok(lines.join("\n"))
}

pub fn plan_text(app: &App, date: chrono::NaiveDate) -> Result<String> {
    let day = app.store.day_schedule(date)?;
    let mut out = vec![format!("<b>🗓 {}</b>", date.format("%A, %B %-d"))];
    if day.blocks.is_empty() {
        out.push("\nNo schedule drafted yet. Say “plan my day” (or “plan my week”) and I'll draft one.".into());
        return Ok(out.join("\n"));
    }
    if !day.summary.is_empty() {
        out.push(format!("<i>{}</i>", esc(&day.summary)));
    }
    out.push(String::new());
    let now = app.store.now().format("%H:%M").to_string();
    let is_today = date == app.store.today();
    for b in &day.blocks {
        let mark = match b.status.as_str() {
            "done" => "✅",
            "skipped" => "⏭",
            _ if is_today && b.start <= now && now < b.end => "▶️",
            _ => match b.kind.as_str() {
                "meal" => "🍽", "break" => "☕", "habit" => "🔁", "focus" => "🎯", "admin" => "🗂", "anchor" => "📌", _ => "▫️",
            },
        };
        let label = crate::schedule::span_label(&b.start, &b.end);
        let title = if b.kind == "anchor" { format!("<b>{}</b>", esc(&b.title)) } else { esc(&b.title) };
        out.push(format!("{mark} <code>{label:<15}</code> {title}"));
    }
    if !day.unplaced.is_empty() {
        out.push(format!("\n⚠️ Didn't fit: {}", day.unplaced.iter().map(|t| esc(&t.title)).collect::<Vec<_>>().join(", ")));
    }
    if day.status == "draft" {
        out.push("\n<i>Draft — tell me what to change (“move the gym to 7”, “make Thursday lighter”).</i>".into());
    }
    Ok(out.join("\n"))
}

pub fn lists_text(app: &App) -> Result<String> {
    let lists = app.store.lists()?;
    if lists.is_empty() {
        return Ok("No lists yet. Try “add milk to groceries”.".into());
    }
    let mut out = vec![];
    for l in lists {
        let open: Vec<_> = l.items.iter().filter(|i| !i.checked).collect();
        out.push(format!("<b>{}</b> ({})", esc(&l.name), open.len()));
        out.extend(open.iter().take(30).map(|i| format!("  ☐ {}", esc(&i.text))));
    }
    Ok(out.join("\n"))
}

pub fn goals_text(app: &App) -> Result<String> {
    let goals = app.store.goals("active")?;
    if goals.is_empty() {
        return Ok("No goals yet. Tell me one — e.g. “I want to get to 195 lb by March”.".into());
    }
    let mut out = vec!["<b>🎯 Goals</b>".to_string()];
    for g in goals {
        let pct = g.pct.unwrap_or(0);
        let filled = ((pct as f64) / 10.0).round() as usize;
        let bar = "▰".repeat(filled) + &"▱".repeat(10 - filled.min(10));
        let mut line = format!("\n{} <b>{}</b>\n{bar} {pct}%", g.area_icon.as_deref().unwrap_or("•"), esc(&g.title));
        if let (Some(c), Some(t)) = (g.current, g.target_value) {
            line += &format!(" · now {c}{} → {t}", g.metric_unit.as_deref().unwrap_or(""));
        }
        if let Some(d) = g.days_left {
            line += &format!(" · {d} days left");
        }
        out.push(line);
    }
    Ok(out.join("\n"))
}
