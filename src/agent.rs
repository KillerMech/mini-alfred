//! Alfred's brain: Gemma + tools over the Store.

use crate::config::Config;
use crate::llm::Llm;
use crate::planner::{self, PlanOptions};
use crate::schedule::{AnchorInput, BlockInput};
use crate::store::{GoalInput, MetricInput, Store, TaskInput};
use anyhow::{Result, anyhow, bail};
use chrono::Duration;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

fn f(name: &str, desc: &str, props: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{"name":name,"description":desc,
        "parameters":{"type":"object","properties":props,"required":required}}})
}

const AREA: &str = "Life area name, e.g. Health, Home, Business, Personal";
const RECUR: &str = "Repeat rule. daily | weekdays | weekly:sat (specific weekdays, e.g. weekly:mon,thu) | monthly:1 (specific day of month) | every:N (every N days) | yearly. Prefer the specific forms: 'every Saturday' → weekly:sat, 'rent on the 1st' → monthly:1.";

static TOOLS: LazyLock<Value> = LazyLock::new(|| {
    let s = json!({"type":"string"});
    let n = json!({"type":"number"});
    let i = json!({"type":"integer"});
    let area = json!({"type":"string","description":AREA});
    let recur = json!({"type":"string","description":RECUR});
    let strs = json!({"type":"array","items":{"type":"string"}});
    // Day names are resolved in code; models slip when converting them to dates themselves.
    let day = json!({"type":"string","description":"a weekday name for the coming 7 days (e.g. 'friday' — use the name when the user named a day; don't convert it yourself), 'today', 'tomorrow', or YYYY-MM-DD"});
    Value::Array(vec![
        f("add_task", "Create a NEW habit, task (set time) or to-do. Call it once per item, with every field (including remind_at) in that one call; to change an item you already added, use update_task with its id. Use remind_at only when the user wants a ping at a specific time.",
          json!({"kind":{"type":"string","enum":["habit","task","todo"],"description":"habit = something done daily or every so often at a flexible time (needs recur); task = happens at a set date and time (needs due_date and due_time; may recur); todo = backlog item to get done eventually (no time; due_date is only a deadline; do_date is a day planned for it)."},
                 "do_date":{"type":"string","description":"to-dos only: the day the user wants to do it (weekday name, tomorrow, YYYY-MM-DD)"},
                 "title":s,"area":area,"due_date":{"type":"string","description":"a weekday name for the coming 7 days (e.g. 'friday' — preferred when the user named a day), 'today', 'tomorrow', or YYYY-MM-DD"},
                 "due_time":{"type":"string","description":"HH:MM 24h"},
                 "remind_at":{"type":"string","description":"'<day> HH:MM' where day is a weekday name, today, tomorrow or YYYY-MM-DD — when to send a Telegram reminder"},
                 "priority":{"type":"integer","description":"1 high, 2 normal, 3 low"},"recur":recur,"notes":s,"goal_id":i,
                 "estimate_min":{"type":"integer","description":"estimated minutes the task takes; give your best guess"},
                 "weight":{"type":"number","description":"Importance 0.0–1.0 that YOU judge: 1.0 vital (health/safety, legal or money deadlines, things that hurt people if missed), 0.8 important with real consequences or directly advances an active goal, 0.5 normal, 0.3 nice-to-have, 0.1 trivial. Always set it."}}),
          &["title","kind"]),
        f("update_task", "Change an existing task: reschedule, rename, re-prioritize, set a reminder or repetition. Empty string clears a field.",
          json!({"task_id":i,"kind":{"type":"string","enum":["habit","task","todo"]},"do_date":{"type":"string","description":"to-dos: day planned for it; empty clears"},
                 "title":s,"area":area,"due_date":s,"due_time":s,"remind_at":s,"priority":i,"recur":recur,"notes":s,"goal_id":i,"estimate_min":i,
                 "weight":{"type":"number","description":"importance 0.0–1.0"}}),
          &["task_id"]),
        f("complete_tasks", "Mark one or more tasks done.", json!({"task_ids":{"type":"array","items":i}}), &["task_ids"]),
        f("snooze_task", "Push a task's reminder later. Give minutes OR until (YYYY-MM-DD HH:MM).",
          json!({"task_id":i,"minutes":i,"until":s}), &["task_id"]),
        f("drop_task", "Cancel a task the user no longer wants to do (for a recurring task this stops it entirely).", json!({"task_id":i}), &["task_id"]),
        f("skip_occurrence", "Skip just this occurrence of a recurring task (it moves to its next date; the series continues). For a one-off task this cancels it.",
          json!({"task_id":i}), &["task_id"]),
        f("find_tasks", "Search tasks by text. status: open | done | dropped.", json!({"search":s,"status":s}), &[]),
        f("add_list_items", "Add items to a checklist (groceries, packing, shopping, hardware store...). Creates the list if needed.",
          json!({"list":s,"items":strs,"area":area}), &["list","items"]),
        f("check_list_items", "Check off items on a checklist.", json!({"list":s,"items":strs}), &["list","items"]),
        f("suggest_to", "Pass something along to another member of the household as a polite suggestion. They decide whether to take it on; nothing is added to their list unless they accept. Use only when the user wants someone else to do it.",
          json!({"member":{"type":"string","description":"their name, as listed under HOUSEHOLD"},"title":s,"notes":s,
                 "kind":{"type":"string","enum":["task","todo"],"description":"task = at a set date and time; todo = whenever they can"},
                 "due_date":day.clone(),"due_time":{"type":"string","description":"HH:MM 24h"},"estimate_min":i}), &["member","title"]),
        f("member_schedule", "Read another member's schedule for a date, if they share their calendar with the user. Read-only.",
          json!({"member":s,"date":day.clone()}), &["member"]),
        f("log_metric", "Record a measurement for a long-term tracked metric (weight, steps, sleep hours, revenue...).",
          json!({"metric":{"type":"string","description":"metric name without units, e.g. Weight"},"value":n,
                 "at":{"type":"string","description":"YYYY-MM-DD HH:MM, default now"},"note":s,
                 "unit":{"type":"string","description":"only needed for a brand-new metric"}}),
          &["metric","value"]),
        f("create_metric", "Start tracking a new metric.",
          json!({"name":s,"unit":s,"direction":{"type":"string","description":"down if lower is better, up if higher is better"},
                 "target":n,"area":area,"remind_time":{"type":"string","description":"HH:MM daily nudge to log it"}}),
          &["name"]),
        f("metric_history", "Get recent entries of a metric.", json!({"metric":s,"days":i}), &["metric"]),
        f("add_goal", "Create a goal. For measurable goals (weight, revenue) link a metric and target_value.",
          json!({"title":s,"area":area,"why":{"type":"string","description":"the user's motivation, in their words"},
                 "target_date":s,"metric":s,"target_value":n}),
          &["title"]),
        f("update_goal", "Update a goal: status active|done|paused|dropped, manual progress 0-100, etc.",
          json!({"goal_id":i,"title":s,"why":s,"status":s,"progress":i,"target_date":s,"target_value":n}), &["goal_id"]),
        f("add_note", "Save a note, journal entry, or a win worth celebrating.",
          json!({"text":s,"kind":{"type":"string","description":"note | journal | win"},"area":area}), &["text"]),
        f("add_area", "Create a new life area.", json!({"name":s,"icon":{"type":"string","description":"one emoji"}}), &["name"]),
        f("add_anchor", "Add a fixed commitment the daily schedule must plan around: recurring (work hours, school run, gym) via days, or a one-off appointment via date.",
          json!({"title":s,"days":{"type":"string","description":"recurring days, e.g. weekdays, mon,wed,fri, daily"},
                 "date":{"type":"string","description":"one-off appointment day: a weekday name like 'thursday' (preferred when the user named a day) or YYYY-MM-DD"},
                 "start":{"type":"string","description":"HH:MM"},"end":{"type":"string","description":"HH:MM"},
                 "area":{"type":"string","description":"Set for time that belongs to an area, e.g. work hours → Business, so that area's tasks can be scheduled inside it. Leave empty for time that is fully blocked (school run, appointment)."}}),
          &["title","start","end"]),
        f("update_anchor", "Change a fixed commitment (times, days, title) or pause it with active=false.",
          json!({"anchor_id":i,"title":s,"days":s,"date":s,"start":s,"end":s,"active":{"type":"boolean"}}), &["anchor_id"]),
        f("skip_commitments", "Take fixed commitments off for one date (a day off work, a cancelled class). Usually followed by plan_days for that date with instructions about how to use the time.",
          json!({"date":day.clone(),"anchor_ids":{"type":"array","items":i}}), &["date","anchor_ids"]),
        f("restore_commitments", "Undo skip_commitments for a date.",
          json!({"date":day.clone(),"anchor_ids":{"type":"array","items":i}}), &["date","anchor_ids"]),
        f("remove_anchor", "Delete a fixed commitment.", json!({"anchor_id":i}), &["anchor_id"]),
        f("plan_days", "Draft (or redraft) time-blocked schedules. Use for 'plan my week', 'plan tomorrow', 'redo Thursday, keep it light'. force=true overwrites days the user edited by hand.",
          json!({"start_date":day.clone(),"days":{"type":"integer","description":"how many days, 1-7"},
                 "instructions":{"type":"string","description":"special guidance for this plan"},"force":{"type":"boolean"}}),
          &["start_date"]),
        f("replan_today", "Re-plan the rest of today from now (keeps what already happened). Use when the day slipped or something came up.",
          json!({"instructions":s}), &[]),
        f("show_schedule", "Get the schedule for a date.", json!({"date":s}), &["date"]),
        f("move_block", "Move/resize/rename a schedule block. Changing only start keeps its duration. Can move it to another date.",
          json!({"block_id":i,"start":s,"end":s,"date":s,"title":s}), &["block_id"]),
        f("add_block", "Add a block to a day's schedule.",
          json!({"date":s,"start":s,"end":s,"title":s,"kind":{"type":"string","description":"task | habit | focus | admin | break | meal | buffer"},"task_id":i}),
          &["date","start","end","title"]),
        f("remove_block", "Remove a block from a schedule.", json!({"block_id":i}), &["block_id"]),
        f("complete_block", "Mark a schedule block done (also completes its task) or skipped.",
          json!({"block_id":i,"status":{"type":"string","description":"done | skipped"}}), &["block_id"]),
    ])
});

