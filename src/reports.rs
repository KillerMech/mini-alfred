//! Morning briefing and evening wrap-up emails.

use crate::llm::Llm;
use crate::store::{Store, Task};
use anyhow::Result;
use chrono::Duration;
use serde_json::{Value, json};

const TEMPLATE: &str = include_str!("templates/email.html");

const COACH_SYSTEM: &str = "{voice}\n\nYou are writing the personal parts of {name}'s {kind} email — as a butler's note to the person he serves. Ground every sentence in the data given — mention real \
tasks, numbers and streaks by name. Never invent facts. No generic platitudes, no famous quotes, no guilt. Keep it tight: \
this is read on a phone over coffee. Respond with JSON only.";

const MORNING_ASK: &str = r#"Write the MORNING briefing. Return JSON:
{"subject": "short, specific email subject in your voice (max 60 chars, may start with one emoji)",
 "headline": "one elegant line framing today (max 12 words)",
 "intro": "2-3 sentences: how things stand and what matters most today",
 "focus": ["the 1-3 most important things to get done today, short imperative phrases drawn from the data"],
 "coach_note": "2-3 sentences of specific encouragement or a smart tip tied to a goal or metric trend",
 "spark": "one short original line of butler's wisdom to carry through the day (not a quote)"}

DATA:
"#;

const EVENING_ASK: &str = r#"Write the EVENING wrap-up. Return JSON:
{"subject": "short, specific email subject (max 60 chars, may start with one emoji)",
 "headline": "one line capturing how today went (max 12 words)",
 "intro": "2-3 sentences: an honest, kind read on the day — what got done, what slipped",
 "wins": ["1-3 specific wins from today worth celebrating (empty list if none)"],
 "focus": ["the 1-3 things to set up for tomorrow, short imperative phrases from the data"],
 "coach_note": "1-2 sentences: wind-down encouragement tied to goals or metrics",
 "spark": "one short original line of butler's wisdom to end the day on (not a quote)"}

DATA:
"#;

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { format!("{}", v as i64) } else { format!("{:.1}", v) }
}

fn task_view(t: &Task) -> Value {
    json!({
        "title": t.title, "icon": t.area_icon.clone().unwrap_or("•".into()), "color": t.area_color.clone().unwrap_or("#64748b".into()),
        "area": t.area, "time": t.due_time, "due": t.due_date.as_deref().map(|d| &d[5..]),
        "high": t.priority == 1, "recur": t.recur_text, "streak": t.streak.filter(|s| *s >= 2),
    })
}

struct Ctx {
    view: Value,
    model_data: Value,
    fallback: Value,
}

