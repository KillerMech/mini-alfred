//! Minute ticker: reminders, metric nudges, morning/evening reports, nightly habit rollover.
//! Each daily job records a kv marker so restarts never double-send, and a late start still catches up.

use crate::app::App;
use crate::planner::{self, PlanOptions};
use crate::schedule::{span_label, to_min};
use crate::telegram::{block_buttons, esc, reminder_buttons, today_text};
use anyhow::Result;
use chrono::{Duration, NaiveTime};
use std::sync::Arc;

pub async fn run(hh: Arc<crate::app::Household>) {
    loop {
        // Each member's day runs on their own settings and database.
        match hh.apps() {
            Ok(apps) => {
                for app in apps {
                    if let Err(e) = tick(&app).await {
                        tracing::error!("scheduler tick failed for {}: {e:#}", app.user.username);
                    }
                }
            }
            Err(e) => tracing::error!("scheduler: couldn't load the household: {e:#}"),
        }
        // Sleep until just past the next minute boundary.
        let secs = 60 - (chrono::Utc::now().timestamp() % 60) + 1;
        tokio::time::sleep(std::time::Duration::from_secs(secs as u64)).await;
    }
}

fn hm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok()
}

/// True once per day when the current time has passed `at` (within a catch-up window).
fn due_once(app: &App, key: &str, at: &str, window_hours: i64) -> bool {
    let now = app.store.now();
    let Some(t) = hm(at) else { return false };
    let marker = format!("{key}:{}", now.date());
    let start = now.date().and_time(t);
    if now < start || now > start + Duration::hours(window_hours) {
        return false;
    }
    if app.store.kv_get::<bool>(&marker).is_some() {
        return false;
    }
    let _ = app.store.kv_set(&marker, &true);
    true
}