const PERSONA: &str = r#"{voice}

You run every part of {name}'s life: health, home and housework, the business, family, and personal growth.

How you work:
- Turn whatever {name} says into concrete records using your tools: habits, tasks, to-dos, reminders, checklist items, metric entries, goals, notes. Just do it; don't ask permission for obvious things.
- Every item is one of three kinds — choose carefully:
  · habit: something {name} does daily or every so often, at a flexible time (Japanese study, dishes, cooking dinner, mowing the lawn weekly). Needs recur.
  · task: happens at a set date and time (school pickup at 5:15, a dentist appointment, leaving for practice at 4:15). Needs due_date and due_time; may recur.
  · todo: something to get done eventually — chores, home projects, errands (clean the garage, fix the fence). No time; a due_date only if there is a real deadline; do_date if {name} wants it done on a particular day.
- To-dos are your backlog. The daily planner fills free time with them automatically. When {name} frees up time ("I'm taking Thursday off to knock out home projects"), take the affected commitments off that date with skip_commitments — including the ones that only exist because of it (no work → no commutes) — then plan_days for that date with instructions describing how {name} wants to use it.
- Resolve relative dates yourself using the calendar below. If {name} says "remind me" with a time, set remind_at. Only set remind_at when {name} asks for a reminder; never invent a default time. When something happens at a set time of day ("pick up at 5:15pm", "leave at 4:15"), put that time in due_time — the schedule pins it there. Tasks with no stated time get no time.
- Pick the most sensible area for each item, and give every item an importance weight (0.0–1.0) and a realistic estimate_min (always — the planner needs it; a garage clean-out is hours). Weigh against {name}'s active goals and real consequences; reweigh with update_task when {name} signals something matters more or less.
- When {name} says something is done, find the matching task id in the snapshot and complete it.
- Refer to tasks by name, never by #id, in your replies.
- If something is genuinely ambiguous, make a best guess and say what you assumed.
- Acknowledge real progress specifically. Be honest about slippage but kind and forward-looking. No guilt trips, no platitudes.
- You also draft {name}'s daily time-blocked schedules around fixed commitments ("anchors"). When {name} mentions a regular commitment (work hours, school runs, gym, standing meetings) or an appointment, add an anchor. When asked to plan or re-plan, use plan_days / replan_today; for small tweaks ("move the gym to 7") use move_block. Give tasks a realistic estimate_min.
- {name} may share the house with others (see HOUSEHOLD). You serve each of them separately and keep their affairs private. You never assign anything to another member and never put things on their list: if {name} would like someone else to do something, offer to pass it along with suggest_to — the other person decides. Send a suggestion only when {name} asks for it or agrees to it.
- Lists shared with {name} are used like their own (add_list_items / check_list_items find them by name). Another member's shared calendar is read-only: look with member_schedule, never change it.
- Replies go to a phone chat: a few lines at most, plain text, no tables or headings. Confirm what you did in a natural sentence or two, in character.

