//! Draft daily schedules: Gemma lays out time blocks in the free time between anchors; Rust validates them.

use crate::config::Config;
use crate::llm::Llm;
use crate::store::Store;
use crate::schedule::{DaySchedule, NewBlock, fmt_min, norm_kind, to_min};
use crate::store::{Task, effective_weight};
use anyhow::Result;
use chrono::{Duration, NaiveDate, Timelike};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// What the planner needs: the data, the model, and the user's settings.
pub struct Ctx<'a> {
    pub store: &'a Store,
    pub llm: &'a Llm,
    pub cfg: &'a Config,
}

#[derive(Debug, Clone, Default)]
pub struct PlanOptions {
    /// Extra guidance for this plan ("keep it light, I'm tired").
    pub instructions: Option<String>,
    /// Re-plan the day even if it was hand-edited or approved.
    pub force: bool,
}

const SYSTEM: &str = "{voice}\n\nYou are drafting a realistic time-blocked schedule for one day of {name}'s. You are excellent at planning: protect focus time, batch small chores, respect energy levels, leave breathing room, and never \
overfill a day. Respond with JSON only.";

const ASK: &str = r#"Draft the schedule for {day}.

Planning window: {window}
{off}
Fixed blocks already on the calendar (do NOT include or move these): {fixed}
FREE SLOTS you may schedule into: {free}
{name}'s preferences: {prefs}
{instructions}
MUST-DO items for this day (place all of them if at all possible):
{must}

TO-DO BACKLOG (things to get done eventually — fill free time with the best of these, as many as comfortably fit; follow the special instructions when choosing, e.g. home projects on a day off):
{optional}

Rules:
- Every block must sit entirely inside one FREE SLOT (or an "Also available" window, respecting its restriction). No overlaps. Times are HH:MM in 24h on 5-minute boundaries.
- Items show their area in parentheses — use it to match "Also available" windows (e.g. Business items during work hours).
- Use each item's estimate (minutes). Habits go at sensible times for what they are (near their preferred time if given); to-dos go wherever they fit best.
- Importance runs 0.0–1.0. Place high-importance items first and give them the best time of day; if everything can't fit, leave out the LOWEST-importance items (list unplaced must-dos in "unplaced").
- Put demanding work in the best focus time. Long items (90+ min) may be split into 2-3 sessions — every session keeps the item's task_id (title them "… (1/2)", "… (2/2)").
- Every MUST-DO item gets its own block with its task_id, even short ones (5-15 min is fine). Only quick backlog to-dos may be batched into an "admin" block.
- Leave unscheduled time EMPTY. Do not invent filler like "relaxation", "morning routine" or long buffers; buffers are at most 15 minutes.
- Include a lunch ("meal") if the window spans midday, and short breaks between long stretches.
- Fill no more than ~75% of the free time. White space is a feature.
- Use task_id only from the lists above; blocks that aren't a specific item use task_id null.
- kind is one of: task, habit, focus, admin, break, meal, buffer.

Return:
{"summary": "1-2 sentences, in your voice addressed to {address}, on the shape of the day (what matters most, where the focus time is)",
 "blocks": [{"start": "HH:MM", "end": "HH:MM", "title": "short label", "kind": "task", "task_id": 12, "notes": "optional short note"}],
 "unplaced": [ids of MUST-DO items you could not fit]}"#;

fn round_up5(m: i64) -> i64 {
    (m + 4) / 5 * 5
}

/// Subtract busy intervals from a window.
fn free_slots(ws: i64, we: i64, busy: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut busy: Vec<(i64, i64)> = busy.iter().copied().filter(|(s, e)| e > s).collect();
    busy.sort();
    let mut out = vec![];
    let mut cur = ws;
    for (s, e) in busy {
        if s > cur {
            out.push((cur, s.min(we)));
        }
        cur = cur.max(e);
        if cur >= we {
            break;
        }
    }
    if cur < we {
        out.push((cur, we));
    }
    out.into_iter().filter(|(s, e)| e - s >= 10).collect()
}

/// Time a block may go in. `area` = inside a container anchor (e.g. Work → Business): only that area's tasks,
/// or task-less focus/admin/meal/break/buffer blocks, may be placed there.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub s: i64,
    pub e: i64,
    pub area: Option<i64>,
    /// Container long enough to be real working time (task-less focus/admin/meals allowed).
    pub roomy: bool,
}