fn gather(store: &Store, kind: &str) -> Result<Ctx> {
    let ag = store.agenda(None)?;
    let today = store.today();
    let tomorrow = (today + Duration::days(1)).to_string();
    let due_tomorrow: Vec<&Task> = ag.upcoming.iter().filter(|t| t.due_date.as_deref() == Some(tomorrow.as_str())).collect();
    let goals = store.goals("active")?;
    let metrics = store.metrics()?;
    let habits = store.habits()?;
    let lists: Vec<_> = store.lists()?.into_iter().filter(|l| l.open > 0).collect();
    let week = store.completions(7)?;
    let week_total: i64 = week.iter().map(|d| d.n).sum();
    let wins = store.notes(Some("win"), Some(if kind == "evening" { 1 } else { 7 }), 5)?;

    let metric_views: Vec<Value> = metrics
        .iter()
        .map(|m| {
            let entries = store.metric_entries(m.id, Some(60)).unwrap_or_default();
            let pts: Vec<f64> = entries.iter().rev().take(30).rev().map(|e| e.value).collect();
            let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let span = if hi - lo > 0.0 { hi - lo } else { 1.0 };
            let bars: Vec<i64> = pts.iter().map(|v| (12.0 + 32.0 * (v - lo) / span).round() as i64).collect();
            let good = |c: f64| match m.direction.as_str() {
                "down" => c < 0.0,
                "up" => c > 0.0,
                _ => true,
            };
            let ch = m.change_7d.or(m.change_30d);
            json!({
                "name": m.name, "unit": m.unit, "icon": m.area_icon.clone().unwrap_or("📈".into()),
                "latest": m.latest.map(fmt_num), "has": m.latest.is_some(),
                "change": ch.map(|c| format!("{}{} {}", if c > 0.0 { "+" } else { "" }, fmt_num(c), if m.change_7d.is_some() { "this week" } else { "this month" })),
                "change_good": ch.map(|c| good(c) || c == 0.0),
                "target": m.target.map(fmt_num), "to_target": m.to_target.map(|t| fmt_num(t.abs())),
                "pct": m.pct_to_target, "bars": bars, "logged_today": m.logged_today,
            })
        })
        .collect();

    let goal_views: Vec<Value> = goals
        .iter()
        .map(|g| {
            let detail = match (g.current, g.target_value) {
                (Some(c), Some(t)) => Some(format!("{} → {} {}", fmt_num(c), fmt_num(t), g.metric_unit.clone().unwrap_or_default())),
                _ if g.task_total > 0 => Some(format!("{}/{} tasks", g.task_done, g.task_total)),
                _ => None,
            };
            json!({"title": g.title, "icon": g.area_icon.clone().unwrap_or("🎯".into()), "color": g.area_color.clone().unwrap_or("#6366f1".into()),
                   "pct": g.pct.unwrap_or(0), "detail": detail, "days_left": g.days_left, "why": g.why})
        })
        .collect();

    let best_streak = habits.iter().filter_map(|h| h.streak).max().unwrap_or(0);
    let plan_day = if kind == "morning" { today } else { today + Duration::days(1) };
    let plan = store.day_schedule(plan_day)?;
    let plan_view = json!({
        "label": if kind == "morning" { "Today's plan".to_string() } else { format!("Tomorrow's draft · {}", plan_day.format("%A")) },
        "summary": plan.summary,
        "blocks": plan.blocks.iter().map(|b| json!({
            "time": crate::schedule::span_label(&b.start, &b.end),
            "title": b.title, "kind": b.kind,
            "color": match b.kind.as_str() {
                "anchor" => "#1c1917".to_string(), "meal" | "break" | "buffer" => "#d6cfc4".to_string(), "habit" => "#ea580c".to_string(),
                _ => b.area_color.clone().unwrap_or("#b45309".into()),
            },
            "muted": matches!(b.kind.as_str(), "meal" | "break" | "buffer"),
            "anchor": b.kind == "anchor",
        })).collect::<Vec<_>>(),
        "unplaced": plan.unplaced.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
    });
    let view = json!({
        "date": today.format("%A, %B %-d").to_string(),
        "overdue": ag.overdue.iter().map(task_view).collect::<Vec<_>>(),
        "today": ag.today.iter().map(task_view).collect::<Vec<_>>(),
        "tomorrow": due_tomorrow.iter().map(|t| task_view(t)).collect::<Vec<_>>(),
        "done_today": ag.done_today.iter().map(|d| json!({"title": d.title, "icon": d.area_icon.clone().unwrap_or("✓".into())})).collect::<Vec<_>>(),
        "goals": goal_views,
        "plan": plan_view,
        "metrics": metric_views,
        "habits": habits.iter().map(|h| json!({"title": h.title, "streak": h.streak.unwrap_or(0), "recur": h.recur_text})).collect::<Vec<_>>(),
        "lists": lists.iter().map(|l| json!({"name": l.name, "open": l.open,
            "preview": l.items.iter().filter(|i| !i.checked).take(6).map(|i| i.text.clone()).collect::<Vec<_>>().join(" · ")})).collect::<Vec<_>>(),
        "week": week.iter().map(|d| json!({"h": 4 + d.n.min(10) * 4, "n": d.n, "label": chrono::NaiveDate::parse_from_str(&d.date, "%Y-%m-%d").map(|x| x.format("%a").to_string()).unwrap_or_default()})).collect::<Vec<_>>(),
        "stats": if kind == "morning" {
            json!([{"n": ag.today.len(), "label": "due today"}, {"n": ag.overdue.len(), "label": "overdue"}, {"n": week_total, "label": "done this week"}])
        } else {
            json!([{"n": ag.done_today.len(), "label": "done today"}, {"n": ag.today.len() + ag.overdue.len(), "label": "still open"}, {"n": best_streak, "label": "best streak"}])
        },
    });

    let t = |x: &Task| json!({"title": x.title, "area": x.area, "due": x.due_date, "time": x.due_time, "priority": x.priority, "repeats": x.recur});
    let model_data = json!({
        "date": today.format("%A %Y-%m-%d").to_string(),
        "overdue": ag.overdue.iter().map(t).collect::<Vec<_>>(),
        "due_today": ag.today.iter().map(t).collect::<Vec<_>>(),
        "done_today": ag.done_today.iter().map(|d| d.title.clone()).collect::<Vec<_>>(),
        "due_tomorrow": due_tomorrow.iter().map(|x| t(x)).collect::<Vec<_>>(),
        "next_7_days": ag.upcoming.iter().take(15).map(t).collect::<Vec<_>>(),
        "goals": goals.iter().map(|g| json!({"title": g.title, "area": g.area, "pct": g.pct, "target_date": g.target_date,
            "days_left": g.days_left, "why": g.why, "current": g.current, "target": g.target_value})).collect::<Vec<_>>(),
        "metrics": metrics.iter().map(|m| json!({"name": m.name, "unit": m.unit, "latest": m.latest,
            "latest_date": m.latest_at.as_deref().map(|a| &a[..10]), "change_7d": m.change_7d, "change_30d": m.change_30d,
            "target": m.target, "lower_is_better": m.direction == "down"})).collect::<Vec<_>>(),
        "habit_streaks": habits.iter().filter(|h| h.streak.unwrap_or(0) > 0).map(|h| json!({"habit": h.title, "streak": h.streak})).collect::<Vec<_>>(),
        "tasks_completed_last_7_days": week_total,
        "schedule_for_the_day_in_question": plan.blocks.iter().map(|b| format!("{}–{} {}", b.start, b.end, b.title)).collect::<Vec<_>>(),
        "recent_wins": wins.iter().map(|w| w.text.clone()).collect::<Vec<_>>(),
    });

    let titles = |v: &[Task]| v.iter().take(3).map(|x| x.title.clone()).collect::<Vec<_>>();
    let fallback = if kind == "morning" {
        let mut focus = titles(&ag.overdue);
        focus.extend(titles(&ag.today));
        focus.truncate(3);
        json!({"subject": format!("☀️ {}: {} due today{}", today.format("%A"), ag.today.len(),
                   if ag.overdue.is_empty() { String::new() } else { format!(", {} overdue", ag.overdue.len()) }),
               "headline": "Your day, sir, in good order.", "intro": format!("You have {} things due today and {} carried over.", ag.today.len(), ag.overdue.len()),
               "focus": focus, "coach_note": "", "spark": "", "wins": []})
    } else {
        json!({"subject": format!("🌙 Wrap-up: {} done today", ag.done_today.len()), "headline": "The day, accounted for.",
               "intro": format!("You completed {} things today.", ag.done_today.len()), "wins": [],
               "focus": due_tomorrow.iter().take(3).map(|x| x.title.clone()).collect::<Vec<_>>(), "coach_note": "", "spark": ""})
    };
    Ok(Ctx { view, model_data, fallback })
}