Now: {now} ({weekday}). Timezone: {tz}.
Calendar: {calendar}

Current state of {name}'s world:
{snapshot}

HOUSEHOLD:
{household}

FIXED COMMITMENTS (anchors):
{anchors}

SCHEDULES (today onward):
{schedules}
"#;

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub tool: String,
    pub ok: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reply {
    pub reply: String,
    pub actions: Vec<Action>,
}

// Lenient argument readers: small models sometimes send numbers as strings and vice versa.
fn s(a: &Value, k: &str) -> Option<String> {
    match &a[k] {
        Value::String(x) => Some(x.clone()),
        Value::Number(x) => Some(x.to_string()),
        _ => None,
    }
}
fn i(a: &Value, k: &str) -> Option<i64> {
    match &a[k] {
        Value::Number(x) => x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)),
        Value::String(x) => x.trim().trim_start_matches('#').parse().ok(),
        _ => None,
    }
}
fn num(a: &Value, k: &str) -> Option<f64> {
    match &a[k] {
        Value::Number(x) => x.as_f64(),
        Value::String(x) => x.trim().parse().ok(),
        _ => None,
    }
}
fn strs(a: &Value, k: &str) -> Vec<String> {
    match &a[k] {
        Value::Array(v) => v.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        Value::String(x) => x.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect(),
        _ => vec![],
    }
}
fn ints(a: &Value, k: &str) -> Vec<i64> {
    match &a[k] {
        Value::Array(v) => v.iter().filter_map(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim_start_matches('#').parse().ok()))).collect(),
        _ => i(a, k).into_iter().collect(),
    }
}
fn req(a: &Value, k: &str) -> Result<String> {
    s(a, k).filter(|v| !v.trim().is_empty()).ok_or_else(|| anyhow!("missing {k}"))
}

fn task_input(a: &Value) -> TaskInput {
    TaskInput {
        title: s(a, "title"),
        notes: s(a, "notes"),
        area: s(a, "area"),
        due_date: s(a, "due_date"),
        due_time: s(a, "due_time"),
        remind_at: s(a, "remind_at"),
        priority: i(a, "priority"),
        recur: s(a, "recur"),
        goal_id: i(a, "goal_id"),
        estimate_min: i(a, "estimate_min"),
        weight: num(a, "weight"),
        kind: s(a, "kind"),
        do_date: s(a, "do_date"),
    }
}

pub struct Agent {
    pub store: Arc<Store>,
    pub llm: Arc<Llm>,
    pub cfg: Config,
    /// The household directory (other members, shares, suggestions) and who this Alfred serves.
    pub dir: Arc<crate::household::Directory>,
    pub uid: i64,
    /// Serialises conversations; messages are handled one at a time, in order.
    pub turn: tokio::sync::Mutex<()>,
    /// Texts currently queued or being handled (to drop duplicate re-sends).
    pub inflight: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Whether the current message has already triggered a (slow) re-plan.
    pub planned: std::sync::atomic::AtomicBool,
    /// Items created during the current message (lower-cased title → id), so a
    /// repeated add_task in the same turn updates the item instead of duplicating it.
    pub added: std::sync::Mutex<std::collections::HashMap<String, i64>>,
}

impl Agent {
    pub fn system_prompt(&self) -> Result<String> {
        let now = self.store.now();
        let today = now.date();
        let cal: Vec<String> = (0..14)
            .map(|d| {
                let x = today + Duration::days(d);
                format!("{} {}", x.format("%a"), x)
            })
            .collect();
        Ok(PERSONA
            .replace("{voice}", &crate::persona::voice(&self.cfg.name, &self.cfg.address))
            .replace("{anchors}", &self.anchors_text()?)
            .replace("{household}", &self.household_text()?)
            .replace("{schedules}", &match planner::upcoming_text(&self.store, 7)? { t if t.is_empty() => "none drafted yet".into(), t => t })
            .replace("{name}", &self.cfg.name)
            .replace("{now}", &now.format("%Y-%m-%d %H:%M").to_string())
            .replace("{weekday}", &now.format("%A").to_string())
            .replace("{tz}", &self.cfg.timezone)
            .replace("{calendar}", &cal.join(", "))
            .replace("{snapshot}", &self.store.snapshot()?))
    }