fn allowed(slot: &Slot, b: &NewBlock, task_area: &HashMap<i64, Option<i64>>) -> bool {
    match slot.area {
        None => true,
        Some(a) => match b.task_id {
            Some(t) => task_area.get(&t).copied().flatten() == Some(a),
            None => slot.roomy && matches!(b.kind.as_str(), "focus" | "admin" | "meal" | "break" | "buffer"),
        },
    }
}

/// Keep only blocks that sit inside permitted time without overlapping each other.
fn fit(mut blocks: Vec<NewBlock>, slots: &[Slot], task_area: &HashMap<i64, Option<i64>>) -> Vec<NewBlock> {
    blocks.sort_by_key(|b| b.start);
    let mut out: Vec<NewBlock> = vec![];
    for mut b in blocks {
        b.start = round_up5(b.start);
        b.end = round_up5(b.end);
        if let Some(prev) = out.last() {
            if b.start < prev.end {
                let dur = b.end - b.start;
                b.start = prev.end;
                b.end = b.start + dur;
            }
        }
        let Some(slot) = slots.iter().find(|x| b.start >= x.s && b.start < x.e && allowed(x, &b, task_area)) else { continue };
        b.end = b.end.min(slot.e);
        if b.end - b.start >= 10 {
            out.push(b);
        }
    }
    out
}

/// A task happens at a set time of day and is pinned there; habits and to-dos are placed flexibly.
fn time_of_day(t: &Task) -> Option<i64> {
    if t.kind != "task" { return None; }
    t.due_time.as_deref().and_then(to_min)
}

fn est(t: &Task, default: i64) -> i64 {
    t.estimate_min.unwrap_or(if t.kind == "habit" { 15 } else { default }).clamp(5, 480)
}

fn item_line(t: &Task, default: i64, overdue: bool, usual: &HashMap<i64, i64>) -> String {
    let mut s = format!("- task_id {}: {} (importance {:.2}, ~{} min", t.id, t.title, effective_weight(t), est(t, default));
    if let Some(a) = &t.area { s += &format!(", {a}"); }
    if t.priority == 1 { s += ", HIGH priority"; }
    s += match t.kind.as_str() { "habit" => ", habit", "todo" => ", to-do", _ => ", task" };
    if t.kind == "habit" {
        if let Some(m) = preferred_start(t, usual) { s += &format!(", usually around {}", fmt_min(m)); }
    }
    if let Some(r) = t.remind_at.as_deref().and_then(|r| r.get(11..16)) { s += &format!(", reminder set for {r} so place it at or after then"); }
    if overdue { s += &format!(", OVERDUE since {}", t.due_date.as_deref().unwrap_or("?")); }
    if let Some(d) = &t.due_date { if !overdue { s += &format!(", {} {d}", if t.kind == "todo" { "deadline" } else { "due" }); } }
    if let Some(g) = &t.goal { s += &format!(", for goal \"{g}\""); }
    s + ")"
}

/// Deterministic fallback when the model is unavailable or returns nothing usable.
/// When in the day an item belongs: its preferred time, where it usually sits, or common sense.
fn preferred_start(t: &Task, usual: &HashMap<i64, i64>) -> Option<i64> {
    if let Some(m) = t.due_time.as_deref().and_then(to_min) { return Some(m); }
    if let Some(m) = usual.get(&t.id) { return Some(*m); }
    let title = t.title.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|k| title.contains(k));
    if has(&["dinner", "supper"]) { Some(17 * 60 + 30) }
    else if has(&["dishes", "kitchen clean", "tidy up", "wind down", "bedtime", "lay out"]) { Some(19 * 60) }
    else if has(&["breakfast"]) { Some(7 * 60) }
    else if has(&["lunch"]) { Some(12 * 60) }
    else { None }
}

