//! Storage for daily schedules: anchors (fixed commitments) and time blocks.

use crate::recur;
use crate::store::{Store, Task, parse_date, parse_time};
use anyhow::{Result, anyhow, bail};
use chrono::{Datelike, NaiveDate};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- time helpers

pub fn to_min(hhmm: &str) -> Option<i64> {
    let (h, m) = hhmm.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.get(..2).unwrap_or(m).parse().ok()?);
    (0..=24).contains(&h).then_some(h * 60 + m).filter(|v| *v <= 24 * 60)
}

pub fn fmt_min(m: i64) -> String {
    let m = m.clamp(0, 24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "9:00–10:30" style label for humans.
pub fn span_label(start: &str, end: &str) -> String {
    let f = |s: &str| {
        let m = to_min(s).unwrap_or(0);
        let (h, mm) = (m / 60, m % 60);
        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
        if mm == 0 { format!("{h12}{}", if h < 12 { "am" } else { "pm" }) } else { format!("{h12}:{mm:02}{}", if h < 12 { "am" } else { "pm" }) }
    };
    format!("{}–{}", f(start), f(end))
}

pub fn weekday_key(d: NaiveDate) -> &'static str {
    recur::DAYS[d.weekday().num_days_from_monday() as usize]
}

/// Normalize "Mon, Wed & Fri" / "weekdays" / "every day" → "mon,wed,fri".
pub fn normalize_days(input: &str) -> Result<String> {
    let s = input.trim().to_lowercase();
    let all = match s.as_str() {
        "daily" | "every day" | "everyday" | "all" => return Ok(recur::DAYS.join(",")),
        "weekdays" | "weekday" | "mon-fri" => return Ok("mon,tue,wed,thu,fri".into()),
        "weekends" | "weekend" => return Ok("sat,sun".into()),
        _ => s,
    };
    let mut idx: Vec<usize> = all
        .split(|c: char| !c.is_alphabetic())
        .filter_map(|w| recur::DAYS.iter().position(|d| w.len() >= 2 && d.starts_with(&w[..w.len().min(3)])))
        .collect();
    idx.sort();
    idx.dedup();
    if idx.is_empty() {
        bail!("couldn't read days {input:?} — use e.g. mon,wed,fri or weekdays");
    }
    Ok(idx.iter().map(|i| recur::DAYS[*i]).collect::<Vec<_>>().join(","))
}

// ---------------------------------------------------------------- types

#[derive(Debug, Clone, Serialize)]
pub struct Anchor {
    pub id: i64,
    pub area_id: Option<i64>,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub area_color: Option<String>,
    pub title: String,
    pub days: Option<String>,
    pub date: Option<String>,
    pub start: String,
    pub end: String,
    pub active: bool,
    /// Upcoming dates this commitment is off ("taking Thursday off").
    pub skips: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AnchorInput {
    pub title: Option<String>,
    pub area: Option<String>,
    /// Recurring days ("mon,wed,fri", "weekdays"). Empty with `date` → one-off.
    pub days: Option<String>,
    pub date: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Block {
    pub id: i64,
    pub date: String,
    pub start: String,
    pub end: String,
    pub title: String,
    pub kind: String,
    pub task_id: Option<i64>,
    pub anchor_id: Option<i64>,
    pub notes: String,
    pub status: String,
    pub pinged: bool,
    pub area: Option<String>,
    pub area_icon: Option<String>,
    pub area_color: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BlockInput {
    pub date: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub task_id: Option<i64>,
    pub notes: Option<String>,
    pub status: Option<String>,
}

/// A block produced by the planner before it is saved.
#[derive(Debug, Clone)]
pub struct NewBlock {
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub kind: String,
    pub task_id: Option<i64>,
    pub anchor_id: Option<i64>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DaySchedule {
    pub date: String,
    pub weekday: String,
    /// none | draft | edited | approved
    pub status: String,
    pub summary: String,
    pub generated_at: Option<String>,
    pub unplaced: Vec<Task>,
    pub blocks: Vec<Block>,
    pub planned_minutes: i64,
}

pub const KINDS: [&str; 8] = ["anchor", "task", "habit", "focus", "break", "meal", "admin", "buffer"];

pub fn norm_kind(k: Option<&str>) -> String {
    let k = k.unwrap_or("task").trim().to_lowercase();
    match k.as_str() {
        "lunch" | "dinner" | "breakfast" => "meal".into(),
        "deep work" | "deep_work" | "deepwork" => "focus".into(),
        "rest" => "break".into(),
        "fixed" | "appointment" | "meeting" => "anchor".into(),
        _ if KINDS.contains(&k.as_str()) => k,
        _ => "task".into(),
    }
}

fn anchor_row(r: &Row) -> rusqlite::Result<Anchor> {
    Ok(Anchor {
        id: r.get("id")?,
        area_id: r.get("area_id")?,
        area: r.get("area")?,
        area_icon: r.get("area_icon")?,
        area_color: r.get("area_color")?,
        title: r.get("title")?,
        days: r.get("days")?,
        date: r.get("date")?,
        start: r.get("start")?,
        end: r.get("end")?,
        active: r.get::<_, i64>("active")? != 0,
        skips: vec![],
    })
}

fn block_row(r: &Row) -> rusqlite::Result<Block> {
    Ok(Block {
        id: r.get("id")?,
        date: r.get("date")?,
        start: r.get("start")?,
        end: r.get("end")?,
        title: r.get("title")?,
        kind: r.get("kind")?,
        task_id: r.get("task_id")?,
        anchor_id: r.get("anchor_id")?,
        notes: r.get("notes")?,
        status: r.get("status")?,
        pinged: r.get::<_, i64>("pinged")? != 0,
        area: r.get("area")?,
        area_icon: r.get("area_icon")?,
        area_color: r.get("area_color")?,
    })
}

const ANCHOR_SELECT: &str =
    "SELECT x.*, a.name AS area, a.icon AS area_icon, a.color AS area_color FROM anchors x LEFT JOIN areas a ON a.id=x.area_id";
const BLOCK_SELECT: &str = "SELECT b.*, a.name AS area, a.icon AS area_icon, a.color AS area_color FROM schedule_blocks b
     LEFT JOIN tasks t ON t.id=b.task_id LEFT JOIN anchors x ON x.id=b.anchor_id
     LEFT JOIN areas a ON a.id=COALESCE(t.area_id, x.area_id)";

impl Store {
    // ----- anchors -----
    pub fn anchors(&self) -> Result<Vec<Anchor>> {
        let today = self.today().to_string();
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{ANCHOR_SELECT} WHERE x.date IS NULL OR x.date>=?1 ORDER BY x.date IS NOT NULL, x.date, x.start"
        ))?;
        let mut v: Vec<Anchor> = st.query_map([&today], anchor_row)?.collect::<rusqlite::Result<_>>()?;
        let mut sk = db.prepare("SELECT anchor_id, date FROM anchor_skips WHERE date>=?1 ORDER BY date")?;
        for row in sk.query_map([&today], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, d) = row?;
            if let Some(a) = v.iter_mut().find(|a| a.id == id) { a.skips.push(d); }
        }
        Ok(v)
    }

    /// Take a commitment off for one date ("I'm off work Thursday"). Re-plan the day afterwards.
    pub fn skip_anchor(&self, id: i64, date: &str) -> Result<Anchor> {
        self.db().execute("INSERT OR IGNORE INTO anchor_skips(anchor_id, date) VALUES(?1, ?2)", params![id, date])?;
        self.anchor(id)
    }

    pub fn unskip_anchor(&self, id: i64, date: &str) -> Result<Anchor> {
        self.db().execute("DELETE FROM anchor_skips WHERE anchor_id=?1 AND date=?2", params![id, date])?;
        self.anchor(id)
    }

    pub fn anchor(&self, id: i64) -> Result<Anchor> {
        let mut a = self.db()
            .query_row(&format!("{ANCHOR_SELECT} WHERE x.id=?1"), [id], anchor_row)
            .optional()?
            .ok_or_else(|| anyhow!("no anchor #{id}"))?;
        let db = self.db();
        let mut st = db.prepare("SELECT date FROM anchor_skips WHERE anchor_id=?1 AND date>=?2 ORDER BY date")?;
        a.skips = st.query_map(params![id, self.today().to_string()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(a)
    }

    pub fn anchors_for(&self, date: NaiveDate) -> Result<Vec<Anchor>> {
        let key = weekday_key(date);
        Ok(self
            .anchors()?
            .into_iter()
            .filter(|a| a.active && !a.skips.iter().any(|d| *d == date.to_string()))
            .filter(|a| match (&a.date, &a.days) {
                (Some(d), _) => *d == date.to_string(),
                (None, Some(days)) => days.split(',').any(|d| d == key),
                _ => false,
            })
            .collect())
    }

    fn check_span(start: &Option<String>, end: &Option<String>) -> Result<(String, String)> {
        let s = parse_time(start.as_deref())?.ok_or_else(|| anyhow!("needs a start time"))?;
        let e = parse_time(end.as_deref())?.ok_or_else(|| anyhow!("needs an end time"))?;
        if to_min(&e) <= to_min(&s) {
            bail!("end time must be after start time");
        }
        Ok((s, e))
    }

    pub fn add_anchor(&self, input: &AnchorInput) -> Result<Anchor> {
        let title = input.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("anchor needs a title"))?;
        let (start, end) = Self::check_span(&input.start, &input.end)?;
        let date = parse_date(input.date.as_deref(), self.today())?;
        let days = match input.days.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => Some(normalize_days(d)?),
            None if date.is_some() => None,
            None => bail!("anchor needs days (e.g. weekdays) or a date"),
        };
        let area_id = self.area_id(input.area.as_deref())?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO anchors(title,area_id,days,date,start,end,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![title, area_id, days, date, start, end, self.stamp()],
            )?;
            db.last_insert_rowid()
        };
        self.anchor(id)
    }

    pub fn update_anchor(&self, id: i64, input: &AnchorInput) -> Result<Anchor> {
        let cur = self.anchor(id)?;
        let start = input.start.clone().or(Some(cur.start.clone()));
        let end = input.end.clone().or(Some(cur.end.clone()));
        let (start, end) = Self::check_span(&start, &end)?;
        let title = input.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or(cur.title);
        let days = match input.days.as_deref() {
            Some(d) if !d.trim().is_empty() => Some(normalize_days(d)?),
            Some(_) => None,
            None => cur.days,
        };
        let date = match input.date.as_deref() {
            Some(d) => parse_date(Some(d), self.today())?,
            None => cur.date,
        };
        if days.is_none() && date.is_none() {
            bail!("anchor needs days or a date");
        }
        let area_id = if input.area.is_some() { self.area_id(input.area.as_deref())? } else { cur.area_id };
        let active = input.active.unwrap_or(cur.active);
        self.db().execute(
            "UPDATE anchors SET title=?1, days=?2, date=?3, start=?4, end=?5, area_id=?6, active=?7 WHERE id=?8",
            params![title, days, date, start, end, area_id, active as i64, id],
        )?;
        self.anchor(id)
    }

    pub fn delete_anchor(&self, id: i64) -> Result<()> {
        self.db().execute("DELETE FROM anchors WHERE id=?1", [id])?;
        Ok(())
    }

    // ----- blocks -----
    pub fn blocks(&self, date: &str) -> Result<Vec<Block>> {
        let db = self.db();
        let mut st = db.prepare(&format!("{BLOCK_SELECT} WHERE b.date=?1 ORDER BY b.start, b.end"))?;
        Ok(st.query_map([date], block_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn block(&self, id: i64) -> Result<Block> {
        self.db()
            .query_row(&format!("{BLOCK_SELECT} WHERE b.id=?1"), [id], block_row)
            .optional()?
            .ok_or_else(|| anyhow!("no block #{id}"))
    }

    fn touch_day(&self, date: &str, status: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO schedule_days(date,status,generated_at) VALUES(?1,?2,?3)
             ON CONFLICT(date) DO UPDATE SET status=excluded.status",
            params![date, status, self.stamp()],
        )?;
        Ok(())
    }

    pub fn add_block(&self, input: &BlockInput) -> Result<Block> {
        let date = parse_date(input.date.as_deref(), self.today())?.ok_or_else(|| anyhow!("block needs a date"))?;
        let (start, end) = Self::check_span(&input.start, &input.end)?;
        let title = input.title.clone().filter(|t| !t.trim().is_empty()).ok_or_else(|| anyhow!("block needs a title"))?;
        let id = {
            let db = self.db();
            db.execute(
                "INSERT INTO schedule_blocks(date,start,end,title,kind,task_id,notes) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![date, start, end, title.trim(), norm_kind(input.kind.as_deref()), input.task_id.filter(|t| *t > 0),
                        input.notes.clone().unwrap_or_default()],
            )?;
            db.last_insert_rowid()
        };
        self.touch_day(&date, "edited")?;
        self.block(id)
    }

    pub fn update_block(&self, id: i64, input: &BlockInput) -> Result<Block> {
        let cur = self.block(id)?;
        let start = input.start.clone().or(Some(cur.start.clone()));
        let end = match (&input.end, &input.start) {
            (Some(e), _) => Some(e.clone()),
            // Moving the start keeps the duration.
            (None, Some(s)) => {
                let dur = to_min(&cur.end).unwrap_or(0) - to_min(&cur.start).unwrap_or(0);
                parse_time(Some(s))?.and_then(|s| to_min(&s)).map(|m| fmt_min(m + dur))
            }
            _ => Some(cur.end.clone()),
        };
        let (start, end) = Self::check_span(&start, &end)?;
        let date = match &input.date {
            Some(d) => parse_date(Some(d), self.today())?.unwrap_or(cur.date.clone()),
            None => cur.date.clone(),
        };
        let title = input.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or(cur.title);
        let kind = input.kind.as_deref().map(|k| norm_kind(Some(k))).unwrap_or(cur.kind);
        let notes = input.notes.clone().unwrap_or(cur.notes);
        let status = match input.status.as_deref() {
            Some(s @ ("planned" | "done" | "skipped")) => s.to_string(),
            _ => cur.status,
        };
        let task_id = match input.task_id {
            Some(t) if t > 0 => Some(t),
            Some(_) => None,
            None => cur.task_id,
        };
        let moved = start != cur.start;
        self.db().execute(
            "UPDATE schedule_blocks SET date=?1,start=?2,end=?3,title=?4,kind=?5,notes=?6,status=?7,task_id=?8,
             pinged=CASE WHEN ?9 THEN 0 ELSE pinged END WHERE id=?10",
            params![date, start, end, title.trim(), kind, notes, status, task_id, moved, id],
        )?;
        self.touch_day(&date, "edited")?;
        if date != cur.date {
            self.touch_day(&cur.date, "edited")?;
        }
        self.block(id)
    }

    pub fn delete_block(&self, id: i64) -> Result<()> {
        let b = self.block(id)?;
        self.db().execute("DELETE FROM schedule_blocks WHERE id=?1", [id])?;
        let left: i64 = self.db().query_row("SELECT COUNT(*) FROM schedule_blocks WHERE date=?1", [&b.date], |r| r.get(0))?;
        if left == 0 {
            // An emptied day goes back to "not planned" so the nightly refresh can draft it again.
            self.db().execute("DELETE FROM schedule_days WHERE date=?1", [&b.date])?;
            return Ok(());
        }
        self.touch_day(&b.date, "edited")
    }

    pub fn reset_day(&self, date: &str) -> Result<()> {
        let db = self.db();
        db.execute("DELETE FROM schedule_blocks WHERE date=?1", [date])?;
        db.execute("DELETE FROM schedule_days WHERE date=?1", [date])?;
        Ok(())
    }

    /// Mark a block done/skipped/planned. Completing a task block also completes its task.
    pub fn set_block_status(&self, id: i64, status: &str) -> Result<(Block, Option<String>)> {
        if !matches!(status, "planned" | "done" | "skipped") {
            bail!("bad status {status:?}");
        }
        let b = self.block(id)?;
        let mut msg = None;
        if status == "done" && b.status != "done" {
            if let Some(tid) = b.task_id {
                // A task split into sessions is only complete when its last planned session is done.
                let remaining: i64 = self.db().query_row(
                    "SELECT COUNT(*) FROM schedule_blocks WHERE task_id=?1 AND status='planned' AND id!=?2 AND date>=?3",
                    params![tid, id, b.date],
                    |r| r.get(0),
                )?;
                if remaining > 0 {
                    msg = Some(format!("✅ Session done — {remaining} more session{} of “{}” scheduled.", if remaining == 1 { "" } else { "s" }, b.title));
                } else if let Ok(t) = self.task(tid) {
                    if t.status == "open" {
                        msg = Some(self.complete_task(tid)?.1);
                    }
                }
            }
        }
        self.db().execute("UPDATE schedule_blocks SET status=?1 WHERE id=?2", params![status, id])?;
        Ok((self.block(id)?, msg))
    }

    pub fn approve_day(&self, date: &str) -> Result<()> {
        self.touch_day(date, "approved")
    }

    pub fn day_status(&self, date: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT status FROM schedule_days WHERE date=?1", [date], |r| r.get(0)).optional()?)
    }

    /// Replace a day's planned blocks. With `keep_before` (HH:MM), blocks starting earlier — and any already
    /// done/skipped — are kept (used for "re-plan the rest of today").
    pub fn save_plan(&self, date: &str, summary: &str, blocks: &[NewBlock], unplaced: &[i64], keep_before: Option<&str>) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        match keep_before {
            Some(t) => tx.execute(
                "DELETE FROM schedule_blocks WHERE date=?1 AND status='planned' AND start>=?2",
                params![date, t],
            )?,
            None => tx.execute("DELETE FROM schedule_blocks WHERE date=?1 AND status='planned'", [date])?,
        };
        for b in blocks {
            tx.execute(
                "INSERT INTO schedule_blocks(date,start,end,title,kind,task_id,anchor_id,notes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![date, fmt_min(b.start), fmt_min(b.end), b.title, b.kind, b.task_id, b.anchor_id, b.notes],
            )?;
        }
        tx.execute(
            "INSERT INTO schedule_days(date,status,summary,unplaced,generated_at) VALUES(?1,'draft',?2,?3,?4)
             ON CONFLICT(date) DO UPDATE SET status='draft', summary=excluded.summary, unplaced=excluded.unplaced,
             generated_at=excluded.generated_at",
            params![date, summary, serde_json::to_string(unplaced)?, self.stamp()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn day_schedule(&self, date: NaiveDate) -> Result<DaySchedule> {
        let iso = date.to_string();
        let row: Option<(String, String, String, String)> = self
            .db()
            .query_row("SELECT status, summary, unplaced, generated_at FROM schedule_days WHERE date=?1", [&iso], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        let blocks = self.blocks(&iso)?;
        let planned_minutes = blocks
            .iter()
            .filter(|b| b.kind != "anchor")
            .map(|b| to_min(&b.end).unwrap_or(0) - to_min(&b.start).unwrap_or(0))
            .sum();
        let (status, summary, unplaced_ids, generated_at) = match row {
            Some((st, su, un, g)) => (st, su, serde_json::from_str::<Vec<i64>>(&un).unwrap_or_default(), Some(g)),
            None => ("none".into(), String::new(), vec![], None),
        };
        let unplaced = unplaced_ids.into_iter().filter_map(|id| self.task(id).ok()).filter(|t| t.status == "open").collect();
        Ok(DaySchedule {
            date: iso,
            weekday: date.format("%A").to_string(),
            status,
            summary,
            generated_at,
            unplaced,
            blocks,
            planned_minutes,
        })
    }

    /// Blocks starting now (within the last 15 minutes) that haven't been announced.
    pub fn due_block_pings(&self) -> Result<Vec<Block>> {
        let now = self.now();
        let (today, hhmm) = (now.date().to_string(), now.format("%H:%M").to_string());
        let earliest = fmt_min(to_min(&hhmm).unwrap_or(0) - 15);
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BLOCK_SELECT} WHERE b.date=?1 AND b.status='planned' AND b.pinged=0 AND b.start<=?2 AND b.start>=?3 ORDER BY b.start"
        ))?;
        Ok(st.query_map(params![today, hhmm, earliest], block_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mark_block_pinged(&self, id: i64) -> Result<()> {
        self.db().execute("UPDATE schedule_blocks SET pinged=1 WHERE id=?1", [id])?;
        Ok(())
    }

    /// Open tasks whose (projected) occurrence falls on `date`.
    /// Where each item usually sits in the day (median start of its recent blocks, minutes from midnight).
    pub fn usual_starts(&self, before: NaiveDate) -> Result<std::collections::HashMap<i64, i64>> {
        let from = (before - chrono::Duration::days(30)).to_string();
        let db = self.db();
        let mut st = db.prepare(
            "SELECT task_id, start FROM schedule_blocks WHERE task_id IS NOT NULL AND status!='skipped' AND date>=?1 AND date<?2",
        )?;
        let mut by: std::collections::HashMap<i64, Vec<i64>> = std::collections::HashMap::new();
        for r in st.query_map(params![from, before.to_string()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, s) = r?;
            if let Some(m) = to_min(&s) { by.entry(id).or_default().push(m); }
        }
        Ok(by.into_iter().map(|(id, mut v)| { v.sort(); (id, v[v.len() / 2]) }).collect())
    }

    pub fn tasks_occurring_on(&self, date: NaiveDate) -> Result<Vec<Task>> {
        let iso = date.to_string();
        Ok(self
            .tasks("open", None)?
            .into_iter()
            .filter(|t| {
                if t.kind == "todo" {
                    // A to-do belongs to a day when it's planned for it or its deadline is that day.
                    return t.do_date.as_deref() == Some(iso.as_str()) || t.due_date.as_deref() == Some(iso.as_str());
                }
                let Some(due) = t.due_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else {
                    return false;
                };
                if due.to_string() == iso {
                    return true;
                }
                match &t.recur {
                    Some(rule) if due < date => {
                        let mut d = due;
                        for _ in 0..400 {
                            d = recur::next_after(rule, d);
                            if d >= date {
                                break;
                            }
                        }
                        d == date
                    }
                    _ => false,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let conn = crate::db::open(std::path::Path::new(":memory:")).unwrap();
        Store::new(conn, chrono_tz::America::New_York)
    }

    #[test]
    fn day_off_skips_commitment() {
        let s = store();
        let today = s.today();
        let a = s.add_anchor(&AnchorInput { title: Some("Work".into()), days: Some("mon,tue,wed,thu,fri,sat,sun".into()),
                                            start: Some("09:00".into()), end: Some("17:00".into()), ..Default::default() }).unwrap();
        let d = today + chrono::Duration::days(2);
        assert_eq!(s.anchors_for(d).unwrap().len(), 1);
        assert_eq!(s.skip_anchor(a.id, &d.to_string()).unwrap().skips, vec![d.to_string()]);
        assert!(s.anchors_for(d).unwrap().is_empty());
        assert_eq!(s.anchors_for(today).unwrap().len(), 1);
        s.unskip_anchor(a.id, &d.to_string()).unwrap();
        assert_eq!(s.anchors_for(d).unwrap().len(), 1);
    }

    #[test]
    fn helpers() {
        assert_eq!(to_min("09:30"), Some(570));
        assert_eq!(fmt_min(570), "09:30");
        assert_eq!(span_label("09:00", "10:30"), "9am–10:30am");
        assert_eq!(normalize_days("Mon, Wed & Fri").unwrap(), "mon,wed,fri");
        assert_eq!(normalize_days("weekdays").unwrap(), "mon,tue,wed,thu,fri");
        assert_eq!(norm_kind(Some("Lunch")), "meal");
    }

    #[test]
    fn anchors_and_projection() {
        let s = store();
        let mon = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        s.add_anchor(&AnchorInput { title: Some("Work".into()), days: Some("weekdays".into()), start: Some("9am".into()), end: Some("5pm".into()), ..Default::default() }).unwrap();
        s.add_anchor(&AnchorInput { title: Some("Dentist".into()), date: Some("2099-12-02".into()), start: Some("14:00".into()), end: Some("15:00".into()), ..Default::default() }).unwrap();
        assert_eq!(s.anchors_for(mon).unwrap().len(), 1);
        assert_eq!(s.anchors_for(NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()).unwrap().len(), 0);
        assert_eq!(s.anchors_for(NaiveDate::from_ymd_opt(2099, 12, 2).unwrap()).unwrap().len(), 2);

        let t = s.add_task(&crate::store::TaskInput { title: Some("Mow".into()), recur: Some("weekly:sat".into()), ..Default::default() }).unwrap();
        let sat = NaiveDate::parse_from_str(t.due_date.as_deref().unwrap(), "%Y-%m-%d").unwrap();
        assert!(s.tasks_occurring_on(sat + chrono::Duration::days(7)).unwrap().iter().any(|x| x.id == t.id));
        assert!(!s.tasks_occurring_on(sat + chrono::Duration::days(3)).unwrap().iter().any(|x| x.id == t.id));
    }

    #[test]
    fn plan_storage() {
        let s = store();
        let d = "2026-12-01";
        let blocks = vec![
            NewBlock { start: 540, end: 600, title: "A".into(), kind: "task".into(), task_id: None, anchor_id: None, notes: String::new() },
            NewBlock { start: 660, end: 720, title: "B".into(), kind: "focus".into(), task_id: None, anchor_id: None, notes: String::new() },
        ];
        s.save_plan(d, "sum", &blocks, &[], None).unwrap();
        let day = s.day_schedule(NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap()).unwrap();
        assert_eq!(day.blocks.len(), 2);
        assert_eq!(day.planned_minutes, 120);
        // keep_before keeps the 9:00 block, replaces the 11:00 one
        s.save_plan(d, "re", &blocks[1..], &[], Some("10:00")).unwrap();
        assert_eq!(s.blocks(d).unwrap().len(), 2);
        let b = s.blocks(d).unwrap()[0].clone();
        let moved = s.update_block(b.id, &BlockInput { start: Some("8:00".into()), ..Default::default() }).unwrap();
        assert_eq!((moved.start.as_str(), moved.end.as_str()), ("08:00", "09:00"));
        assert_eq!(s.day_status(d).unwrap().as_deref(), Some("edited"));
    }
}