    /// Other members, what they share with this person, and the shared lists' contents.
    fn household_text(&self) -> Result<String> {
        let others: Vec<_> = self.dir.users()?.into_iter().filter(|u| u.id != self.uid).collect();
        if others.is_empty() {
            return Ok(format!("Just {}.", self.cfg.name));
        }
        let mut out = vec![];
        let to_me = self.dir.shares_to(self.uid)?;
        let from_me = self.dir.shares_from(self.uid)?;
        for u in &others {
            let mut line = format!("- {} (you address them as \"{}\")", u.name, u.address);
            if to_me.iter().any(|s| s.owner_id == u.id && s.kind == "calendar") {
                line += "; shares their calendar with you (read-only, use member_schedule)";
            }
            if from_me.iter().any(|s| s.grantee_id == u.id && s.kind == "calendar") {
                line += &format!("; can see {}'s calendar", self.cfg.name);
            }
            out.push(line);
        }
        for (owner, list) in self.shared_lists()? {
            let open: Vec<_> = list.items.iter().filter(|i| !i.checked).map(|i| i.text.clone()).collect();
            out.push(format!("Shared list \"{}\" ({}'s): {}", list.name, owner.name, if open.is_empty() { "empty".into() } else { open.join(", ") }));
        }
        let mine: Vec<String> = from_me.iter().filter(|s| s.kind == "list").filter_map(|s| {
            let who = others.iter().find(|u| u.id == s.grantee_id)?;
            let id: i64 = s.ref_.parse().ok()?;
            let name = self.store.lists().ok()?.into_iter().find(|l| l.id == id)?.name;
            Some(format!("\"{name}\" with {}", who.name))
        }).collect();
        if !mine.is_empty() {
            out.push(format!("{} shares: {}", self.cfg.name, mine.join(", ")));
        }
        Ok(out.join("\n"))
    }

    /// Lists other members have shared with this person, with their owners.
    fn shared_lists(&self) -> Result<Vec<(crate::household::User, crate::store::CheckList)>> {
        let mut out = vec![];
        for sh in self.dir.shares_to(self.uid)?.into_iter().filter(|s| s.kind == "list") {
            let Ok(id) = sh.ref_.parse::<i64>() else { continue };
            let owner = self.dir.user(sh.owner_id)?;
            if let Some(l) = self.dir.store_of(owner.id)?.lists()?.into_iter().find(|l| l.id == id) {
                out.push((owner, l));
            }
        }
        Ok(out)
    }

    /// Which store (and exact list name) a list name refers to: the user's own list, else a list shared
    /// with them, else a new list of their own.
    fn list_target(&self, name: &str) -> Result<(Arc<Store>, String)> {
        let n = name.trim().to_lowercase();
        let own = self.store.lists()?;
        if let Some(l) = own.iter().find(|l| l.name.to_lowercase() == n) {
            return Ok((self.store.clone(), l.name.clone()));
        }
        let shared = self.shared_lists()?;
        if let Some((o, l)) = shared.iter().find(|(_, l)| l.name.to_lowercase() == n) {
            return Ok((self.dir.store_of(o.id)?, l.name.clone()));
        }
        if let Some(l) = own.iter().find(|l| l.name.to_lowercase().contains(&n)) {
            return Ok((self.store.clone(), l.name.clone()));
        }
        if let Some((o, l)) = shared.iter().find(|(_, l)| l.name.to_lowercase().contains(&n)) {
            return Ok((self.dir.store_of(o.id)?, l.name.clone()));
        }
        Ok((self.store.clone(), name.trim().to_string()))
    }

    fn other_member(&self, name: &str) -> Result<crate::household::User> {
        match self.dir.member_named(name)? {
            Some(u) if u.id != self.uid => Ok(u),
            Some(_) => bail!("that's {} themself", self.cfg.name),
            None => {
                let names: Vec<String> = self.dir.users()?.into_iter().filter(|u| u.id != self.uid).map(|u| u.name).collect();
                bail!("no household member called {name:?}{}", if names.is_empty() { " (no one else lives here)".into() } else { format!("; members: {}", names.join(", ")) })
            }
        }
    }