fn greedy(must: &[&Task], optional: &[&Task], free: &[Slot], default: i64, usual: &HashMap<i64, i64>) -> (Vec<NewBlock>, Vec<i64>) {
    let mut slots: Vec<Slot> = free.to_vec();
    let mut out = vec![];
    // Lunch first if noon is open.
    if let Some(i) = slots.iter().position(|x| x.s <= 720 && x.e >= 750) {
        let x = slots[i].clone();
        out.push(NewBlock { start: 720, end: 750, title: "Lunch".into(), kind: "meal".into(), task_id: None, anchor_id: None, notes: String::new() });
        let parts = [Slot { s: x.s, e: 720, ..x.clone() }, Slot { s: 750, e: x.e, ..x.clone() }];
        slots.splice(i..=i, parts.into_iter().filter(|p| p.e - p.s >= 10));
    }
    let total_free: i64 = free.iter().map(|x| x.e - x.s).sum();
    let mut used = 0;
    let mut unplaced = vec![];
    let mut place = |t: &Task, optional: bool, used: &mut i64| -> bool {
        let dur = est(t, default);
        if optional && (*used + dur) as f64 > total_free as f64 * 0.75 {
            return false;
        }
        // Prefer the task's own area container (e.g. Business work in work hours), then general time.
        let mut order: Vec<usize> = (0..slots.len()).filter(|i| slots[*i].area.is_some() && slots[*i].area == t.area_id).collect();
        order.extend((0..slots.len()).filter(|i| slots[*i].area.is_none()));
        // With a natural time of day, take the spot closest to it; otherwise the earliest that fits.
        let pref = preferred_start(t, usual);
        let best = order.into_iter()
            .filter(|i| slots[*i].e - slots[*i].s >= dur)
            .map(|i| {
                let x = &slots[i];
                let start = pref.map(|p| round_up5(p).clamp(x.s, x.e - dur)).unwrap_or(x.s);
                (i, start, pref.map(|p| (start - p).abs()).unwrap_or(0))
            })
            .min_by_key(|(_, _, dist)| *dist);
        let Some((i, start, _)) = best else { return false };
        let x = slots[i].clone();
        let kind = if t.kind == "habit" { "habit" } else { "task" };
        out.push(NewBlock { start, end: start + dur, title: t.title.clone(), kind: kind.into(),
                            task_id: Some(t.id), anchor_id: None, notes: String::new() });
        let parts = [Slot { e: start, ..x.clone() }, Slot { s: start + dur + 5, ..x.clone() }];
        slots.splice(i..=i, parts.into_iter().filter(|p| p.e - p.s >= 10));
        *used += dur;
        true
    };
    let mut sorted_must: Vec<&&Task> = must.iter().collect();
    sorted_must.sort_by(|a, b| effective_weight(b).total_cmp(&effective_weight(a)));
    for t in sorted_must {
        if !place(t, false, &mut used) {
            unplaced.push(t.id);
        }
    }
    for t in optional {
        place(t, true, &mut used);
    }
    out.sort_by_key(|b| b.start);
    (out, unplaced)
}

fn parse_blocks(v: &Value, allowed: &HashSet<i64>) -> Vec<NewBlock> {
    v["blocks"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|b| {
                    let start = to_min(b["start"].as_str()?)?;
                    let end = to_min(b["end"].as_str()?)?;
                    if end <= start {
                        return None;
                    }
                    let task_id = b["task_id"].as_i64().or_else(|| b["task_id"].as_str().and_then(|s| s.parse().ok())).filter(|id| allowed.contains(id));
                    let title = b["title"].as_str().unwrap_or("").trim().to_string();
                    if title.is_empty() {
                        return None;
                    }
                    let mut kind = norm_kind(b["kind"].as_str());
                    if kind == "anchor" {
                        kind = "task".into();
                    }
                    Some(NewBlock { start, end, title, kind, task_id, anchor_id: None, notes: b["notes"].as_str().unwrap_or("").to_string() })
                })
                .collect()
        })
        .unwrap_or_default()
}

const WEIGH_SYSTEM: &str = "You are Alfred, {name}'s chief of staff. You judge how important tasks are. Respond with JSON only.";
const WEIGH_ASK: &str = r#"For each item give an importance weight from 0.0 to 1.0, and a realistic estimate in minutes of how long it takes {name} (a whole garage clean-out is hours, not minutes):
1.0 vital (health/safety, legal or money deadlines, people hurt if missed) · 0.8 important with real consequences, or directly advances an active goal · 0.5 normal · 0.3 nice-to-have · 0.1 trivial.
Consider {name}'s active goals: {goals}

Tasks:
{tasks}

Return {"weights": [{"task_id": 1, "weight": 0.5, "estimate_min": 45}]}"#;

