//! Domain operations shared by the agent, the website, Telegram and the reports.

use crate::recur;
use anyhow::{Result, anyhow, bail};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use regex::Regex;
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex, MutexGuard};

pub const FMT_DT: &str = "%Y-%m-%d %H:%M";

// ---------------------------------------------------------------- parsing helpers

/// Accept YYYY-MM-DD plus today / tomorrow / weekday names. Empty → None.
pub fn parse_date(value: Option<&str>, today: NaiveDate) -> Result<Option<String>> {
    let Some(v) = value.map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty() && v != "none" && v != "null")
    else {
        return Ok(None);
    };
    if v == "today" {
        return Ok(Some(today.to_string()));
    }
    if v == "tomorrow" {
        return Ok(Some((today + Duration::days(1)).to_string()));
    }
    if let Some(i) = recur::DAYS.iter().position(|d| v.starts_with(d)) {
        let cur = today.weekday().num_days_from_monday() as i64;
        let mut delta = (i as i64 - cur).rem_euclid(7);
        if delta == 0 {
            delta = 7;
        }
        return Ok(Some((today + Duration::days(delta)).to_string()));
    }
    let head: String = v.chars().take(10).collect();
    let d = NaiveDate::parse_from_str(&head, "%Y-%m-%d").map_err(|_| anyhow!("bad date {v:?}, use YYYY-MM-DD"))?;
    Ok(Some(d.to_string()))
}

static TIME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,2})(?::(\d{2}))?(am|pm)?$").unwrap());
static PAREN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[\(\[].*?[\)\]]\s*").unwrap());

pub fn parse_time(value: Option<&str>) -> Result<Option<String>> {
    let Some(v) = value.map(|v| v.trim().to_lowercase().replace([' ', '.'], "")).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let c = TIME_RE.captures(&v).ok_or_else(|| anyhow!("bad time {v:?}, use HH:MM"))?;
    let mut h: u32 = c[1].parse()?;
    let m: u32 = c.get(2).map(|m| m.as_str().parse()).transpose()?.unwrap_or(0);
    match c.get(3).map(|x| x.as_str()) {
        Some("pm") if h < 12 => h += 12,
        Some("am") if h == 12 => h = 0,
        _ => {}
    }
    if h > 23 || m > 59 {
        bail!("bad time {v:?}");
    }
    Ok(Some(format!("{h:02}:{m:02}")))
}

pub fn parse_datetime(value: Option<&str>, today: NaiveDate) -> Result<Option<String>> {
    let Some(v) = value.map(|v| v.trim().replace('T', " ")).filter(|v| !v.is_empty()) else { return Ok(None) };
    let (d, t) = match v.split_once(' ') {
        Some((d, t)) => (d.to_string(), Some(t.to_string())),
        None => (v.clone(), None),
    };
    // Allow a bare time ("14:00") meaning today.
    if t.is_none() && (v.contains(':') || v.ends_with("am") || v.ends_with("pm")) {
        let t = parse_time(Some(&v))?.unwrap();
        return Ok(Some(format!("{today} {t}")));
    }
    let date = parse_date(Some(&d), today)?.ok_or_else(|| anyhow!("bad datetime {v:?}"))?;
    let time = parse_time(t.as_deref())?.unwrap_or_else(|| "09:00".into());
    Ok(Some(format!("{date} {time}")))
}

fn clean_metric_name(name: &str) -> String {
    let s = PAREN_RE.replace_all(name, " ").trim().to_string();
    if s.is_empty() { name.trim().to_string() } else { s }
}

fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------- types

#[derive(Debug, Clone, Serialize)]
pub struct Area {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub sort: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: i64,
    /// habit (recurring, flexible time) · task (set date & time) · todo (backlog; due_date is a deadline)
    pub kind: String,
    /// To-dos: the day it's intended to be done (set by Alfred or "do it Saturday"). Not a deadline.
    pub do_date: Option<String>,
    pub area_id: Option<i64>,
    pub goal_id: Option<i64>,
    pub title: String,
    pub notes: String,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub remind_at: Option<String>,
    pub reminded: bool,
    pub priority: i64,
    pub estimate_min: Option<i64>,
    /// Importance 0.0 (trivial) – 1.0 (vital). None = not yet weighted.
    pub weight: Option<f64>,
    pub recur: Option<String>,
    pub recur_text: Option<String>,
    pub status: String,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub area_color: Option<String>,
    pub goal: Option<String>,
    pub streak: Option<i64>,
}