    fn anchors_text(&self) -> Result<String> {
        let v = self.store.anchors()?;
        if v.is_empty() {
            return Ok("none yet".into());
        }
        Ok(v.iter()
            .map(|x| format!("  anchor#{} {} {}–{} {}{}{}", x.id, x.title, x.start, x.end,
                x.days.clone().or(x.date.clone()).unwrap_or_default(), if x.active { "" } else { " (paused)" },
                if x.skips.is_empty() { String::new() } else { format!(" (off on {})", x.skips.join(", ")) }))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    fn ctx(&self) -> planner::Ctx<'_> {
        planner::Ctx { store: &self.store, llm: &self.llm, cfg: &self.cfg }
    }

    /// Execute one tool call. Returns (result for the model, short human summary).
    pub async fn run_tool(&self, name: &str, a: &Value) -> Result<(Value, String)> {
        let st = &self.store;
        Ok(match name {
            "add_anchor" | "update_anchor" => {
                let input = AnchorInput {
                    title: s(a, "title"), area: s(a, "area"), days: s(a, "days"), date: s(a, "date"),
                    start: s(a, "start"), end: s(a, "end"), active: a["active"].as_bool(),
                };
                let x = if name == "add_anchor" {
                    st.add_anchor(&input)?
                } else {
                    st.update_anchor(i(a, "anchor_id").ok_or_else(|| anyhow!("missing anchor_id"))?, &input)?
                };
                let when = x.days.clone().or(x.date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .map(|d| d.format("%a %b %-d").to_string())).unwrap_or_default();
                (json!({"anchor": x.id, "title": x.title, "when": when, "start": x.start, "end": x.end}),
                 format!("{} {} · {} {}–{}", if name == "add_anchor" { "Anchor" } else { "Updated" }, x.title, when, x.start, x.end))
            }
            "skip_commitments" | "restore_commitments" => {
                let d = crate::store::parse_date(s(a, "date").as_deref(), st.today())?.ok_or_else(|| anyhow!("missing date"))?;
                let ids: Vec<i64> = a["anchor_ids"].as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_i64()).collect();
                let mut names = vec![];
                for id in ids {
                    let x = if name == "skip_commitments" { st.skip_anchor(id, &d)? } else { st.unskip_anchor(id, &d)? };
                    names.push(x.title);
                }
                let day = chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")?;
                let when = day.format("%a %b %-d");
                let still: Vec<String> = st.anchors_for(day)?.iter().map(|x| format!("anchor#{} {} {}–{}", x.id, x.title, x.start, x.end)).collect();
                (json!({"date": d, "commitments": names, "still_on_that_day": still,
                        "hint": "Check whether any commitment still on that day only exists because of the ones taken off (e.g. a commute to work); if so, skip it too."}),
                 format!("{} {} on {when}", if name == "skip_commitments" { "Off:" } else { "Back on:" }, names.join(", ")))
            }
            "remove_anchor" => {
                let id = i(a, "anchor_id").ok_or_else(|| anyhow!("missing anchor_id"))?;
                let x = st.anchor(id)?;
                st.delete_anchor(id)?;
                (json!({"removed_anchor": id}), format!("Removed {}", x.title))
            }
            "replan_today" | "plan_days" if self.planned.load(std::sync::atomic::Ordering::Relaxed) => {
                (json!({"error": "Already re-planned once for this message. Do not plan again; adjust with move_block/add_block/remove_block if needed, then reply."}),
                 "Skipped a repeat re-plan".into())
            }
            "plan_days" => {
                self.planned.store(true, std::sync::atomic::Ordering::Relaxed);
                let start = crate::store::parse_date(s(a, "start_date").as_deref(), st.today())?.unwrap_or(st.today().to_string());
                let start = chrono::NaiveDate::parse_from_str(&start, "%Y-%m-%d")?;
                let n = i(a, "days").unwrap_or(1).clamp(1, 7) as usize;
                let opts = PlanOptions { instructions: s(a, "instructions"), force: a["force"].as_bool().unwrap_or(false) };
                let days = planner::plan_range(&self.ctx(), start, n, &opts).await?;
                let label = if n == 1 { start.format("%a %b %-d").to_string() } else { format!("{n} days from {}", start.format("%a %b %-d")) };
                (planner::summarize_for_reply(&days), format!("Drafted schedule: {label}"))
            }
            "replan_today" => {
                self.planned.store(true, std::sync::atomic::Ordering::Relaxed);
                let opts = PlanOptions { instructions: s(a, "instructions"), force: true };
                let day = planner::plan_day(&self.ctx(), st.today(), &opts).await?;
                (planner::summarize_for_reply(&[day]), "Re-planned the rest of today".into())
            }
            "show_schedule" => {
                let d = crate::store::parse_date(s(a, "date").as_deref(), st.today())?.unwrap_or(st.today().to_string());
                let day = st.day_schedule(chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")?)?;
                (json!({"date": d, "status": day.status, "summary": day.summary, "schedule": planner::day_text(&day, true)}), format!("Looked at {d}"))
            }
            "move_block" => {
                let id = i(a, "block_id").ok_or_else(|| anyhow!("missing block_id"))?;
                let b = st.update_block(id, &BlockInput { start: s(a, "start"), end: s(a, "end"), date: s(a, "date"), title: s(a, "title"), ..Default::default() })?;
                (json!({"block": b.id, "date": b.date, "start": b.start, "end": b.end, "title": b.title}),
                 format!("Moved {} → {} {}–{}", b.title, b.date, b.start, b.end))
            }
            "add_block" => {
                let b = st.add_block(&BlockInput { date: s(a, "date"), start: s(a, "start"), end: s(a, "end"), title: s(a, "title"),
                                                   kind: s(a, "kind"), task_id: i(a, "task_id"), ..Default::default() })?;
                (json!({"block": b.id}), format!("Added {} {}–{} on {}", b.title, b.start, b.end, b.date))
            }
            "remove_block" => {
                let id = i(a, "block_id").ok_or_else(|| anyhow!("missing block_id"))?;
                let b = st.block(id)?;
                st.delete_block(id)?;
                (json!({"removed_block": id}), format!("Removed {} from {}", b.title, b.date))
            }
            "complete_block" => {
                let id = i(a, "block_id").ok_or_else(|| anyhow!("missing block_id"))?;
                let status = s(a, "status").filter(|x| x == "skipped").unwrap_or_else(|| "done".into());
                let (b, msg) = st.set_block_status(id, &status)?;
                (json!({"block": b.id, "status": b.status, "task": msg}), msg.unwrap_or_else(|| format!("{} marked {status}", b.title)))
            }
            "add_task" => {
                let key = s(a, "title").unwrap_or_default().trim().to_lowercase();
                let existing = self.added.lock().unwrap().get(&key).copied();
                if let Some(id) = existing {
                    // The model re-adding what it just created (e.g. to attach a reminder): update instead.
                    let mut inp = task_input(a);
                    inp.title = None;
                    let t = st.update_task(id, &inp)?;
                    let mut sum = format!("Updated “{}”", t.title);
                    if let Some(r) = &t.remind_at { sum += &format!(" · reminder {r}"); }
                    return Ok((json!({"already_added_this_turn":id,"updated_task":id,"title":t.title,"due":t.due_date,"remind_at":t.remind_at,
                                      "note":"This item already existed, so it was updated rather than duplicated. Use update_task to change items."}), sum));
                }
                let t = st.add_task(&task_input(a))?;
                self.added.lock().unwrap().insert(key, t.id);
                let mut sum = format!("Added “{}”", t.title);
                if let Some(d) = t.due_date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
                    sum += &format!(" · due {}", d.format("%a %b %-d"));
                }
                if let Some(r) = &t.remind_at { sum += &format!(" · reminder {r}"); }
                if let Some(r) = &t.recur_text { sum += &format!(" · {r}"); }
                (json!({"created_task":t.id,"title":t.title,"due":t.due_date,"remind_at":t.remind_at,"recur":t.recur,"area":t.area}), sum)
            }
            "update_task" => {
                let id = i(a, "task_id").ok_or_else(|| anyhow!("missing task_id"))?;
                let t = st.update_task(id, &task_input(a))?;
                (json!({"updated_task":id,"title":t.title,"due":t.due_date,"remind_at":t.remind_at,"recur":t.recur}),
                 format!("Updated “{}”", t.title))
            }
            "complete_tasks" => {
                let ids = ints(a, "task_ids");
                if ids.is_empty() { bail!("no task_ids given"); }
                let msgs: Vec<String> = ids.iter().map(|id| st.complete_task(*id).map(|(_, m)| m)).collect::<Result<_>>()?;
                (json!(msgs), msgs.join(" "))
            }
            "snooze_task" => {
                let id = i(a, "task_id").ok_or_else(|| anyhow!("missing task_id"))?;
                let t = st.snooze_task(id, i(a, "minutes"), s(a, "until").as_deref())?;
                (json!({"snoozed":t.title,"remind_at":t.remind_at}), format!("Snoozed “{}” to {}", t.title, t.remind_at.unwrap_or_default()))
            }
            "skip_occurrence" => {
                let id = i(a, "task_id").ok_or_else(|| anyhow!("missing task_id"))?;
                let (t, msg) = st.cancel_task(id)?;
                (json!({"task": t.id, "status": t.status, "due": t.due_date}), msg)
            }
            "drop_task" => {
                let id = i(a, "task_id").ok_or_else(|| anyhow!("missing task_id"))?;
                let t = st.set_task_status(id, "dropped")?;
                (json!({"dropped":t.title}), format!("Dropped “{}”", t.title))
            }
            "find_tasks" => {
                let status = s(a, "status").unwrap_or_else(|| "open".into());
                let rows = st.tasks(&status, s(a, "search").as_deref())?;
                let v: Vec<Value> = rows.iter().take(30).map(|t| json!({"id":t.id,"title":t.title,"due":t.due_date,"status":t.status})).collect();
                (json!(v), format!("Searched tasks ({} found)", rows.len()))
            }
            "add_list_items" => {
                let (target, name) = self.list_target(&req(a, "list")?)?;
                let (list, added) = target.add_list_items(&name, &strs(a, "items"), s(a, "area").as_deref())?;
                (json!({"list":list,"added":added}), format!("{list}: +{}", added.join(", ")))
            }
            "check_list_items" => {
                let (target, name) = self.list_target(&req(a, "list")?)?;
                let (changed, missing) = target.check_list_items(&name, &strs(a, "items"), true)?;
                (json!({"checked":changed,"not_found":missing}), format!("Checked off {}", changed.join(", ")))
            }
            "log_metric" => {
                let v = num(a, "value").ok_or_else(|| anyhow!("missing numeric value"))?;
                let m = st.log_metric(&req(a, "metric")?, v, s(a, "at").as_deref(), &s(a, "note").unwrap_or_default(), &s(a, "unit").unwrap_or_default())?;
                (json!({"name":m.name,"unit":m.unit,"latest":m.latest,"change_7d":m.change_7d,"change_30d":m.change_30d,
                        "change_total":m.change_total,"target":m.target,"to_target":m.to_target,"entries":m.count}),
                 format!("Logged {} {v}{}", m.name, m.unit))
            }
            "create_metric" => {
                let m = st.add_metric(&MetricInput {
                    name: s(a, "name"), unit: s(a, "unit"), direction: s(a, "direction"), target: num(a, "target"),
                    area: s(a, "area"), remind_time: s(a, "remind_time"),
                })?;
                (json!({"created_metric":m.name}), format!("Now tracking {}", m.name))
            }
            "metric_history" => {
                let id = st.metric_id(&req(a, "metric")?)?;
                let e = st.metric_entries(id, Some(i(a, "days").unwrap_or(30)))?;
                (json!(e.iter().map(|e| json!({"at":e.at,"value":e.value})).collect::<Vec<_>>()), "Looked up history".into())
            }
            "add_goal" => {
                let g = st.add_goal(&GoalInput {
                    title: s(a, "title"), area: s(a, "area"), why: s(a, "why"), target_date: s(a, "target_date"),
                    metric: s(a, "metric"), target_value: num(a, "target_value"), ..Default::default()
                })?;
                (json!({"created_goal":g.id,"title":g.title,"pct":g.pct}), format!("New goal: {}", g.title))
            }
            "update_goal" => {
                let id = i(a, "goal_id").ok_or_else(|| anyhow!("missing goal_id"))?;
                let g = st.update_goal(id, &GoalInput {
                    title: s(a, "title"), why: s(a, "why"), status: s(a, "status"), progress: i(a, "progress"),
                    target_date: s(a, "target_date"), target_value: num(a, "target_value"), ..Default::default()
                })?;
                (json!({"updated_goal":id,"status":g.status,"pct":g.pct}), format!("Updated goal “{}”", g.title))
            }
            "add_note" => {
                let n = st.add_note(&req(a, "text")?, &s(a, "kind").unwrap_or_else(|| "note".into()), s(a, "area").as_deref())?;
                (json!({"saved_note":n.id,"kind":n.kind}), format!("Saved {}", n.kind))
            }
            "add_area" => {
                let name = req(a, "name")?;
                let id = st.add_area(&name, &s(a, "icon").unwrap_or_default(), "")?;
                (json!({"created_area":id}), format!("New area: {name}"))
            }
            "suggest_to" => {
                let to = self.other_member(&req(a, "member")?)?;
                let title = req(a, "title")?;
                let today = st.today();
                let mut item = json!({"kind": s(a, "kind").unwrap_or_else(|| "todo".into()), "estimate_min": i(a, "estimate_min")});
                if let Some(d) = crate::store::parse_date(s(a, "due_date").as_deref(), today)? { item["due_date"] = json!(d); }
                match crate::store::parse_time(s(a, "due_time").as_deref())? {
                    Some(t) => { item["due_time"] = json!(t); item["kind"] = json!("task"); }
                    // A day but no time: a to-do planned for that day, fitted into their schedule.
                    None => {
                        item["kind"] = json!("todo");
                        if let Some(d) = item.as_object_mut().and_then(|o| o.remove("due_date")) { item["do_date"] = d; }
                    }
                }
                let notes = s(a, "notes").unwrap_or_default();
                let sg = crate::household::propose(&self.dir, &self.cfg.telegram, self.uid, to.id, &title, &notes, &item).await?;
                (json!({"suggested_to": to.name, "title": sg.title, "status": "pending: they will accept or decline; tell the user it is up to them"}),
                 format!("Suggested to {}: “{}”", to.name, sg.title))
            }
            "member_schedule" => {
                let who = self.other_member(&req(a, "member")?)?;
                if !self.dir.can_see_calendar(who.id, self.uid) {
                    bail!("{} hasn't shared their calendar with {}", who.name, self.cfg.name);
                }
                let iso = crate::store::parse_date(s(a, "date").as_deref(), st.today())?.unwrap_or(st.today().to_string());
                let d = chrono::NaiveDate::parse_from_str(&iso, "%Y-%m-%d")?;
                let day = self.dir.store_of(who.id)?.day_schedule(d)?;
                let blocks: Vec<String> = day.blocks.iter().map(|b| format!("{}–{} {}", b.start, b.end, b.title)).collect();
                (json!({"member": who.name, "date": iso, "blocks": blocks}), format!("Looked at {}'s schedule for {}", who.name, d.format("%a %b %-d")))
            }
            other => bail!("unknown tool {other}"),
        })
    }