/// Ask the model to weight any tasks that don't have an importance yet. Returns how many were weighted.
pub async fn weigh_unweighted(ctx: &Ctx<'_>) -> Result<usize> {
    let tasks = ctx.store.unweighted(40)?;
    if tasks.is_empty() {
        return Ok(0);
    }
    let goals: Vec<String> = ctx.store.goals("active")?.into_iter().map(|g| format!("{} ({})", g.title, g.why)).collect();
    let lines: Vec<String> = tasks.iter().map(|t| {
        let mut s = format!("- task_id {}: {} ({})", t.id, t.title, t.kind);
        if let Some(a) = &t.area { s += &format!(" [{a}]"); }
        if let Some(d) = &t.due_date { s += &format!(" due {d}"); }
        if let Some(r) = &t.recur { s += &format!(" repeats {r}"); }
        if let Some(g) = &t.goal { s += &format!(" for goal \"{g}\""); }
        if !t.notes.is_empty() { s += &format!(" — {}", t.notes.chars().take(120).collect::<String>()); }
        s
    }).collect();
    let ask = WEIGH_ASK.replace("{goals}", &if goals.is_empty() { "none".into() } else { goals.join("; ") })
        .replace("{tasks}", &lines.join("\n")).replace("{name}", &ctx.cfg.name);
    let v = ctx.llm.json_n(&WEIGH_SYSTEM.replace("{name}", &ctx.cfg.name), &ask, 8000).await?;
    let ids: HashSet<i64> = tasks.iter().map(|t| t.id).collect();
    let mut n = 0;
    for w in v["weights"].as_array().cloned().unwrap_or_default() {
        let Some(id) = w["task_id"].as_i64().filter(|id| ids.contains(id)) else { continue };
        let t = tasks.iter().find(|t| t.id == id).unwrap();
        if let (None, Some(weight)) = (t.weight, w["weight"].as_f64()) {
            ctx.store.set_weight(id, weight)?;
        }
        if let (None, Some(m)) = (t.estimate_min, w["estimate_min"].as_i64()) {
            ctx.store.set_estimate(id, m)?;
        }
        n += 1;
    }
    tracing::info!("weighted {n} task(s)");
    Ok(n)
}

/// Draft `days` consecutive days starting at `start`. Tasks placed on an earlier day aren't repeated later.
pub async fn plan_range(ctx: &Ctx<'_>, start: NaiveDate, days: usize, opts: &PlanOptions) -> Result<Vec<DaySchedule>> {
    if let Err(e) = weigh_unweighted(ctx).await {
        tracing::warn!("auto-weighting skipped: {e:#}");
    }
    let mut claimed: HashSet<i64> = HashSet::new();
    let mut out = vec![];
    for i in 0..days {
        let d = start + Duration::days(i as i64);
        out.push(plan_one(ctx, d, opts, &mut claimed, i == 0).await?);
    }
    Ok(out)
}

pub async fn plan_day(ctx: &Ctx<'_>, date: NaiveDate, opts: &PlanOptions) -> Result<DaySchedule> {
    Ok(plan_range(ctx, date, 1, opts).await?.remove(0))
}