pub struct Report {
    pub subject: String,
    pub html: String,
    pub text: String,
}

pub async fn build(store: &Store, llm: &Llm, name: &str, address: &str, kind: &str, web_url: &str) -> Result<Report> {
    let ctx = gather(store, kind)?;
    let ask = if kind == "morning" { MORNING_ASK } else { EVENING_ASK };
    let system = COACH_SYSTEM.replace("{voice}", &crate::persona::voice(name, address)).replace("{name}", name).replace("{kind}", kind);
    let mut copy = ctx.fallback.clone();
    match llm.json(&system, &format!("{ask}{}", serde_json::to_string_pretty(&ctx.model_data)?)).await {
        Ok(Value::Object(m)) => {
            for (k, v) in m {
                let empty = v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty() && k != "wins");
                if !empty {
                    copy[k] = v;
                }
            }
        }
        Ok(_) => tracing::warn!("coach copy was not an object; using fallback"),
        Err(e) => tracing::warn!("coach copy unavailable, using fallback: {e:#}"),
    }

    let mut env = minijinja::Environment::new();
    env.add_template("email", TEMPLATE)?;
    let html = env.get_template("email")?.render(minijinja::context! {
        c => minijinja::Value::from(minijinja::value::Serde(&copy)), v => minijinja::Value::from(minijinja::value::Serde(&ctx.view)), name => name, kind => kind, web_url => web_url,
    })?;

    let mut text = vec![copy["headline"].as_str().unwrap_or("").to_string(), String::new(), copy["intro"].as_str().unwrap_or("").to_string()];
    if let Some(f) = copy["focus"].as_array().filter(|f| !f.is_empty()) {
        text.push(String::new());
        text.push(if kind == "morning" { "Focus:".into() } else { "Tomorrow:".into() });
        text.extend(f.iter().filter_map(|x| x.as_str()).map(|x| format!("  - {x}")));
    }
    for (label, key) in [("Overdue:", "overdue"), ("Today:", "today")] {
        if let Some(items) = ctx.view[key].as_array().filter(|a| !a.is_empty()) {
            text.push(String::new());
            text.push(label.into());
            text.extend(items.iter().map(|t| format!("  - {}", t["title"].as_str().unwrap_or(""))));
        }
    }
    if let Some(n) = copy["coach_note"].as_str().filter(|s| !s.is_empty()) {
        text.push(String::new());
        text.push(n.into());
    }
    Ok(Report { subject: copy["subject"].as_str().unwrap_or("Alfred").to_string(), html, text: text.join("\n") })
}