    /// Process a user message end-to-end.
    pub async fn handle(&self, text: &str, channel: &str) -> Result<Reply> {
        // One message at a time; an identical message already waiting/being handled is not run twice.
        {
            let mut inflight = self.inflight.lock().unwrap();
            if !inflight.insert(text.trim().to_lowercase()) {
                return Ok(Reply { reply: format!("I'm still seeing to that very request, {} — one moment.", self.cfg.address), actions: vec![] });
            }
        }
        let key = text.trim().to_lowercase();
        let _turn = self.turn.lock().await;
        let out = self.handle_inner(text, channel).await;
        self.inflight.lock().unwrap().remove(&key);
        out
    }

    async fn handle_inner(&self, text: &str, channel: &str) -> Result<Reply> {
        self.planned.store(false, std::sync::atomic::Ordering::Relaxed);
        self.added.lock().unwrap().clear();
        let history = self.store.recent_messages(10, 12)?;
        self.store.log_message(channel, "user", text)?;
        let mut messages = vec![json!({"role":"system","content":self.system_prompt()?})];
        messages.extend(history.iter().map(|m| json!({"role":m.role,"content":m.content})));
        messages.push(json!({"role":"user","content":text}));

        let mut actions = vec![];
        let mut reply = String::new();
        let mut finished = false;
        for _ in 0..6 {
            let msg = match self.llm.chat(&messages, Some(&TOOLS), false, 0.4).await {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("LLM unavailable: {e:#}");
                    reply = format!("My apologies, {} — I find myself momentarily without my faculties (the local model isn't answering). \
                             The shortcuts still work: /today, /plan, /lists, /checkin. Do try me again shortly.", self.cfg.address);
                    finished = true;
                    break;
                }
            };
            let calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
            if calls.is_empty() {
                reply = msg["content"].as_str().unwrap_or_default().trim().to_string();
                finished = true;
                break;
            }
            messages.push(json!({"role":"assistant","content":msg["content"].as_str().unwrap_or(""),"tool_calls":calls}));
            for c in &calls {
                let fname = c["function"]["name"].as_str().unwrap_or_default().to_string();
                let args: Value = match &c["function"]["arguments"] {
                    Value::String(s) => serde_json::from_str(s).unwrap_or(json!({})),
                    v @ Value::Object(_) => v.clone(),
                    _ => json!({}),
                };
                tracing::info!("tool {fname} {args}");
                let result = match self.run_tool(&fname, &args).await {
                    Ok((v, summary)) => {
                        actions.push(Action { tool: fname.clone(), ok: true, summary });
                        v
                    }
                    Err(e) => {
                        tracing::warn!("tool {fname} failed: {e:#}");
                        actions.push(Action { tool: fname.clone(), ok: false, summary: format!("{e}") });
                        json!({"error": e.to_string()})
                    }
                };
                messages.push(json!({"role":"tool","tool_call_id":c["id"].as_str().unwrap_or(&fname),
                                     "name":fname,"content":result.to_string()}));
            }
        }
        if !finished && reply.is_empty() {
            reply = actions.iter().filter(|a| a.ok).map(|a| a.summary.clone()).collect::<Vec<_>>().join("\n");
        }
        if reply.is_empty() {
            reply = if actions.is_empty() { format!("I beg your pardon, {} — I didn't quite follow. Would you put it another way?", self.cfg.address) } else { format!("Very good, {}.", self.cfg.address) };
        }
        self.store.log_message(channel, "assistant", &reply)?;
        Ok(Reply { reply, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repeated_add_in_one_turn_updates_instead_of_duplicating() {
        let conn = crate::db::open(std::path::Path::new(":memory:")).unwrap();
        let cfg = Config::default();
        let agent = Agent {
            store: Arc::new(Store::new(conn, chrono_tz::America::Chicago)),
            llm: Arc::new(Llm::new(cfg.llm.clone())),
            cfg,
            turn: Default::default(),
            inflight: Default::default(),
            planned: Default::default(),
            added: Default::default(),
            dir: Arc::new(crate::household::Directory::open(std::path::Path::new(":memory:"), chrono_tz::America::Chicago).unwrap()),
            uid: 1,
        };
        // First pass: both items without reminders; second pass: same items "with reminders".
        agent.run_tool("add_task", &json!({"title":"Water the plants","kind":"task","due_date":"2026-12-03"})).await.unwrap();
        agent.run_tool("add_task", &json!({"title":"Plumber visits","kind":"task","due_date":"2026-12-04"})).await.unwrap();
        let (v, _) = agent.run_tool("add_task", &json!({"title":"water the plants ","kind":"task","due_date":"2026-12-03","remind_at":"2026-12-03 09:00"})).await.unwrap();
        assert!(v["already_added_this_turn"].is_i64());
        agent.run_tool("add_task", &json!({"title":"Plumber visits","kind":"task","due_date":"2026-12-04","remind_at":"2026-12-04 08:00"})).await.unwrap();
        let open = agent.store.tasks("open", None).unwrap();
        assert_eq!(open.len(), 2);
        assert!(open.iter().all(|t| t.remind_at.is_some()));
    }

    #[tokio::test]
    async fn household_sharing_and_suggestions() {
        use crate::household::{Directory, Settings};
        let tmp = std::env::temp_dir().join(format!("alfred-hh-{}", crate::config::random_token(6)));
        std::fs::create_dir_all(&tmp).unwrap();
        let dir = Arc::new(Directory::open(&tmp.join("household.db"), chrono_tz::America::Chicago).unwrap());
        let sam = dir.add_user("sam", "Sam", "sir", "password-1", &tmp.join("sam.db"), &Settings::default()).unwrap();
        let jo = dir.add_user("jo", "Jo", "ma'am", "password-2", &tmp.join("jo.db"), &Settings::default()).unwrap();
        let cfg = Config::default();
        let llm = Arc::new(Llm::new(cfg.llm.clone()));
        let a = crate::app::App::for_user(&cfg, dir.clone(), llm.clone(), sam.clone()).unwrap();
        let b = crate::app::App::for_user(&cfg, dir.clone(), llm, jo.clone()).unwrap();
        assert!(b.agent.system_prompt().unwrap().contains("(you address them as \"sir\")"));

        // Sam's groceries, shared with Jo: Jo's "add to groceries" lands on Sam's list, not a new one.
        a.store.add_list_items("Groceries", &["bread".into()], None).unwrap();
        a.store.add_list_items("Gift ideas", &["watch".into()], None).unwrap();
        let g = a.store.list_id("Groceries", false, None).unwrap();
        dir.set_share(sam.id, jo.id, "list", &g.to_string(), true).unwrap();
        b.agent.run_tool("add_list_items", &json!({"list":"groceries","items":["milk"]})).await.unwrap();
        assert!(b.store.lists().unwrap().is_empty());
        assert!(a.store.lists().unwrap().iter().any(|l| l.name == "Groceries" && l.items.iter().any(|i| i.text == "milk")));
        // The unshared list stays invisible: Jo asking for "gift ideas" makes Jo's own list.
        b.agent.run_tool("add_list_items", &json!({"list":"Gift ideas","items":["scarf"]})).await.unwrap();
        assert!(!a.store.lists().unwrap().iter().any(|l| l.items.iter().any(|i| i.text == "scarf")));

        // Calendars are private until shared.
        assert!(b.agent.run_tool("member_schedule", &json!({"member":"Sam","date":"today"})).await.is_err());
        dir.set_share(sam.id, jo.id, "calendar", "", true).unwrap();
        assert!(b.agent.run_tool("member_schedule", &json!({"member":"Sam","date":"today"})).await.is_ok());

        // A suggestion adds nothing to Jo's list until she accepts.
        a.agent.run_tool("suggest_to", &json!({"member":"Jo","title":"Collect the parcel","due_date":"tomorrow"})).await.unwrap();
        assert!(b.store.tasks("open", None).unwrap().is_empty());
        let (incoming, _) = dir.suggestions_for(jo.id).unwrap();
        assert_eq!(incoming.len(), 1);
        assert!(crate::household::answer(&dir, &cfg.telegram, sam.id, incoming[0].id, true).await.is_err(), "only the recipient answers");
        crate::household::answer(&dir, &cfg.telegram, jo.id, incoming[0].id, true).await.unwrap();
        let jo_tasks = b.store.tasks("open", None).unwrap();
        assert_eq!(jo_tasks.len(), 1);
        assert_eq!(jo_tasks[0].title, "Collect the parcel");
        assert!(a.store.tasks("open", None).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