async fn plan_one(ctx: &Ctx<'_>, date: NaiveDate, opts: &PlanOptions, claimed: &mut HashSet<i64>, first: bool) -> Result<DaySchedule> {
    let store = &ctx.store;
    let cfg = &ctx.cfg.planner;
    let iso = date.to_string();
    let today = store.today();
    if date < today {
        return store.day_schedule(date);
    }
    if !opts.force {
        if let Some(st) = store.day_status(&iso)? {
            if st == "edited" || st == "approved" {
                let day = store.day_schedule(date)?;
                claimed.extend(day.blocks.iter().filter_map(|b| b.task_id));
                return Ok(day);
            }
        }
    }

    // Planning window; never schedule into the past.
    let mut ws = to_min(&cfg.day_start).unwrap_or(360);
    let we = to_min(&cfg.day_end).unwrap_or(1320);
    let mut keep_before: Option<String> = None;
    if date == today {
        let now = store.now().time();
        let cut = round_up5(now.hour() as i64 * 60 + now.minute() as i64 + 5);
        if cut > ws {
            ws = cut;
        }
        keep_before = Some(fmt_min(ws));
    }

    // Commitments taken off for this date: the planner must know that time is genuinely free.
    let off: Vec<String> = store.anchors()?.into_iter()
        .filter(|a| a.skips.iter().any(|d| *d == iso))
        .map(|a| format!("{} {}–{}", a.title, a.start, a.end)).collect();
    let off_txt = if off.is_empty() { String::new() } else {
        format!("{} is OFF today from: {} — that time is free today; ignore any usual preferences about it.\n", ctx.cfg.name, off.join(", "))
    };

    // Busy time: anchors, timed tasks, and blocks we're keeping from earlier today.
    let mut fixed: Vec<NewBlock> = vec![];
    let mut containers: Vec<(i64, i64, i64, String)> = vec![]; // start, end, area_id, label
    let kept_anchors: HashSet<i64> = match &keep_before {
        Some(k) => store.blocks(&iso)?.into_iter().filter(|b| b.start < *k).filter_map(|b| b.anchor_id).collect(),
        None => HashSet::new(),
    };
    for a in store.anchors_for(date)? {
        let (s, e) = (to_min(&a.start).unwrap_or(0), to_min(&a.end).unwrap_or(0));
        if e <= ws || kept_anchors.contains(&a.id) {
            continue;
        }
        if let Some(area) = a.area_id {
            containers.push((s.max(ws), e, area, format!("{} ({} time)", a.title, a.area.clone().unwrap_or_default())));
        }
        fixed.push(NewBlock { start: s.max(ws), end: e, title: a.title.clone(), kind: "anchor".into(), task_id: None, anchor_id: Some(a.id), notes: String::new() });
    }
    let kept: Vec<_> = match &keep_before {
        Some(k) => store.blocks(&iso)?.into_iter().filter(|b| b.start < *k || b.status != "planned").collect(),
        None => store.blocks(&iso)?.into_iter().filter(|b| b.status != "planned").collect(),
    };
    let kept_tasks: HashSet<i64> = kept.iter().filter_map(|b| b.task_id).collect();
    let usual = store.usual_starts(date)?;
    let occurring = store.tasks_occurring_on(date)?;
    for t in occurring.iter().filter(|t| time_of_day(t).is_some() && !kept_tasks.contains(&t.id)) {
        let s = time_of_day(t).unwrap();
        if s < ws {
            continue;
        }
        let kind = if t.kind == "habit" { "habit" } else { "task" };
        fixed.push(NewBlock { start: s, end: (s + est(t, cfg.default_estimate)).min(24 * 60), title: t.title.clone(),
                              kind: kind.into(), task_id: Some(t.id), anchor_id: None, notes: String::new() });
    }
    // Hard-busy time excludes container anchors; general free time excludes everything.
    let mut hard: Vec<(i64, i64)> = fixed.iter().filter(|b| !(b.kind == "anchor" && containers.iter().any(|c| c.0 == b.start && c.1 == b.end)))
        .map(|b| (b.start, b.end)).collect();
    hard.extend(kept.iter().map(|b| (to_min(&b.start).unwrap_or(0), to_min(&b.end).unwrap_or(0))));
    let mut all_busy = hard.clone();
    all_busy.extend(containers.iter().map(|c| (c.0, c.1)));
    let mut slots: Vec<Slot> = free_slots(ws, we, &all_busy).into_iter().map(|(s, e)| Slot { s, e, area: None, roomy: true }).collect();
    let mut container_txt = vec![];
    for (cs, ce, area, label) in &containers {
        for (s, e) in free_slots((*cs).max(ws), (*ce).min(we), &hard) {
            slots.push(Slot { s, e, area: Some(*area), roomy: ce - cs >= 180 });
            container_txt.push(format!("{}–{} inside {label}: only {} items, focus/admin blocks, lunch or breaks", fmt_min(s), fmt_min(e),
                store.areas()?.into_iter().find(|a| a.id == *area).map(|a| a.name).unwrap_or_default()));
        }
    }
    slots.sort_by_key(|x| x.s);
    let free = slots;

    // Candidates.
    let fixed_tasks: HashSet<i64> = fixed.iter().filter_map(|b| b.task_id).collect();
    let skip = |t: &Task| claimed.contains(&t.id) || kept_tasks.contains(&t.id) || fixed_tasks.contains(&t.id);
    let mut must: Vec<Task> = occurring.iter().filter(|t| time_of_day(t).is_none() && !skip(t)).cloned().collect();
    let mut overdue_ids = HashSet::new();
    if first {
        for t in store.tasks("open", None)? {
            let late = match t.kind.as_str() {
                // To-dos: a missed deadline or a planned day that slipped.
                "todo" => t.due_date.as_deref().is_some_and(|d| d < iso.as_str()) || t.do_date.as_deref().is_some_and(|d| d < iso.as_str()),
                // Habits roll forward; a missed recurring set-time task (Tuesday's 4:15 departure) is over, not overdue.
                "habit" => false,
                _ => t.recur.is_none() && t.due_date.as_deref().is_some_and(|d| d < iso.as_str()),
            };
            if late && !skip(&t) && !must.iter().any(|m| m.id == t.id) {
                overdue_ids.insert(t.id);
                must.push(t);
            }
        }
    }
    must.sort_by(|a, b| effective_weight(b).total_cmp(&effective_weight(a)));
    let must_ids: HashSet<i64> = must.iter().map(|t| t.id).collect();
    // The to-do backlog fills free time: best first (importance, boosted as a deadline nears),
    // offering roughly 1.5× the free time so a day off brings plenty of choice and a busy day a few.
    let urgency = |t: &Task| -> f64 {
        let days = t.due_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).map(|d| (d - date).num_days());
        effective_weight(t) + days.map(|n| if n <= 7 { 0.4 * (1.0 - n.max(0) as f64 / 7.0) } else { 0.0 }).unwrap_or(0.0)
    };
    let mut optional: Vec<Task> = store
        .tasks("open", None)?
        .into_iter()
        .filter(|t| t.kind == "todo" && !skip(t) && !must_ids.contains(&t.id))
        .filter(|t| t.do_date.as_deref().is_none_or(|d| d <= iso.as_str()))
        .collect();
    optional.sort_by(|a, b| urgency(b).total_cmp(&urgency(a)));
    let free_min: i64 = free.iter().map(|x| x.e - x.s).sum::<i64>() - must.iter().map(|t| est(t, cfg.default_estimate)).sum::<i64>();
    let mut budget = 0;
    let mut keep = 0;
    for t in &optional {
        if keep >= 4 && budget >= free_min * 3 / 2 { break; }
        budget += est(t, cfg.default_estimate);
        keep += 1;
    }
    optional.truncate(keep.min(25));

    let allowed: HashSet<i64> = must.iter().chain(optional.iter()).map(|t| t.id).collect();
    let task_area: HashMap<i64, Option<i64>> = must.iter().chain(optional.iter()).map(|t| (t.id, t.area_id)).collect();
    let (mut planned, mut unplaced, mut summary) = (vec![], vec![], String::new());

    if !free.is_empty() && (!must.is_empty() || !optional.is_empty()) {
        let fmt_span = |(s, e): &(i64, i64)| format!("{}–{}", fmt_min(*s), fmt_min(*e));
        let general: Vec<String> = free.iter().filter(|x| x.area.is_none()).map(|x| fmt_span(&(x.s, x.e))).collect();
        let free_txt = format!("{}{}", if general.is_empty() { "none".to_string() } else { general.join(", ") },
            if container_txt.is_empty() { String::new() } else { format!("\nAlso available: {}", container_txt.join("; ")) });
        let fixed_txt = {
            let mut v: Vec<String> = fixed.iter().map(|b| format!("{} {}", fmt_span(&(b.start, b.end)), b.title)).collect();
            v.extend(kept.iter().map(|b| format!("{}–{} {}", b.start, b.end, b.title)));
            if v.is_empty() { "none".into() } else { v.join("; ") }
        };
        let lines = |v: &[Task]| if v.is_empty() { "(none)".to_string() } else {
            v.iter().map(|t| item_line(t, cfg.default_estimate, overdue_ids.contains(&t.id), &usual)).collect::<Vec<_>>().join("\n")
        };
        let prompt = ASK
            .replace("{day}", &format!("{} {}", date.format("%A"), iso))
            .replace("{window}", &format!("{}–{}", fmt_min(ws), fmt_min(we)))
            .replace("{fixed}", &fixed_txt)
            .replace("{off}", &off_txt)
            .replace("{free}", &free_txt)
            .replace("{prefs}", if cfg.preferences.trim().is_empty() { "none stated" } else { cfg.preferences.trim() })
            .replace("{instructions}", &opts.instructions.as_deref().filter(|s| !s.trim().is_empty())
                .map(|s| format!("Special instructions for this plan: {s}\n")).unwrap_or_default())
            .replace("{must}", &lines(&must))
            .replace("{optional}", &lines(&optional))
            .replace("{name}", &ctx.cfg.name)
            .replace("{address}", &ctx.cfg.address);
        let system = SYSTEM.replace("{voice}", &crate::persona::voice(&ctx.cfg.name, &ctx.cfg.address)).replace("{name}", &ctx.cfg.name);
        match ctx.llm.json_n(&system, &prompt, 12000).await {
            Ok(v) => {
                let candidates: HashSet<i64> = must.iter().chain(optional.iter()).map(|t| t.id).collect();
                let blocks: Vec<NewBlock> = parse_blocks(&v, &allowed).into_iter()
                    .filter(|b| b.task_id.is_none_or(|id| candidates.contains(&id)))
                    .collect();
                planned = fit(blocks, &free, &task_area);
                // Buffers are breathing room, not filler: at most 15 minutes.
                for b in planned.iter_mut().filter(|b| b.kind == "buffer") { b.end = b.end.min(b.start + 15); }
                summary = v["summary"].as_str().unwrap_or("").trim().to_string();
                // Long items may be split into several sessions; cap repeats so a task can't flood the day.
                let mut seen: HashMap<i64, usize> = HashMap::new();
                planned.retain(|b| b.task_id.is_none_or(|id| { let n = seen.entry(id).or_default(); *n += 1; *n <= 4 }));
            }
            Err(e) => tracing::warn!("planner LLM unavailable for {iso}: {e:#}"),
        }
        if planned.is_empty() {
            let must_refs: Vec<&Task> = must.iter().collect();
            let opt_refs: Vec<&Task> = optional.iter().collect();
            let (p, u) = greedy(&must_refs, &opt_refs, &free, cfg.default_estimate, &usual);
            planned = p;
            unplaced = u;
            if summary.is_empty() {
                summary = format!("A plain draft, I'm afraid, {} — my usual faculties were unavailable, so the essentials come first, by importance.", ctx.cfg.address);
            }
        }
        // A day off is for the backlog: whatever the model left out goes into the open time that's left.
        if !off.is_empty() {
            let taken: Vec<(i64, i64)> = planned.iter().map(|b| (b.start, b.end)).collect();
            let mut gaps: Vec<(i64, i64)> = free.iter().filter(|x| x.area.is_none())
                .flat_map(|x| free_slots(x.s, x.e, &taken)).collect();
            let placed: HashSet<i64> = planned.iter().filter_map(|b| b.task_id).collect();
            for t in optional.iter().filter(|t| !placed.contains(&t.id)) {
                let dur = est(t, cfg.default_estimate);
                if let Some(g) = gaps.iter_mut().find(|g| g.1 - g.0 >= dur) {
                    planned.push(NewBlock { start: g.0, end: g.0 + dur, title: t.title.clone(), kind: "task".into(),
                                            task_id: Some(t.id), anchor_id: None, notes: String::new() });
                    g.0 += dur + 15; // a breather between projects
                }
            }
            planned.sort_by_key(|b| b.start);
        }
        let placed: HashSet<i64> = planned.iter().filter_map(|b| b.task_id).collect();
        for t in &must {
            if !placed.contains(&t.id) && !unplaced.contains(&t.id) {
                unplaced.push(t.id);
            }
        }
    } else if free.is_empty() && !must.is_empty() {
        unplaced = must.iter().map(|t| t.id).collect();
        summary = format!("I'm afraid the day is already spoken for, {} — there's no room left for the essentials.", ctx.cfg.address);
    } else {
        summary = format!("A light day, {}. Nothing pressing — the time is yours.", ctx.cfg.address);
    }

    let mut all = fixed;
    all.extend(planned);
    all.sort_by_key(|b| b.start);
    store.save_plan(&iso, &summary, &all, &unplaced, keep_before.as_deref())?;
    claimed.extend(all.iter().filter_map(|b| b.task_id));
    tracing::info!("drafted schedule for {iso}: {} blocks, {} unplaced", all.len(), unplaced.len());
    store.day_schedule(date)
}