/// Fields for creating or editing a task. For edits, `Some("")` clears a field.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskInput {
    /// habit | task | todo (inferred when absent).
    pub kind: Option<String>,
    /// To-dos: day intended to do it. "" clears.
    pub do_date: Option<String>,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub area: Option<String>,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub remind_at: Option<String>,
    pub priority: Option<i64>,
    pub recur: Option<String>,
    pub goal_id: Option<i64>,
    /// Estimated minutes; 0 clears.
    pub estimate_min: Option<i64>,
    /// Importance 0.0–1.0; negative clears (Alfred will re-weight it).
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoneItem {
    pub task_id: i64,
    pub title: String,
    pub recur: Option<String>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub done_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Agenda {
    pub date: String,
    pub overdue: Vec<Task>,
    pub today: Vec<Task>,
    pub upcoming: Vec<Task>,
    pub someday: Vec<Task>,
    pub done_today: Vec<DoneItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListItem {
    pub id: i64,
    pub list_id: i64,
    pub text: String,
    pub checked: bool,
    pub created_at: String,
    pub checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckList {
    pub id: i64,
    pub name: String,
    pub area_id: Option<i64>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub open: usize,
    pub items: Vec<ListItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricEntry {
    pub id: i64,
    pub metric_id: i64,
    pub value: f64,
    pub at: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Metric {
    pub id: i64,
    pub area_id: Option<i64>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub name: String,
    pub unit: String,
    pub direction: String,
    pub target: Option<f64>,
    pub remind_time: Option<String>,
    pub count: usize,
    pub latest: Option<f64>,
    pub latest_at: Option<String>,
    pub first: Option<f64>,
    pub first_at: Option<String>,
    pub change_total: Option<f64>,
    pub change_7d: Option<f64>,
    pub change_30d: Option<f64>,
    pub to_target: Option<f64>,
    pub pct_to_target: Option<i64>,
    pub logged_today: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MetricInput {
    pub name: Option<String>,
    pub unit: Option<String>,
    pub direction: Option<String>,
    pub target: Option<f64>,
    pub area: Option<String>,
    pub remind_time: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Goal {
    pub id: i64,
    pub area_id: Option<i64>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub area_color: Option<String>,
    pub title: String,
    pub why: String,
    pub target_date: Option<String>,
    pub status: String,
    pub metric_id: Option<i64>,
    pub metric: Option<String>,
    pub metric_unit: Option<String>,
    pub start_value: Option<f64>,
    pub target_value: Option<f64>,
    pub current: Option<f64>,
    pub progress: Option<i64>,
    pub pct: Option<i64>,
    pub days_left: Option<i64>,
    pub task_total: i64,
    pub task_done: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GoalInput {
    pub title: Option<String>,
    pub area: Option<String>,
    pub why: Option<String>,
    pub target_date: Option<String>,
    pub status: Option<String>,
    pub progress: Option<i64>,
    pub metric: Option<String>,
    pub target_value: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub id: i64,
    pub area_id: Option<i64>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub kind: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub id: i64,
    pub channel: String,
    pub role: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportMeta {
    pub id: i64,
    pub kind: String,
    pub subject: String,
    pub sent: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayCount {
    pub date: String,
    pub n: i64,
}

// ---------------------------------------------------------------- row mappers

const TASK_SELECT: &str = "SELECT t.*, a.name AS area, a.icon AS area_icon, a.color AS area_color, g.title AS goal
     FROM tasks t LEFT JOIN areas a ON a.id=t.area_id LEFT JOIN goals g ON g.id=t.goal_id";

fn task_row(r: &Row) -> rusqlite::Result<Task> {
    let recur: Option<String> = r.get("recur")?;
    Ok(Task {
        id: r.get("id")?,
        kind: r.get("kind")?,
        do_date: r.get("do_date")?,
        area_id: r.get("area_id")?,
        goal_id: r.get("goal_id")?,
        title: r.get("title")?,
        notes: r.get("notes")?,
        due_date: r.get("due_date")?,
        due_time: r.get("due_time")?,
        remind_at: r.get("remind_at")?,
        reminded: r.get::<_, i64>("reminded")? != 0,
        priority: r.get("priority")?,
        estimate_min: r.get("estimate_min")?,
        weight: r.get("weight")?,
        recur_text: recur.as_deref().map(recur::describe),
        recur,
        status: r.get("status")?,
        created_at: r.get("created_at")?,
        completed_at: r.get("completed_at")?,
        area: r.get("area")?,
        area_icon: r.get("area_icon")?,
        area_color: r.get("area_color")?,
        goal: r.get("goal")?,
        streak: None,
    })
}

fn item_row(r: &Row) -> rusqlite::Result<ListItem> {
    Ok(ListItem {
        id: r.get("id")?,
        list_id: r.get("list_id")?,
        text: r.get("text")?,
        checked: r.get::<_, i64>("checked")? != 0,
        created_at: r.get("created_at")?,
        checked_at: r.get("checked_at")?,
    })
}

fn entry_row(r: &Row) -> rusqlite::Result<MetricEntry> {
    Ok(MetricEntry {
        id: r.get("id")?,
        metric_id: r.get("metric_id")?,
        value: r.get("value")?,
        at: r.get("at")?,
        note: r.get("note")?,
    })
}

fn note_row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get("id")?,
        area_id: r.get("area_id")?,
        area: r.get("area")?,
        area_icon: r.get("area_icon")?,
        kind: r.get("kind")?,
        text: r.get("text")?,
        created_at: r.get("created_at")?,
    })
}

/// habit | task | todo. Explicit wins; otherwise a repeat rule without a set time is a habit,
/// anything with a set time is a task, and everything else is a to-do.
pub fn norm_task_kind(k: Option<&str>, has_rule: bool, has_time: bool) -> &'static str {
    match k.map(|s| s.trim().to_lowercase()).as_deref() {
        Some("habit") | Some("habits") | Some("routine") => "habit",
        Some("task") | Some("event") | Some("appointment") => "task",
        Some("todo") | Some("to-do") | Some("chore") | Some("project") => if has_rule { "habit" } else { "todo" },
        _ if has_time => "task",
        _ if has_rule => "habit",
        _ => "todo",
    }
}

/// Importance used for ranking: the task's weight, or a default from its priority flag.
pub fn effective_weight(t: &Task) -> f64 {
    t.weight.unwrap_or(match t.priority {
        1 => 0.8,
        3 => 0.2,
        _ => 0.5,
    })
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Empty string → None (used for "clear this field" in edits).
fn opt(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- store

pub struct Store {
    conn: Mutex<Connection>,
    pub tz: Tz,
}

impl Store {
    pub fn new(conn: Connection, tz: Tz) -> Self {
        Self { conn: Mutex::new(conn), tz }
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ----- time -----
    pub fn now(&self) -> NaiveDateTime {
        let n = Utc::now().with_timezone(&self.tz).naive_local();
        n.date().and_hms_opt(n.time().hour_(), n.time().minute_(), 0).unwrap()
    }
    pub fn today(&self) -> NaiveDate {
        self.now().date()
    }
    pub fn stamp(&self) -> String {
        self.now().format(FMT_DT).to_string()
    }

    // ----- kv -----
    pub fn kv_get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let v: Option<String> =
            self.db().query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0)).optional().ok()??;
        serde_json::from_str(&v?).ok()
    }
    pub fn kv_set<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.db().execute(
            "INSERT INTO kv(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    // ----- areas -----
    pub fn areas(&self) -> Result<Vec<Area>> {
        let db = self.db();
        let mut st = db.prepare("SELECT * FROM areas ORDER BY sort, name")?;
        let rows = st.query_map([], |r| {
            Ok(Area { id: r.get("id")?, name: r.get("name")?, icon: r.get("icon")?, color: r.get("color")?, sort: r.get("sort")? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn area_id(&self, name: Option<&str>) -> Result<Option<i64>> {
        let Some(n) = name.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
        if let Ok(id) = n.parse::<i64>() {
            return Ok(Some(id));
        }
        let db = self.db();
        let exact: Option<i64> =
            db.query_row("SELECT id FROM areas WHERE name=?1 COLLATE NOCASE", [n], |r| r.get(0)).optional()?;
        if exact.is_some() {
            return Ok(exact);
        }
        let prefix: String = n.chars().take(4).collect();
        Ok(db
            .query_row("SELECT id FROM areas WHERE name LIKE ?1 ORDER BY sort LIMIT 1", [format!("{prefix}%")], |r| r.get(0))
            .optional()?)
    }

    pub fn add_area(&self, name: &str, icon: &str, color: &str) -> Result<i64> {
        let db = self.db();
        let sort: i64 = db.query_row("SELECT COALESCE(MAX(sort),0) FROM areas", [], |r| r.get(0))?;
        db.execute(
            "INSERT INTO areas(name,icon,color,sort) VALUES(?1,?2,?3,?4)",
            params![name.trim(), if icon.is_empty() { "•" } else { icon }, if color.is_empty() { "#64748b" } else { color }, sort + 1],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_area(&self, id: i64, name: Option<&str>, icon: Option<&str>, color: Option<&str>) -> Result<()> {
        let db = self.db();
        if let Some(v) = name { db.execute("UPDATE areas SET name=?1 WHERE id=?2", params![v, id])?; }
        if let Some(v) = icon { db.execute("UPDATE areas SET icon=?1 WHERE id=?2", params![v, id])?; }
        if let Some(v) = color { db.execute("UPDATE areas SET color=?1 WHERE id=?2", params![v, id])?; }
        Ok(())
    }

    pub fn delete_area(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM areas WHERE id=?1", [id])?;
        Ok(())
    }

    // ----- tasks -----
    pub fn task(&self, id: i64) -> Result<Task> {
        self.db()
            .query_row(&format!("{TASK_SELECT} WHERE t.id=?1"), [id], task_row)
            .optional()?
            .ok_or_else(|| anyhow!("no task #{id}"))
    }

    fn tasks_where(&self, where_: &str, args: Vec<SqlValue>) -> Result<Vec<Task>> {
        let db = self.db();
        let sql = format!(
            "{TASK_SELECT} WHERE {where_} ORDER BY t.due_date IS NULL, t.due_date, t.due_time IS NULL, t.due_time, t.priority, t.id"
        );
        let mut st = db.prepare(&sql)?;
        let rows = st.query_map(params_from_iter(args), task_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_task(&self, input: &TaskInput) -> Result<Task> {
        let today = self.today();
        let title = opt(&input.title).ok_or_else(|| anyhow!("task needs a title"))?;
        let mut due = parse_date(opt(&input.due_date), today)?;
        let due_t = parse_time(opt(&input.due_time))?;
        let mut remind = parse_datetime(opt(&input.remind_at), today)?;
        let mut rule = recur::normalize(opt(&input.recur))?;
        let kind = norm_task_kind(opt(&input.kind), rule.is_some(), due_t.is_some());
        match kind {
            "habit" if rule.is_none() => rule = Some("daily".into()),
            "todo" => rule = None,
            _ => {}
        }
        let do_date = if kind == "todo" { parse_date(opt(&input.do_date), today)? } else { None };
        if let (Some(r), None) = (&remind, &due) {
            due = Some(r[..10].to_string());
        }
        if let (Some(rule), None) = (&rule, &due) {
            due = Some(recur::first_on_or_after(rule, today).to_string());
        }
        // Keep a repeating reminder in step with the first occurrence.
        if let (Some(_), Some(d), Some(r)) = (&rule, &due, &remind) {
            if &r[..10] < d.as_str() {
                remind = Some(format!("{d} {}", &r[11..16]));
            }
        }
        if let (Some(t), None, Some(d)) = (&due_t, &remind, &due) {
            remind = Some(format!("{d} {t}"));
        }
        let area_id = self.area_id(opt(&input.area))?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO tasks(title,notes,area_id,goal_id,due_date,due_time,remind_at,priority,recur,created_at,estimate_min,weight,kind,do_date)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    title,
                    input.notes.clone().unwrap_or_default(),
                    area_id,
                    input.goal_id.filter(|g| *g > 0),
                    due,
                    due_t,
                    remind,
                    input.priority.unwrap_or(2).clamp(1, 3),
                    rule,
                    self.stamp(),
                    input.estimate_min.filter(|m| *m > 0),
                    input.weight.filter(|w| *w >= 0.0).map(|w| w.clamp(0.0, 1.0)),
                    kind,
                    do_date
                ],
            )?;
            db.last_insert_rowid()
        };
        self.task(id)
    }

    pub fn update_task(&self, id: i64, input: &TaskInput) -> Result<Task> {
        let current = self.task(id)?;
        let today = self.today();
        let mut sets: Vec<(&str, SqlValue)> = vec![];
        let txt = |s: Option<String>| s.map(SqlValue::Text).unwrap_or(SqlValue::Null);
        if let Some(t) = opt(&input.title) {
            sets.push(("title", SqlValue::Text(t.into())));
        }
        if let Some(n) = &input.notes {
            sets.push(("notes", SqlValue::Text(n.clone())));
        }
        if input.area.is_some() {
            sets.push(("area_id", self.area_id(opt(&input.area))?.map(SqlValue::Integer).unwrap_or(SqlValue::Null)));
        }
        if input.due_date.is_some() {
            sets.push(("due_date", txt(parse_date(opt(&input.due_date), today)?)));
        }
        if input.due_time.is_some() {
            sets.push(("due_time", txt(parse_time(opt(&input.due_time))?)));
        }
        if input.remind_at.is_some() {
            sets.push(("remind_at", txt(parse_datetime(opt(&input.remind_at), today)?)));
            sets.push(("reminded", SqlValue::Integer(0)));
        }
        if let Some(p) = input.priority {
            sets.push(("priority", SqlValue::Integer(p.clamp(1, 3))));
        }
        if input.recur.is_some() {
            let rule = recur::normalize(opt(&input.recur))?;
            if let (Some(r), None, None) = (&rule, &current.due_date, &input.due_date) {
                sets.push(("due_date", SqlValue::Text(recur::first_on_or_after(r, today).to_string())));
            }
            sets.push(("recur", txt(rule)));
        }
        if let Some(k) = opt(&input.kind) {
            let rule_after = match &input.recur { Some(r) => !r.trim().is_empty(), None => current.recur.is_some() };
            let k = norm_task_kind(Some(k), rule_after, current.due_time.is_some());
            sets.push(("kind", SqlValue::Text(k.into())));
            if k == "habit" && !rule_after {
                sets.push(("recur", SqlValue::Text("daily".into())));
                if current.due_date.is_none() { sets.push(("due_date", SqlValue::Text(today.to_string()))); }
            }
            if k == "todo" && input.recur.is_none() { sets.push(("recur", SqlValue::Null)); }
        }
        if input.do_date.is_some() {
            sets.push(("do_date", txt(parse_date(opt(&input.do_date), today)?)));
        }
        if let Some(w) = input.weight {
            sets.push(("weight", if w >= 0.0 { SqlValue::Real((w.clamp(0.0, 1.0) * 100.0).round() / 100.0) } else { SqlValue::Null }));
        }
        if let Some(m) = input.estimate_min {
            sets.push(("estimate_min", if m > 0 { SqlValue::Integer(m) } else { SqlValue::Null }));
        }
        if let Some(g) = input.goal_id {
            sets.push(("goal_id", if g > 0 { SqlValue::Integer(g) } else { SqlValue::Null }));
        }
        if !sets.is_empty() {
            let cols = sets.iter().enumerate().map(|(i, (c, _))| format!("{c}=?{}", i + 1)).collect::<Vec<_>>().join(", ");
            let mut vals: Vec<SqlValue> = sets.into_iter().map(|(_, v)| v).collect();
            vals.push(SqlValue::Integer(id));
            let n = vals.len();
            self.db().execute(&format!("UPDATE tasks SET {cols} WHERE id=?{n}"), params_from_iter(vals))?;
        }
        self.task(id)
    }

    /// Complete a task. Recurring tasks advance to their next occurrence. Returns a friendly message.
    pub fn complete_task(&self, id: i64) -> Result<(Task, String)> {
        let t = self.task(id)?;
        if t.status != "open" {
            let msg = format!("“{}” was already {}.", t.title, t.status);
            return Ok((t, msg));
        }
        let now = self.stamp();
        self.db().execute(
            "INSERT INTO task_log(task_id,due_date,done_at) VALUES(?1,?2,?3)",
            params![id, t.due_date, now],
        )?;
        if let Some(rule) = &t.recur {
            let base = t.due_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or(self.today());
            let mut next = recur::next_after(rule, base);
            while t.kind == "habit" && next <= self.today() {
                next = recur::next_after(rule, next);
            }
            let remind = t.remind_at.as_ref().map(|r| format!("{next} {}", &r[11..16]));
            self.db().execute(
                "UPDATE tasks SET due_date=?1, remind_at=?2, reminded=0 WHERE id=?3",
                params![next.to_string(), remind, id],
            )?;
            self.mark_blocks_for_task(id, "done")?;
            let streak = self.streak(id)?;
            let extra = if streak >= 2 { format!(" 🔥 {streak} in a row!") } else { String::new() };
            let msg = format!("✅ “{}” done. Next: {}.{extra}", t.title, next.format("%a %b %-d"));
            return Ok((self.task(id)?, msg));
        }
        self.db().execute("UPDATE tasks SET status='done', completed_at=?1 WHERE id=?2", params![now, id])?;
        self.mark_blocks_for_task(id, "done")?;
        Ok((self.task(id)?, format!("✅ “{}” done.", t.title)))
    }

    pub fn set_task_status(&self, id: i64, status: &str) -> Result<Task> {
        let completed = if status == "open" { None } else { Some(self.stamp()) };
        self.db().execute("UPDATE tasks SET status=?1, completed_at=?2 WHERE id=?3", params![status, completed, id])?;
        self.task(id)
    }

    pub fn delete_task(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM tasks WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn snooze_task(&self, id: i64, minutes: Option<i64>, until: Option<&str>) -> Result<Task> {
        let t = self.task(id)?;
        let when = match until.filter(|s| !s.is_empty()) {
            Some(u) => parse_datetime(Some(u), self.today())?.unwrap(),
            None => (self.now() + Duration::minutes(minutes.unwrap_or(60))).format(FMT_DT).to_string(),
        };
        let due = match t.due_date {
            Some(d) if d.as_str() >= &when[..10] => d,
            _ => when[..10].to_string(),
        };
        self.db().execute(
            "UPDATE tasks SET remind_at=?1, reminded=0, due_date=?2 WHERE id=?3",
            params![when, due, id],
        )?;
        self.task(id)
    }

    pub fn streak(&self, task_id: i64) -> Result<i64> {
        let db = self.db();
        let mut st = db.prepare("SELECT missed FROM task_log WHERE task_id=?1 ORDER BY id DESC LIMIT 1000")?;
        let rows = st.query_map([task_id], |r| r.get::<_, i64>(0))?;
        let mut n = 0;
        for r in rows {
            if r? != 0 {
                break;
            }
            n += 1;
        }
        Ok(n)
    }

    /// Advance overdue habit-style and time-of-day recurring tasks (a 5:15pm pickup that passed is
    /// over, not overdue), recording the misses (breaks streaks).
    pub fn roll_habits(&self) -> Result<usize> {
        let today = self.today();
        let overdue = self.tasks_where(
            "t.status='open' AND t.recur IS NOT NULL AND t.due_date < ?1",
            vec![SqlValue::Text(today.to_string())],
        )?;
        let mut rolled = 0;
        for t in overdue {
            let rule = t.recur.clone().unwrap();
            if t.kind != "habit" && t.due_time.is_none() {
                continue;
            }
            let mut d = NaiveDate::parse_from_str(t.due_date.as_deref().unwrap(), "%Y-%m-%d")?;
            let db = self.db();
            while d < today {
                db.execute(
                    "INSERT INTO task_log(task_id,due_date,missed,done_at) VALUES(?1,?2,1,?3)",
                    params![t.id, d.to_string(), self.stamp()],
                )?;
                d = recur::next_after(&rule, d);
            }
            let remind = t.remind_at.as_ref().map(|r| format!("{d} {}", &r[11..16]));
            db.execute(
                "UPDATE tasks SET due_date=?1, remind_at=?2, reminded=0 WHERE id=?3",
                params![d.to_string(), remind, t.id],
            )?;
            rolled += 1;
        }
        Ok(rolled)
    }

    pub fn tasks(&self, status: &str, search: Option<&str>) -> Result<Vec<Task>> {
        match search.filter(|s| !s.is_empty()) {
            Some(q) => self.tasks_where(
                "t.status=?1 AND (t.title LIKE ?2 OR t.notes LIKE ?2)",
                vec![SqlValue::Text(status.into()), SqlValue::Text(format!("%{q}%"))],
            ),
            None => self.tasks_where("t.status=?1", vec![SqlValue::Text(status.into())]),
        }
    }

    pub fn recently_done(&self, limit: i64) -> Result<Vec<Task>> {
        let mut v = self.tasks_where("t.status='done'", vec![])?;
        v.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
        v.truncate(limit as usize);
        Ok(v)
    }

    pub fn agenda(&self, day: Option<NaiveDate>) -> Result<Agenda> {
        let day = day.unwrap_or(self.today());
        let iso = day.to_string();
        let week = (day + Duration::days(7)).to_string();
        let open = self.tasks("open", None)?;
        let (mut overdue, mut today, mut upcoming, mut someday) = (vec![], vec![], vec![], vec![]);
        for t in open {
            // A to-do belongs to the earlier of its planned day and its deadline.
            let key = match (t.kind.as_str(), t.do_date.as_deref(), t.due_date.as_deref()) {
                ("todo", Some(a), Some(b)) => Some(a.min(b).to_string()),
                ("todo", Some(a), None) => Some(a.to_string()),
                (_, _, d) => d.map(str::to_string),
            };
            match key.as_deref() {
                None => someday.push(t),
                Some(d) if d < iso.as_str() => overdue.push(t),
                Some(d) if d == iso => today.push(t),
                Some(d) if d <= week.as_str() => upcoming.push(t),
                _ => {}
            }
        }
        for t in today.iter_mut().chain(overdue.iter_mut()) {
            if t.recur.is_some() {
                t.streak = Some(self.streak(t.id)?);
            }
        }
        let done_today = {
            let db = self.db();
            let mut st = db.prepare(
                "SELECT t.id, t.title, t.recur, a.name, a.icon, l.done_at FROM task_log l
                 JOIN tasks t ON t.id=l.task_id LEFT JOIN areas a ON a.id=t.area_id
                 WHERE l.missed=0 AND substr(l.done_at,1,10)=?1 ORDER BY l.done_at",
            )?;
            st.query_map([&iso], |r| {
                Ok(DoneItem {
                    task_id: r.get(0)?,
                    title: r.get(1)?,
                    recur: r.get(2)?,
                    area: r.get(3)?,
                    area_icon: r.get(4)?,
                    done_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(Agenda { date: iso, overdue, today, upcoming, someday, done_today })
    }

    pub fn completions(&self, days: i64) -> Result<Vec<DayCount>> {
        let today = self.today();
        let start = (today - Duration::days(days - 1)).to_string();
        let db = self.db();
        let mut st = db.prepare(
            "SELECT substr(done_at,1,10) d, COUNT(*) FROM task_log WHERE missed=0 AND substr(done_at,1,10)>=?1 GROUP BY d",
        )?;
        let map: std::collections::HashMap<String, i64> =
            st.query_map([start], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((0..days)
            .rev()
            .map(|i| {
                let d = (today - Duration::days(i)).to_string();
                DayCount { n: *map.get(&d).unwrap_or(&0), date: d }
            })
            .collect())
    }

    /// Daily-style routines (vitamins, workouts) — where streaks are meaningful.
    pub fn habits(&self) -> Result<Vec<Task>> {
        let mut v = self.tasks_where("t.status='open' AND t.kind='habit'", vec![])?;
        for t in v.iter_mut() {
            t.streak = Some(self.streak(t.id)?);
        }
        Ok(v)
    }

    pub fn due_reminders(&self) -> Result<Vec<Task>> {
        self.tasks_where(
            "t.status='open' AND t.reminded=0 AND t.remind_at IS NOT NULL AND t.remind_at<=?1",
            vec![SqlValue::Text(self.stamp())],
        )
    }

    pub fn mark_reminded(&self, id: i64) -> Result<()> {
        self.db().execute("UPDATE tasks SET reminded=1 WHERE id=?1", [id])?;
        Ok(())
    }

    // ----- lists -----
    pub fn list_id(&self, name: &str, create: bool, area: Option<&str>) -> Result<i64> {
        let n = name.trim();
        let found: Option<i64> = {
            let db = self.db();
            match db.query_row("SELECT id FROM lists WHERE name=?1 COLLATE NOCASE", [n], |r| r.get(0)).optional()? {
                Some(id) => Some(id),
                None => db
                    .query_row("SELECT id FROM lists WHERE name LIKE ?1 LIMIT 1", [format!("%{n}%")], |r| r.get(0))
                    .optional()?,
            }
        };
        if let Some(id) = found {
            return Ok(id);
        }
        if !create {
            bail!("no list named {n:?}");
        }
        let area_id = self.area_id(area)?;
        let db = self.db();
        db.execute("INSERT INTO lists(name, area_id) VALUES(?1,?2)", params![title_case(n), area_id])?;
        Ok(db.last_insert_rowid())
    }

    pub fn add_list_items(&self, list: &str, items: &[String], area: Option<&str>) -> Result<(String, Vec<String>)> {
        let lid = self.list_id(list, true, area)?;
        let db = self.db();
        let name: String = db.query_row("SELECT name FROM lists WHERE id=?1", [lid], |r| r.get(0))?;
        let mut existing: Vec<String> = db
            .prepare("SELECT lower(text) FROM list_items WHERE list_id=?1 AND checked=0")?
            .query_map([lid], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut added = vec![];
        for it in items {
            let it = it.trim();
            if it.is_empty() || existing.contains(&it.to_lowercase()) {
                continue;
            }
            db.execute("INSERT INTO list_items(list_id,text,created_at) VALUES(?1,?2,?3)", params![lid, it, self.stamp()])?;
            existing.push(it.to_lowercase());
            added.push(it.to_string());
        }
        Ok((name, added))
    }

    pub fn check_list_items(&self, list: &str, items: &[String], checked: bool) -> Result<(Vec<String>, Vec<String>)> {
        let lid = self.list_id(list, false, None)?;
        let (mut changed, mut missing) = (vec![], vec![]);
        for it in items {
            let row: Option<(i64, String)> = self
                .db()
                .query_row(
                    "SELECT id, text FROM list_items WHERE list_id=?1 AND checked=?2 AND text LIKE ?3 LIMIT 1",
                    params![lid, if checked { 0 } else { 1 }, format!("%{}%", it.trim())],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match row {
                Some((id, text)) => {
                    self.set_item(id, checked)?;
                    changed.push(text);
                }
                None => missing.push(it.clone()),
            }
        }
        Ok((changed, missing))
    }

    pub fn set_item(&self, item_id: i64, checked: bool) -> Result<()> {
        let at = checked.then(|| self.stamp());
        self.db().execute(
            "UPDATE list_items SET checked=?1, checked_at=?2 WHERE id=?3",
            params![checked as i64, at, item_id],
        )?;
        Ok(())
    }

    pub fn edit_item(&self, item_id: i64, text: &str) -> Result<()> {
        self.db().execute("UPDATE list_items SET text=?1 WHERE id=?2", params![text.trim(), item_id])?;
        Ok(())
    }

    pub fn item_list_id(&self, item_id: i64) -> Result<i64> {
        self.db().query_row("SELECT list_id FROM list_items WHERE id=?1", [item_id], |r| r.get(0)).optional()?
            .ok_or_else(|| anyhow!("no such item"))
    }

    pub fn delete_item(&self, item_id: i64) -> Result<()> {
        self.db().execute("DELETE FROM list_items WHERE id=?1", [item_id])?;
        Ok(())
    }

    pub fn clear_checked(&self, list_id: i64) -> Result<()> {
        self.db().execute("DELETE FROM list_items WHERE list_id=?1 AND checked=1", [list_id])?;
        Ok(())
    }

    pub fn delete_list(&self, list_id: i64) -> Result<()> {
        self.db().execute("DELETE FROM lists WHERE id=?1", [list_id])?;
        Ok(())
    }

    pub fn lists(&self) -> Result<Vec<CheckList>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT l.id, l.name, l.area_id, a.name, a.icon FROM lists l LEFT JOIN areas a ON a.id=l.area_id ORDER BY l.name",
        )?;
        let mut lists: Vec<CheckList> = st
            .query_map([], |r| {
                Ok(CheckList {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    area_id: r.get(2)?,
                    area: r.get(3)?,
                    area_icon: r.get(4)?,
                    open: 0,
                    items: vec![],
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut st = db.prepare("SELECT * FROM list_items WHERE list_id=?1 ORDER BY checked, id")?;
        for l in lists.iter_mut() {
            l.items = st.query_map([l.id], item_row)?.collect::<rusqlite::Result<_>>()?;
            l.open = l.items.iter().filter(|i| !i.checked).count();
        }
        Ok(lists)
    }

    // ----- metrics -----
    pub fn metric_id(&self, name: &str) -> Result<i64> {
        if let Ok(id) = name.trim().parse::<i64>() {
            return Ok(id);
        }
        let n = clean_metric_name(name);
        let db = self.db();
        for (sql, arg) in [
            ("SELECT id FROM metrics WHERE name=?1 COLLATE NOCASE", n.clone()),
            ("SELECT id FROM metrics WHERE name LIKE ?1 LIMIT 1", format!("%{n}%")),
            ("SELECT id FROM metrics WHERE ?1 LIKE '%' || name || '%' ORDER BY length(name) DESC LIMIT 1", n.clone()),
        ] {
            if let Some(id) = db.query_row(sql, [&arg], |r| r.get(0)).optional()? {
                return Ok(id);
            }
        }
        bail!("no metric named {name:?}")
    }

    pub fn add_metric(&self, input: &MetricInput) -> Result<Metric> {
        let name = title_case(&clean_metric_name(opt(&input.name).ok_or_else(|| anyhow!("metric needs a name"))?));
        let dir = match opt(&input.direction) {
            Some(d @ ("up" | "down" | "none")) => d.to_string(),
            _ => "down".into(),
        };
        let area_id = self.area_id(opt(&input.area).or(Some("Health")))?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO metrics(name,unit,direction,target,area_id,remind_time,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    name,
                    input.unit.clone().unwrap_or_default(),
                    dir,
                    input.target,
                    area_id,
                    parse_time(opt(&input.remind_time))?,
                    self.stamp()
                ],
            )?;
            db.last_insert_rowid()
        };
        self.metric(id)
    }

    pub fn update_metric(&self, id: i64, input: &MetricInput) -> Result<Metric> {
        {
            let db = self.db();
            if let Some(v) = opt(&input.name) { db.execute("UPDATE metrics SET name=?1 WHERE id=?2", params![v, id])?; }
            if let Some(v) = &input.unit { db.execute("UPDATE metrics SET unit=?1 WHERE id=?2", params![v, id])?; }
            if let Some(v @ ("up" | "down" | "none")) = opt(&input.direction) {
                db.execute("UPDATE metrics SET direction=?1 WHERE id=?2", params![v, id])?;
            }
            if let Some(v) = input.target { db.execute("UPDATE metrics SET target=?1 WHERE id=?2", params![v, id])?; }
            if input.remind_time.is_some() {
                db.execute("UPDATE metrics SET remind_time=?1 WHERE id=?2", params![parse_time(opt(&input.remind_time))?, id])?;
            }
        }
        if input.area.is_some() {
            let a = self.area_id(opt(&input.area))?;
            self.db().execute("UPDATE metrics SET area_id=?1 WHERE id=?2", params![a, id])?;
        }
        self.metric(id)
    }

    pub fn delete_metric(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM metrics WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn log_metric(&self, name: &str, value: f64, at: Option<&str>, note: &str, unit: &str) -> Result<Metric> {
        let id = match self.metric_id(name) {
            Ok(id) => id,
            Err(_) => self
                .add_metric(&MetricInput { name: Some(name.into()), unit: Some(unit.into()), ..Default::default() })?
                .id,
        };
        let when = match at.filter(|s| !s.is_empty()) {
            Some(a) => parse_datetime(Some(a), self.today())?.unwrap(),
            None => self.stamp(),
        };
        self.db().execute(
            "INSERT INTO metric_entries(metric_id,value,at,note) VALUES(?1,?2,?3,?4)",
            params![id, value, when, note],
        )?;
        self.metric(id)
    }

    pub fn delete_entry(&self, entry_id: i64) -> Result<()> {
        self.db().execute("DELETE FROM metric_entries WHERE id=?1", [entry_id])?;
        Ok(())
    }

    pub fn metric_entries(&self, id: i64, days: Option<i64>) -> Result<Vec<MetricEntry>> {
        let start = days.map(|d| (self.today() - Duration::days(d)).to_string()).unwrap_or_default();
        let db = self.db();
        let mut st = db.prepare("SELECT * FROM metric_entries WHERE metric_id=?1 AND at>=?2 ORDER BY at, id")?;
        Ok(st.query_map(params![id, start], entry_row)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Metric with computed summary (latest, trend, distance to target).
    pub fn metric(&self, id: i64) -> Result<Metric> {
        let mut m = self
            .db()
            .query_row(
                "SELECT m.*, a.name AS area, a.icon AS area_icon FROM metrics m LEFT JOIN areas a ON a.id=m.area_id WHERE m.id=?1",
                [id],
                |r| {
                    Ok(Metric {
                        id: r.get("id")?,
                        area_id: r.get("area_id")?,
                        area: r.get("area")?,
                        area_icon: r.get("area_icon")?,
                        name: r.get("name")?,
                        unit: r.get("unit")?,
                        direction: r.get("direction")?,
                        target: r.get("target")?,
                        remind_time: r.get("remind_time")?,
                        ..Default::default()
                    })
                },
            )
            .optional()?
            .ok_or_else(|| anyhow!("no metric #{id}"))?;
        let entries = self.metric_entries(id, None)?;
        m.count = entries.len();
        let (Some(first), Some(latest)) = (entries.first(), entries.last()) else { return Ok(m) };
        m.latest = Some(latest.value);
        m.latest_at = Some(latest.at.clone());
        m.first = Some(first.value);
        m.first_at = Some(first.at.clone());
        m.change_total = Some(round2(latest.value - first.value));
        let ago = |days: i64| {
            let cutoff = (self.today() - Duration::days(days)).to_string();
            entries.iter().rev().find(|e| e.at[..10] <= *cutoff).map(|e| round2(latest.value - e.value))
        };
        m.change_7d = ago(7);
        m.change_30d = ago(30);
        if let Some(t) = m.target {
            m.to_target = Some(round2(t - latest.value));
            let span = t - first.value;
            m.pct_to_target = Some(if span.abs() < f64::EPSILON {
                100
            } else {
                (100.0 * (latest.value - first.value) / span).round().clamp(0.0, 100.0) as i64
            });
        }
        m.logged_today = latest.at[..10] == self.today().to_string();
        Ok(m)
    }

    pub fn metrics(&self) -> Result<Vec<Metric>> {
        let ids: Vec<i64> = self
            .db()
            .prepare("SELECT m.id FROM metrics m LEFT JOIN areas a ON a.id=m.area_id ORDER BY a.sort, m.name")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids.into_iter().map(|id| self.metric(id)).collect()
    }

    // ----- goals -----
    pub fn add_goal(&self, input: &GoalInput) -> Result<Goal> {
        let title = opt(&input.title).ok_or_else(|| anyhow!("goal needs a title"))?;
        let mut metric_id = None;
        let mut start = None;
        if let Some(mname) = opt(&input.metric) {
            let id = match self.metric_id(mname) {
                Ok(id) => id,
                Err(_) => {
                    self.add_metric(&MetricInput {
                        name: Some(mname.into()),
                        target: input.target_value,
                        area: input.area.clone().or(Some("Health".into())),
                        ..Default::default()
                    })?
                    .id
                }
            };
            let m = self.metric(id)?;
            if m.target.is_none() && input.target_value.is_some() {
                self.update_metric(id, &MetricInput { target: input.target_value, ..Default::default() })?;
            }
            metric_id = Some(id);
            start = m.latest;
        }
        let area_id = self.area_id(opt(&input.area))?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO goals(title,area_id,why,target_date,metric_id,start_value,target_value,progress,created_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    title,
                    area_id,
                    input.why.clone().unwrap_or_default(),
                    parse_date(opt(&input.target_date), self.today())?,
                    metric_id,
                    start,
                    input.target_value,
                    input.progress,
                    self.stamp()
                ],
            )?;
            db.last_insert_rowid()
        };
        self.goal(id)
    }

    pub fn update_goal(&self, id: i64, input: &GoalInput) -> Result<Goal> {
        {
            let db = self.db();
            if let Some(v) = opt(&input.title) { db.execute("UPDATE goals SET title=?1 WHERE id=?2", params![v, id])?; }
            if let Some(v) = &input.why { db.execute("UPDATE goals SET why=?1 WHERE id=?2", params![v, id])?; }
            if input.target_date.is_some() {
                db.execute(
                    "UPDATE goals SET target_date=?1 WHERE id=?2",
                    params![parse_date(opt(&input.target_date), self.today())?, id],
                )?;
            }
            if let Some(p) = input.progress {
                db.execute("UPDATE goals SET progress=?1 WHERE id=?2", params![p.clamp(0, 100), id])?;
            }
            if let Some(v) = input.target_value {
                db.execute("UPDATE goals SET target_value=?1 WHERE id=?2", params![v, id])?;
            }
            if let Some(s @ ("active" | "done" | "paused" | "dropped")) = opt(&input.status) {
                let at = (s == "done").then(|| self.stamp());
                db.execute("UPDATE goals SET status=?1, completed_at=?2 WHERE id=?3", params![s, at, id])?;
            }
        }
        if input.area.is_some() {
            let a = self.area_id(opt(&input.area))?;
            self.db().execute("UPDATE goals SET area_id=?1 WHERE id=?2", params![a, id])?;
        }
        self.goal(id)
    }

    pub fn delete_goal(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM goals WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn goal(&self, id: i64) -> Result<Goal> {
        let mut g = self
            .db()
            .query_row(
                "SELECT g.*, a.name AS area, a.icon AS area_icon, a.color AS area_color, m.name AS metric, m.unit AS metric_unit,
                   (SELECT COUNT(*) FROM tasks WHERE goal_id=g.id AND status!='dropped') AS task_total,
                   (SELECT COUNT(*) FROM tasks WHERE goal_id=g.id AND status='done') AS task_done
                 FROM goals g LEFT JOIN areas a ON a.id=g.area_id LEFT JOIN metrics m ON m.id=g.metric_id WHERE g.id=?1",
                [id],
                |r| {
                    Ok(Goal {
                        id: r.get("id")?,
                        area_id: r.get("area_id")?,
                        area: r.get("area")?,
                        area_icon: r.get("area_icon")?,
                        area_color: r.get("area_color")?,
                        title: r.get("title")?,
                        why: r.get("why")?,
                        target_date: r.get("target_date")?,
                        status: r.get("status")?,
                        metric_id: r.get("metric_id")?,
                        metric: r.get("metric")?,
                        metric_unit: r.get("metric_unit")?,
                        start_value: r.get("start_value")?,
                        target_value: r.get("target_value")?,
                        current: None,
                        progress: r.get("progress")?,
                        pct: None,
                        days_left: None,
                        task_total: r.get("task_total")?,
                        task_done: r.get("task_done")?,
                        created_at: r.get("created_at")?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| anyhow!("no goal #{id}"))?;
        if let Some(mid) = g.metric_id {
            let m = self.metric(mid)?;
            g.current = m.latest;
            if g.target_value.is_none() {
                g.target_value = m.target;
            }
            if g.start_value.is_none() && m.first.is_some() {
                g.start_value = m.latest;
                self.db().execute("UPDATE goals SET start_value=?1 WHERE id=?2", params![m.latest, id])?;
            }
            if let (Some(t), Some(s), Some(c)) = (g.target_value, g.start_value, g.current) {
                if (t - s).abs() > f64::EPSILON {
                    g.pct = Some((100.0 * (c - s) / (t - s)).round().clamp(0.0, 100.0) as i64);
                }
            }
        }
        if g.pct.is_none() {
            g.pct = g.progress;
        }
        if g.pct.is_none() && g.task_total > 0 {
            g.pct = Some((100 * g.task_done) / g.task_total);
        }
        g.days_left = g
            .target_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|d| (d - self.today()).num_days());
        Ok(g)
    }

    pub fn goals(&self, status: &str) -> Result<Vec<Goal>> {
        let ids: Vec<i64> = self
            .db()
            .prepare(
                "SELECT g.id FROM goals g LEFT JOIN areas a ON a.id=g.area_id WHERE g.status=?1
                 ORDER BY a.sort, g.target_date IS NULL, g.target_date",
            )?
            .query_map([status], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids.into_iter().map(|id| self.goal(id)).collect()
    }

    // ----- notes -----
    pub fn add_note(&self, text: &str, kind: &str, area: Option<&str>) -> Result<Note> {
        let kind = if matches!(kind, "note" | "journal" | "win") { kind } else { "note" };
        let area_id = self.area_id(area)?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO notes(text,kind,area_id,created_at) VALUES(?1,?2,?3,?4)",
                params![text.trim(), kind, area_id, self.stamp()],
            )?;
            db.last_insert_rowid()
        };
        Ok(self.notes(None, None, 1000)?.into_iter().find(|n| n.id == id).unwrap())
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM notes WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn notes(&self, kind: Option<&str>, days: Option<i64>, limit: i64) -> Result<Vec<Note>> {
        let since = days.map(|d| (self.today() - Duration::days(d)).to_string()).unwrap_or_default();
        let db = self.db();
        let mut st = db.prepare(
            "SELECT n.*, a.name AS area, a.icon AS area_icon FROM notes n LEFT JOIN areas a ON a.id=n.area_id
             WHERE (?1 IS NULL OR n.kind=?1) AND n.created_at>=?2 ORDER BY n.created_at DESC, n.id DESC LIMIT ?3",
        )?;
        Ok(st.query_map(params![kind, since, limit], note_row)?.collect::<rusqlite::Result<_>>()?)
    }

    // ----- chat log -----
    pub fn log_message(&self, channel: &str, role: &str, content: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO messages(channel,role,content,created_at) VALUES(?1,?2,?3,?4)",
            params![channel, role, content, self.stamp()],
        )?;
        Ok(())
    }

    pub fn recent_messages(&self, limit: i64, hours: i64) -> Result<Vec<Message>> {
        let since = (self.now() - Duration::hours(hours)).format(FMT_DT).to_string();
        let db = self.db();
        let mut st = db.prepare("SELECT * FROM messages WHERE created_at>=?1 ORDER BY id DESC LIMIT ?2")?;
        let mut v: Vec<Message> = st
            .query_map(params![since, limit], |r| {
                Ok(Message {
                    id: r.get("id")?,
                    channel: r.get("channel")?,
                    role: r.get("role")?,
                    content: r.get("content")?,
                    created_at: r.get("created_at")?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        v.reverse();
        Ok(v)
    }

    // ----- reports -----
    pub fn save_report(&self, kind: &str, subject: &str, html: &str, sent: bool) -> Result<i64> {
        let db = self.db();
        db.execute(
            "INSERT INTO reports(kind,subject,html,sent,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![kind, subject, html, sent as i64, self.stamp()],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn reports(&self, limit: i64) -> Result<Vec<ReportMeta>> {
        let db = self.db();
        let mut st = db.prepare("SELECT id,kind,subject,sent,created_at FROM reports ORDER BY id DESC LIMIT ?1")?;
        Ok(st
            .query_map([limit], |r| {
                Ok(ReportMeta {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    subject: r.get(2)?,
                    sent: r.get::<_, i64>(3)? != 0,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn report_html(&self, id: i64) -> Result<String> {
        Ok(self.db().query_row("SELECT html FROM reports WHERE id=?1", [id], |r| r.get(0))?)
    }

    // ----- importance & end-of-day check-in -----

    pub fn set_estimate(&self, id: i64, m: i64) -> Result<()> {
        self.db().execute("UPDATE tasks SET estimate_min=?1 WHERE id=?2 AND estimate_min IS NULL", params![m.clamp(5, 480), id])?;
        Ok(())
    }

    pub fn set_weight(&self, id: i64, w: f64) -> Result<()> {
        self.db().execute("UPDATE tasks SET weight=?1 WHERE id=?2", params![(w.clamp(0.0, 1.0) * 100.0).round() / 100.0, id])?;
        Ok(())
    }

    pub fn unweighted(&self, limit: usize) -> Result<Vec<Task>> {
        // Missing importance, or a habit/to-do without a time estimate (the planner needs one).
        let mut v = self.tasks_where("t.status='open' AND (t.weight IS NULL OR (t.estimate_min IS NULL AND t.kind!='task'))", vec![])?;
        v.truncate(limit);
        Ok(v)
    }

    /// Open tasks that belonged to `day` and still aren't done: due that day or earlier, or on that day's schedule.
    pub fn checkin_items(&self, day: NaiveDate) -> Result<Vec<Task>> {
        let iso = day.to_string();
        let mut items = self.tasks_where(
            "t.status='open' AND ((t.kind!='todo' AND t.due_date IS NOT NULL AND t.due_date<=?1)
               OR (t.kind='todo' AND (t.do_date<=?1 OR t.due_date<=?1))
               OR t.id IN (SELECT task_id FROM schedule_blocks WHERE date=?1 AND task_id IS NOT NULL AND status!='done'))",
            vec![SqlValue::Text(iso)],
        )?;
        items.sort_by(|a, b| effective_weight(b).total_cmp(&effective_weight(a)));
        Ok(items)
    }

    /// Move a task (or this occurrence of a recurring task) to a later date, keeping its reminder time.
    pub fn push_task(&self, id: i64, to: NaiveDate) -> Result<(Task, String)> {
        let t = self.task(id)?;
        if t.kind == "todo" {
            self.db().execute("UPDATE tasks SET do_date=?1 WHERE id=?2", params![to.to_string(), id])?;
            self.mark_blocks_for_task(id, "skipped")?;
            let when = if to == self.today() + Duration::days(1) { "tomorrow".to_string() } else { to.format("%a %b %-d").to_string() };
            return Ok((self.task(id)?, format!("➡️ “{}” planned for {when}.", t.title)));
        }
        let remind = t.remind_at.as_ref().map(|r| format!("{to} {}", &r[11..16]));
        self.db().execute(
            "UPDATE tasks SET due_date=?1, remind_at=?2, reminded=0 WHERE id=?3",
            params![to.to_string(), remind, id],
        )?;
        self.mark_blocks_for_task(id, "skipped")?;
        let when = if to == self.today() + Duration::days(1) { "tomorrow".to_string() } else { to.format("%a %b %-d").to_string() };
        Ok((self.task(id)?, format!("➡️ “{}” moved to {when}.", t.title)))
    }

    /// To-do back on the list: no particular day; Alfred will find it another slot.
    pub fn back_to_list(&self, id: i64) -> Result<(Task, String)> {
        let t = self.task(id)?;
        self.db().execute("UPDATE tasks SET do_date=NULL WHERE id=?1", [id])?;
        self.mark_blocks_for_task(id, "skipped")?;
        Ok((self.task(id)?, format!("📋 “{}” is back on the list — I'll find it another slot.", t.title)))
    }

    /// Cancel: a one-off task is dropped; a recurring task skips just this occurrence (and keeps its schedule).
    pub fn cancel_task(&self, id: i64) -> Result<(Task, String)> {
        let t = self.task(id)?;
        self.mark_blocks_for_task(id, "skipped")?;
        let Some(rule) = t.recur.clone() else {
            let t = self.set_task_status(id, "dropped")?;
            return Ok((t.clone(), format!("✖ “{}” cancelled.", t.title)));
        };
        let base = t.due_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or(self.today());
        self.db().execute(
            "INSERT INTO task_log(task_id,due_date,missed,done_at) VALUES(?1,?2,1,?3)",
            params![id, base.to_string(), self.stamp()],
        )?;
        let mut next = recur::next_after(&rule, base);
        while next <= self.today() {
            next = recur::next_after(&rule, next);
        }
        let remind = t.remind_at.as_ref().map(|r| format!("{next} {}", &r[11..16]));
        self.db().execute(
            "UPDATE tasks SET due_date=?1, remind_at=?2, reminded=0 WHERE id=?3",
            params![next.to_string(), remind, id],
        )?;
        Ok((self.task(id)?, format!("⏭ Skipped “{}” this time. Next: {}.", t.title, next.format("%a %b %-d"))))
    }

    /// Update today's (and earlier) planned blocks for a task after it's resolved elsewhere.
    pub fn mark_blocks_for_task(&self, task_id: i64, status: &str) -> Result<()> {
        self.db().execute(
            "UPDATE schedule_blocks SET status=?1 WHERE task_id=?2 AND status='planned' AND date<=?3",
            params![status, task_id, self.today().to_string()],
        )?;
        Ok(())
    }

    // ----- snapshot for the model -----
    /// Compact plain-text picture of the user's world, for the model's context.
    pub fn snapshot(&self) -> Result<String> {
        let ag = self.agenda(None)?;
        let mut out: Vec<String> = vec![];
        let fmt = |t: &Task| {
            let mut s = format!("  #{} {} ({})", t.id, t.title, if t.kind == "todo" { "to-do" } else { t.kind.as_str() });
            if let Some(a) = &t.area { s += &format!(" [{a}]"); }
            if let Some(d) = &t.do_date { s += &format!(" planned for {d}"); }
            if let Some(d) = &t.due_date {
                s += &format!(" {} {d}", if t.kind == "todo" { "deadline" } else if t.kind == "habit" { "next" } else { "on" });
                if let Some(tm) = &t.due_time { s += &format!(" {tm}"); }
            }
            if let Some(r) = &t.remind_at { s += &format!(" remind {r}"); }
            if let Some(r) = &t.recur { s += &format!(" repeats {r}"); }
            if t.priority == 1 { s += " HIGH"; }
            if let Some(m) = t.estimate_min { s += &format!(" ~{m}min"); }
            if let Some(w) = t.weight { s += &format!(" w{w:.2}"); }
            s
        };
        for (label, items) in [("OVERDUE", &ag.overdue), ("DUE TODAY", &ag.today), ("NEXT 7 DAYS", &ag.upcoming), ("TO-DO BACKLOG (no date)", &ag.someday)] {
            if !items.is_empty() {
                out.push(format!("{label}:"));
                out.extend(items.iter().take(30).map(fmt));
            }
        }
        if !ag.done_today.is_empty() {
            out.push(format!("DONE TODAY: {}", ag.done_today.iter().map(|d| d.title.as_str()).collect::<Vec<_>>().join("; ")));
        }
        let goals = self.goals("active")?;
        if !goals.is_empty() {
            out.push("ACTIVE GOALS:".into());
            for g in goals {
                let mut s = format!("  goal#{} {} [{}]", g.id, g.title, g.area.as_deref().unwrap_or("-"));
                if let Some(p) = g.pct { s += &format!(" {p}%"); }
                if let Some(d) = &g.target_date { s += &format!(" by {d}"); }
                if let Some(m) = &g.metric {
                    s += &format!(" (metric \"{m}\": now {:?} → {:?})", g.current, g.target_value);
                }
                out.push(s);
            }
        }
        let metrics = self.metrics()?;
        if !metrics.is_empty() {
            out.push("METRICS:".into());
            for m in metrics {
                let mut s = format!("  metric \"{}\" unit={}", m.name, if m.unit.is_empty() { "-" } else { &m.unit });
                if let (Some(l), Some(at)) = (m.latest, &m.latest_at) {
                    s += &format!(" latest {l} on {}", &at[..10]);
                }
                if let Some(c) = m.change_7d { s += &format!(", 7d {c:+}"); }
                if let Some(t) = m.target { s += &format!(", target {t}"); }
                out.push(s);
            }
        }
        let lists = self.lists()?;
        if !lists.is_empty() {
            let parts: Vec<String> = lists
                .iter()
                .map(|l| {
                    let items: Vec<&str> = l.items.iter().filter(|i| !i.checked).map(|i| i.text.as_str()).take(25).collect();
                    format!("{} ({})", l.name, if items.is_empty() { "empty".into() } else { items.join(", ") })
                })
                .collect();
            out.push(format!("LISTS: {}", parts.join("; ")));
        }
        out.push(format!("AREAS: {}", self.areas()?.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")));
        Ok(out.join("\n"))
    }
}

// chrono's Timelike without importing the trait name everywhere
trait HM {
    fn hour_(&self) -> u32;
    fn minute_(&self) -> u32;
}
impl HM for chrono::NaiveTime {
    fn hour_(&self) -> u32 {
        chrono::Timelike::hour(self)
    }
    fn minute_(&self) -> u32 {
        chrono::Timelike::minute(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let conn = crate::db::open(std::path::Path::new(":memory:")).unwrap();
        Store::new(conn, chrono_tz::America::Chicago)
    }

    #[test]
    fn parsing() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(); // Monday
        assert_eq!(parse_date(Some("thursday"), today).unwrap().unwrap(), "2026-12-03");
        assert_eq!(parse_date(Some("monday"), today).unwrap().unwrap(), "2026-12-07");
        assert_eq!(parse_time(Some("2pm")).unwrap().unwrap(), "14:00");
        assert_eq!(parse_time(Some("12:30 am")).unwrap().unwrap(), "00:30");
        assert_eq!(parse_datetime(Some("2026-12-03T14:00"), today).unwrap().unwrap(), "2026-12-03 14:00");
        assert_eq!(parse_datetime(Some("tomorrow"), today).unwrap().unwrap(), "2026-12-01 09:00");
        assert_eq!(clean_metric_name("Weight (lb)"), "Weight");
    }

    #[test]
    fn tasks_and_recurrence() {
        let s = store();
        let t = s
            .add_task(&TaskInput { title: Some("Vitamins".into()), recur: Some("daily".into()), area: Some("health".into()), ..Default::default() })
            .unwrap();
        assert_eq!(t.area.as_deref(), Some("Health"));
        assert_eq!(t.due_date.as_deref(), Some(s.today().to_string().as_str()));
        let (t2, msg) = s.complete_task(t.id).unwrap();
        assert!(msg.contains("Next"));
        assert_eq!(t2.status, "open");
        assert_eq!(t2.due_date.unwrap(), (s.today() + Duration::days(1)).to_string());
        assert_eq!(s.streak(t.id).unwrap(), 1);

        let one = s.add_task(&TaskInput { title: Some("Call plumber".into()), ..Default::default() }).unwrap();
        let (one, _) = s.complete_task(one.id).unwrap();
        assert_eq!(one.status, "done");
        assert_eq!(s.agenda(None).unwrap().done_today.len(), 2);
    }

    #[test]
    fn metrics_and_goals() {
        let s = store();
        s.log_metric("Weight (lb)", 220.0, Some("2026-11-01 07:00"), "", "lb").unwrap();
        s.log_metric("weight", 214.0, None, "", "").unwrap();
        assert_eq!(s.metrics().unwrap().len(), 1, "fuzzy match must not duplicate");
        let g = s
            .add_goal(&GoalInput { title: Some("Reach 200".into()), metric: Some("Weight".into()), target_value: Some(200.0), ..Default::default() })
            .unwrap();
        assert_eq!(g.pct, Some(0));
        s.log_metric("Weight", 207.0, None, "", "").unwrap();
        assert_eq!(s.goal(g.id).unwrap().pct, Some(50));
    }

    #[test]
    fn checkin_actions() {
        let s = store();
        let today = s.today();
        let one = s.add_task(&TaskInput { title: Some("Invoice".into()), due_date: Some("today".into()), weight: Some(0.9), ..Default::default() }).unwrap();
        let hab = s.add_task(&TaskInput { title: Some("Vitamins".into()), recur: Some("daily".into()), remind_at: Some("today 08:00".into()), ..Default::default() }).unwrap();
        let low = s.add_task(&TaskInput { title: Some("Tidy desk".into()), due_date: Some("today".into()), priority: Some(3), ..Default::default() }).unwrap();
        let items = s.checkin_items(today).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].id, one.id, "most important first");
        assert_eq!(items[2].id, low.id);

        // a dated item without a time is a to-do with a deadline: pushing moves the planned day, not the deadline
        let (t, _) = s.push_task(one.id, today + Duration::days(1)).unwrap();
        assert_eq!((t.do_date.unwrap(), t.due_date.unwrap()), ((today + Duration::days(1)).to_string(), today.to_string()));
        // cancelling a recurring task skips this occurrence only, and records a miss
        let (t, msg) = s.cancel_task(hab.id).unwrap();
        assert_eq!(t.status, "open");
        assert!(msg.contains("Skipped"));
        assert_eq!(t.due_date.unwrap(), (today + Duration::days(1)).to_string());
        assert_eq!(t.remind_at.unwrap(), format!("{} 08:00", today + Duration::days(1)));
        // cancelling a one-off drops it
        assert_eq!(s.cancel_task(low.id).unwrap().0.status, "dropped");
        // the invoice's deadline is still today, so it stays in tonight's check-in
        assert_eq!(s.checkin_items(today).unwrap().iter().map(|t| t.id).collect::<Vec<_>>(), vec![one.id]);
        assert_eq!(s.unweighted(10).unwrap().len(), 2); // the habit (no weight) and the invoice (no estimate)
    }

    #[test]
    fn task_kinds() {
        let s = store();
        let today = s.today();
        let k = |t: &TaskInput| s.add_task(t).unwrap();
        // inferred
        assert_eq!(k(&TaskInput { title: Some("Dishes".into()), recur: Some("daily".into()), ..Default::default() }).kind, "habit");
        assert_eq!(k(&TaskInput { title: Some("Dentist".into()), due_date: Some("friday".into()), due_time: Some("14:00".into()), ..Default::default() }).kind, "task");
        let gutters = k(&TaskInput { title: Some("Clean gutters".into()), ..Default::default() });
        assert_eq!((gutters.kind.as_str(), gutters.due_date.as_deref()), ("todo", None));
        // explicit: a habit without a rule becomes daily; a to-do never recurs
        let h = k(&TaskInput { title: Some("Stretch".into()), kind: Some("habit".into()), ..Default::default() });
        assert_eq!((h.recur.as_deref(), h.due_date.clone()), (Some("daily"), Some(today.to_string())));
        let t = k(&TaskInput { title: Some("Fix fence".into()), kind: Some("todo".into()), do_date: Some("tomorrow".into()), ..Default::default() });
        assert_eq!(t.do_date, Some((today + Duration::days(1)).to_string()));
        // to-dos: "tomorrow" moves the planned day, not a deadline; back on the list clears it
        let (t, _) = s.push_task(gutters.id, today + Duration::days(1)).unwrap();
        assert_eq!((t.do_date, t.due_date), (Some((today + Duration::days(1)).to_string()), None));
        assert_eq!(s.back_to_list(gutters.id).unwrap().0.do_date, None);
        // only to-dos planned for / due today show at check-in; backlog doesn't
        let ids: Vec<i64> = s.checkin_items(today).unwrap().iter().map(|t| t.id).collect();
        assert!(ids.contains(&h.id) && !ids.contains(&gutters.id) && !ids.contains(&t.id));
    }

    #[test]
    fn lists() {
        let s = store();
        let (name, added) = s.add_list_items("groceries", &["milk".into(), "eggs".into(), "Milk".into()], None).unwrap();
        assert_eq!(name, "Groceries");
        assert_eq!(added.len(), 2);
        let (changed, missing) = s.check_list_items("grocer", &["egg".into(), "bread".into()], true).unwrap();
        assert_eq!(changed, vec!["eggs"]);
        assert_eq!(missing, vec!["bread"]);
        assert_eq!(s.lists().unwrap()[0].open, 1);
    }
}