async fn tick(app: &Arc<App>) -> Result<()> {
    let store = &app.store;
    let now = store.now();

    // Nightly: roll forward missed habits so they don't pile up.
    if due_once(app, "rolled", "00:05", 23) {
        let n = store.roll_habits()?;
        if n > 0 {
            tracing::info!("rolled {n} habits forward");
        }
    }

    // Task reminders.
    for t in store.due_reminders()? {
        let stale = t.remind_at.as_deref().and_then(|r| chrono::NaiveDateTime::parse_from_str(r, crate::store::FMT_DT).ok())
            .is_some_and(|r| now - r > Duration::hours(12));
        if stale || !app.telegram.enabled() {
            store.mark_reminded(t.id)?; // don't flood old reminders after downtime
            continue;
        }
        let mut msg = format!("⏰ <b>{}</b>", esc(&t.title));
        let mut meta = vec![];
        if let Some(a) = &t.area { meta.push(format!("{} {}", t.area_icon.clone().unwrap_or_default(), esc(a))); }
        if let Some(r) = &t.recur_text { meta.push(format!("🔁 {r}")); }
        if !meta.is_empty() { msg += &format!("\n{}", meta.join(" · ")); }
        if !t.notes.is_empty() { msg += &format!("\n<i>{}</i>", esc(&t.notes)); }
        match app.telegram.send_html(&msg, Some(reminder_buttons(t.id)), None).await {
            Ok(_) => store.mark_reminded(t.id)?,
            Err(e) => tracing::warn!("reminder send failed (will retry): {e:#}"),
        }
    }

    // Schedule block pings.
    if app.cfg.planner.ping_blocks && app.telegram.enabled() {
        for b in store.due_block_pings()? {
            let blocks = store.blocks(&b.date)?;
            let next = blocks.iter().find(|x| x.start >= b.end && x.status == "planned");
            let icon = match b.kind.as_str() {
                "meal" => "🍽", "break" => "☕", "habit" => "🔁", "focus" => "🎯", "admin" => "🗂", "anchor" => "📌", _ => "🕘",
            };
            let mut msg = format!("{icon} <b>{}</b> · {}", span_label(&b.start, &b.end), esc(&b.title));
            if !b.notes.is_empty() { msg += &format!("\n<i>{}</i>", esc(&b.notes)); }
            if let Some(n) = next { msg += &format!("\nNext: {} {}", span_label(&n.start, &n.end).split('–').next().unwrap_or(""), esc(&n.title)); }
            let buttons = (!matches!(b.kind.as_str(), "meal" | "break" | "buffer" | "anchor")).then(|| block_buttons(b.id));
            match app.telegram.send_html(&msg, buttons, None).await {
                Ok(_) => {
                    store.mark_block_pinged(b.id)?;
                    // The block ping covers a task reminder set for about the same time.
                    if let Some(t) = b.task_id.and_then(|id| store.task(id).ok()) {
                        let near = t.remind_at.as_deref().filter(|r| r[..10] == b.date).and_then(|r| to_min(&r[11..16]))
                            .is_some_and(|r| (r - to_min(&b.start).unwrap_or(0)).abs() <= 30);
                        if near { store.mark_reminded(t.id)?; }
                    }
                }
                Err(e) => tracing::warn!("block ping failed (will retry): {e:#}"),
            }
        }
    }

    // Metric nudges ("time to weigh in").
    for m in store.metrics()? {
        let Some(rt) = m.remind_time.as_deref() else { continue };
        if !m.logged_today && due_once(app, &format!("nudge:{}", m.id), rt, 2) {
            let unit = if m.unit.is_empty() { String::new() } else { format!(" ({})", m.unit) };
            let _ = app.telegram.send_html(
                &format!("📏 Time to log your <b>{}</b>{unit} — just reply with the number.", esc(&m.name)),
                None, None).await;
        }
    }

    // Hourly: let Alfred weigh tasks added without an importance (e.g. from the website).
    let hour_key = format!("weighed:{}", now.format("%Y-%m-%d %H"));
    if store.kv_get::<bool>(&hour_key).is_none() && !store.unweighted(1)?.is_empty() {
        store.kv_set(&hour_key, &true)?;
        let app2 = app.clone();
        tokio::spawn(async move {
            if let Err(e) = planner::weigh_unweighted(&app2.planner()).await {
                tracing::warn!("auto-weighting: {e:#}");
            }
        });
    }

    // End-of-day check-in.
    if app.telegram.enabled() && due_once(app, "checkin", &app.cfg.schedule.checkin, 3) {
        if let Err(e) = crate::telegram::send_checkin(app, None).await {
            tracing::error!("check-in: {e:#}");
        }
    }

    // Before the day starts (and before any block is announced), refresh today's untouched draft so
    // last night's check-in answers (pushed tasks, cancellations) are reflected. Once the day is under
    // way it is left alone: rewriting it would contradict the pings already sent.
    let sched = &app.cfg.schedule;
    let refresh_at = {
        let start = hm(&app.cfg.planner.day_start).map(|t| match t.overflowing_sub_signed(Duration::minutes(20)) {
            (t, 0) => t,
            _ => NaiveTime::MIN, // day starts just after midnight
        });
        match (start, hm(&sched.morning)) {
            (Some(a), Some(b)) => a.min(b).format("%H:%M").to_string(),
            (Some(a), None) => a.format("%H:%M").to_string(),
            _ => sched.morning.clone(),
        }
    };
    if due_once(app, "plan:today", &refresh_at, 3) {
        let app2 = app.clone();
        tokio::spawn(async move {
            let today = app2.store.today();
            let iso = today.to_string();
            let st = app2.store.day_status(&iso).ok().flatten();
            let started = app2.store.blocks(&iso).map(|bs| bs.iter().any(|b| b.pinged || b.status != "planned")).unwrap_or(true);
            if matches!(st.as_deref(), None | Some("draft")) && !started {
                if let Err(e) = planner::plan_day(&app2.planner(), today, &PlanOptions::default()).await {
                    tracing::error!("morning planning: {e:#}");
                }
            }
        });
    }

    // Morning briefing.
    if due_once(app, "report:morning", &sched.morning, 4) {
        let app2 = app.clone();
        tokio::spawn(async move {
            // Only plan here if today somehow has no schedule at all; never redraw a day under way.
            let st = app2.store.day_status(&app2.store.today().to_string()).ok().flatten();
            if st.is_none() {
                if let Err(e) = planner::plan_day(&app2.planner(), app2.store.today(), &PlanOptions::default()).await {
                    tracing::error!("morning planning: {e:#}");
                }
            }
            if let Err(e) = app2.send_report("morning").await {
                tracing::error!("morning report: {e:#}");
                let _ = app2.telegram.send_html(
                    &format!("⚠️ I couldn't email your morning report: {}\nIt's saved under Reports on the dashboard.", esc(&format!("{e:#}"))),
                    None, None).await;
            }
            if app2.cfg.schedule.morning_telegram {
                if let Ok(t) = today_text(&app2) {
                    let _ = app2.telegram.send_html(&format!("Good morning, {}. Your day, in order:\n\n{t}", app2.cfg.address), None, None).await;
                }
            }
        });
    }

    // Evening wrap-up + check-in.
    if due_once(app, "report:evening", &sched.evening, 3) {
        let app2 = app.clone();
        tokio::spawn(async move {
            // Draft tomorrow — or the whole next week on the configured day — before the wrap-up goes out.
            let tomorrow = app2.store.today() + Duration::days(1);
            let week = crate::schedule::weekday_key(app2.store.today()) == app2.cfg.planner.week_day.to_lowercase().get(..3).unwrap_or("sun");
            let days = if week { 7 } else { 1 };
            match planner::plan_range(&app2.planner(), tomorrow, days, &PlanOptions::default()).await {
                Ok(d) => tracing::info!("drafted {} day(s) from {tomorrow}", d.len()),
                Err(e) => tracing::error!("evening planning: {e:#}"),
            }
            if let Err(e) = app2.send_report("evening").await {
                tracing::error!("evening report: {e:#}");
                let _ = app2.telegram.send_html(
                    &format!("⚠️ I couldn't email your evening report: {}\nIt's saved under Reports on the dashboard.", esc(&format!("{e:#}"))),
                    None, None).await;
            }
            if app2.cfg.schedule.evening_checkin && !app2.telegram.enabled() {
                let st = &app2.store;
                let ag = st.agenda(None).ok();
                let open = ag.as_ref().map(|a| a.today.len() + a.overdue.len()).unwrap_or(0);
                let done = ag.as_ref().map(|a| a.done_today.len()).unwrap_or(0);
                let unlogged: Vec<String> = st.metrics().unwrap_or_default().into_iter()
                    .filter(|m| m.remind_time.is_some() && !m.logged_today).map(|m| m.name).collect();
                let mut msg = format!("Good evening, {}. {done} item(s) seen to today", app2.cfg.address);
                if open > 0 { msg += &format!(", {open} still outstanding. Shall I move anything to tomorrow?"); } else { msg += ", and nothing outstanding. A tidy day."; }
                if !unlogged.is_empty() { msg += &format!("\n📏 Still unlogged: {}", unlogged.join(", ")); }
                let _ = app2.telegram.send_html(&esc(&msg), None, None).await;
            }
        });
    }
    Ok(())
}