/// Plain-text rendering for the model's context and Telegram.
pub fn day_text(day: &DaySchedule, with_ids: bool) -> String {
    let mut lines = vec![];
    for b in &day.blocks {
        let mark = match b.status.as_str() {
            "done" => "✓ ",
            "skipped" => "↷ ",
            _ => "",
        };
        let id = if with_ids { format!(" [block#{}{}]", b.id, b.task_id.map(|t| format!(" task#{t}")).unwrap_or_default()) } else { String::new() };
        lines.push(format!("{mark}{}–{} {}{id}", b.start, b.end, b.title));
    }
    if !day.unplaced.is_empty() {
        lines.push(format!("Didn't fit: {}", day.unplaced.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(", ")));
    }
    lines.join("\n")
}

/// Map of date → schedule summary for the next few days (used in the agent snapshot).
pub fn upcoming_text(store: &Store, days: i64) -> Result<String> {
    let mut out = vec![];
    let today = store.today();
    for i in 0..days {
        let d = today + Duration::days(i);
        let day = store.day_schedule(d)?;
        if day.blocks.is_empty() {
            continue;
        }
        out.push(format!("{} {} ({}):\n{}", d.format("%a"), d, day.status, day_text(&day, true)
            .lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n")));
    }
    Ok(out.join("\n"))
}

pub fn summarize_for_reply(days: &[DaySchedule]) -> Value {
    json!(days.iter().map(|d| json!({
        "date": d.date, "weekday": d.weekday, "status": d.status, "summary": d.summary,
        "blocks": d.blocks.iter().map(|b| format!("{}–{} {}", b.start, b.end, b.title)).collect::<Vec<_>>(),
        "unplaced": d.unplaced.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
    })).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_and_fit() {
        let free = free_slots(360, 1320, &[(540, 1020), (1080, 1140)]);
        assert_eq!(free, vec![(360, 540), (1020, 1080), (1140, 1320)]);
        let b = |s, e| NewBlock { start: s, end: e, title: "x".into(), kind: "task".into(), task_id: None, anchor_id: None, notes: String::new() };
        // overlapping second block gets pushed after the first; block in busy time is dropped; overflow clipped
        let slots: Vec<Slot> = free.iter().map(|(s, e)| Slot { s: *s, e: *e, area: None, roomy: true }).collect();
        let out = fit(vec![b(360, 420), b(400, 430), b(600, 660), b(1050, 1100)], &slots, &HashMap::new());
        let spans: Vec<(i64, i64)> = out.iter().map(|x| (x.start, x.end)).collect();
        assert_eq!(spans, vec![(360, 420), (420, 450), (1050, 1080)]);
    }

    #[test]
    fn fallback_respects_time_of_day() {
        // A free early morning must not attract dinner and dishes (the slot-filler used to take the first gap).
        let st = Store::new(crate::db::open(std::path::Path::new(":memory:")).unwrap(), chrono_tz::America::New_York);
        let add = |title: &str| st.add_task(&crate::store::TaskInput { title: Some(title.into()), recur: Some("daily".into()),
                                                                      estimate_min: Some(30), ..Default::default() }).unwrap();
        let (dinner, dishes, study) = (add("Cook dinner"), add("Do dishes"), add("Japanese study"));
        let free: Vec<Slot> = [(330, 420), (840, 1035), (1065, 1320)].iter()
            .map(|(s, e)| Slot { s: *s, e: *e, area: None, roomy: true }).collect();
        let usual: HashMap<i64, i64> = [(study.id, 900)].into_iter().collect(); // study usually at 15:00
        let (blocks, unplaced) = greedy(&[&dinner, &dishes, &study], &[], &free, 30, &usual);
        assert!(unplaced.is_empty());
        let at = |id: i64| blocks.iter().find(|b| b.task_id == Some(id)).unwrap().start;
        assert!(at(dinner.id) >= 1050, "dinner at {}", fmt_min(at(dinner.id)));
        assert!(at(dishes.id) >= 1110, "dishes at {}", fmt_min(at(dishes.id)));
        assert_eq!(at(study.id), 900);
    }
}

#[cfg(test)]
mod container_tests {
    use super::*;
    #[test]
    fn containers_restrict_by_area() {
        let slots = vec![Slot { s: 540, e: 1020, area: Some(3), roomy: true }];
        let mk = |t: Option<i64>, kind: &str| NewBlock { start: 600, end: 660, title: "x".into(), kind: kind.into(), task_id: t, anchor_id: None, notes: String::new() };
        let areas: HashMap<i64, Option<i64>> = [(1, Some(3)), (2, Some(1))].into_iter().collect();
        assert_eq!(fit(vec![mk(Some(1), "task")], &slots, &areas).len(), 1); // business task in work time
        assert_eq!(fit(vec![mk(Some(2), "task")], &slots, &areas).len(), 0); // home chore can't go in work time
        assert_eq!(fit(vec![mk(None, "meal")], &slots, &areas).len(), 1);    // lunch can
        let gym = vec![Slot { s: 540, e: 1020, area: Some(3), roomy: false }];
        assert_eq!(fit(vec![mk(None, "focus")], &gym, &areas).len(), 0);     // but not inside a short container like a gym hour
    }
}
