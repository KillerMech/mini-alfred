//! `alfred eval`: run the same everyday scenarios against one or more local models and score them.
//!
//! Every scenario gets a fresh throwaway database seeded with made-up data, so the live database,
//! Telegram and email are never touched. Results are written to `target/eval/`.

use crate::app::App;
use crate::config::{Config, EmailConfig, TelegramConfig};
use crate::planner::{self, PlanOptions};
use crate::schedule::{AnchorInput, DaySchedule, to_min};
use crate::store::{TaskInput, parse_date};
use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

struct Check {
    name: String,
    pass: bool,
    detail: String,
}

fn check(name: &str, pass: bool, detail: impl Into<String>) -> Check {
    Check { name: name.into(), pass, detail: detail.into() }
}

struct Outcome {
    scenario: &'static str,
    secs: f64,
    checks: Vec<Check>,
    transcript: String,
}

struct ModelRun {
    model: String,
    load_secs: f64,
    gen_tps: Option<f64>,
    prompt_tps: Option<f64>,
    outcomes: Vec<Outcome>,
}

const SCENARIOS: &[&str] = &[
    "plan-workday", "plan-weekend", "remind-at-time", "two-items-one-message", "todo-someday", "new-habit",
    "grocery-items", "mark-done", "day-off", "log-weight", "conversation", "morning-report",
];

pub async fn run(base: &Config, models: &[String], only: Option<&str>) -> Result<PathBuf> {
    let out_dir = PathBuf::from("target/eval");
    std::fs::create_dir_all(&out_dir)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut runs = vec![];
    for model in models {
        println!("\n=== {model} ===");
        let (load_secs, gen_tps, prompt_tps) = speed_probe(base, model).await.unwrap_or_else(|e| {
            println!("  speed probe failed: {e:#}");
            (0.0, None, None)
        });
        println!("  loaded in {load_secs:.0}s · generation {} tok/s · prompt {} tok/s",
                 gen_tps.map(|v| format!("{v:.1}")).unwrap_or("?".into()), prompt_tps.map(|v| format!("{v:.0}")).unwrap_or("?".into()));
        let mut outcomes = vec![];
        for (i, sc) in SCENARIOS.iter().enumerate() {
            if only.is_some_and(|o| !sc.contains(o)) {
                continue;
            }
            let db = out_dir.join(format!("db-{stamp}-{}-{i}.db", sanitize(model)));
            let t0 = Instant::now();
            let res = scenario(base, model, &db, sc).await;
            let secs = t0.elapsed().as_secs_f64();
            let (checks, transcript) = res.unwrap_or_else(|e| (vec![check("ran without error", false, format!("{e:#}"))], String::new()));
            let passed = checks.iter().filter(|c| c.pass).count();
            println!("  {:<24} {passed}/{} checks · {secs:>5.0}s{}", sc, checks.len(),
                     checks.iter().filter(|c| !c.pass).map(|c| format!("\n      ✗ {} — {}", c.name, c.detail)).collect::<String>());
            outcomes.push(Outcome { scenario: sc, secs, checks, transcript });
            for ext in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{ext}", db.display()));
            }
        }
        runs.push(ModelRun { model: model.clone(), load_secs, gen_tps, prompt_tps, outcomes });
    }
    let path = out_dir.join(format!("eval-{stamp}.md"));
    std::fs::write(&path, report(&runs))?;
    Ok(path)
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Load the model (timed) and measure generation speed on a fixed prompt.
async fn speed_probe(base: &Config, model: &str) -> Result<(f64, Option<f64>, Option<f64>)> {
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(base.llm.timeout_seconds.max(600))).build()?;
    let url = format!("{}/chat/completions", base.llm.base_url);
    let ask = |n: u32| json!({
        "model": model, "max_tokens": n, "temperature": 0.0,
        "chat_template_kwargs": {"enable_thinking": false},
        "messages": [{"role":"user","content":"Write about 250 words on keeping a tidy kitchen during a busy week."}],
    });
    let t0 = Instant::now();
    http.post(&url).json(&ask(1)).send().await?.error_for_status()?;
    let load = t0.elapsed().as_secs_f64();
    let v: Value = http.post(&url).json(&ask(400)).send().await?.error_for_status()?.json().await?;
    Ok((load, v["timings"]["predicted_per_second"].as_f64(), v["timings"]["prompt_per_second"].as_f64()))
}

// ------------------------------------------------------------------ fixture

/// A made-up household: 9–5 job, school pickup, three daily habits, a backlog of chores.
fn fixture(base: &Config, model: &str, db: &Path) -> Result<Arc<App>> {
    let mut cfg = base.clone();
    cfg.name = "Sam".into();
    cfg.address = "sir".into();
    cfg.db_path = db.to_path_buf();
    cfg.llm.model = model.into();
    cfg.telegram = TelegramConfig::default();
    cfg.email = EmailConfig::default();
    cfg.web.public_url = "http://alfred.example".into();
    cfg.planner.day_start = "06:00".into();
    cfg.planner.day_end = "22:00".into();
    cfg.planner.preferences = "On workdays I'm at the office 09:00–17:00 and nothing else fits there. \
        Dinner is cooked and eaten at home in the evening; dishes after dinner. I like a walk or study before work.".into();
    let app = App::new(cfg)?;
    let st = &app.store;
    st.add_anchor(&AnchorInput {
        title: Some("Work".into()), days: Some("weekdays".into()), start: Some("09:00".into()), end: Some("17:00".into()), ..Default::default()
    })?;
    let t = |title: &str, kind: &str, est: i64, w: f64| TaskInput {
        title: Some(title.into()), kind: Some(kind.into()), estimate_min: Some(est), weight: Some(w), area: Some("Home".into()), ..Default::default()
    };
    st.add_task(&TaskInput { recur: Some("daily".into()), ..t("Cook dinner", "habit", 45, 0.7) })?;
    st.add_task(&TaskInput { recur: Some("daily".into()), ..t("Do the dishes", "habit", 20, 0.5) })?;
    st.add_task(&TaskInput { recur: Some("daily".into()), area: Some("Personal".into()), ..t("Spanish study", "habit", 30, 0.6) })?;
    st.add_task(&TaskInput {
        recur: Some("weekdays".into()), due_time: Some("17:30".into()), ..t("School pickup", "task", 20, 0.9)
    })?;
    st.add_task(&TaskInput { due_date: Some("today".into()), area: Some("Business".into()), ..t("Send invoice", "task", 15, 0.8) })?;
    st.add_task(&t("Clean the garage", "todo", 180, 0.4))?;
    st.add_task(&t("Fix the fence gate", "todo", 60, 0.5))?;
    st.add_task(&t("Organise the pantry", "todo", 45, 0.3))?;
    let soon = (st.today() + Duration::days(5)).to_string();
    st.add_task(&TaskInput { due_date: Some(soon), area: Some("Personal".into()), ..t("Sort tax documents", "todo", 60, 0.8) })?;
    st.add_list_items("Groceries", &["bread".into()], Some("Home"))?;
    st.log_metric("Weight", 184.0, None, "", "lb")?;
    Ok(app)
}

fn next_weekday(from: NaiveDate, wd: Weekday) -> NaiveDate {
    let mut d = from + Duration::days(1);
    while d.weekday() != wd {
        d += Duration::days(1);
    }
    d
}

fn next_workday(from: NaiveDate) -> NaiveDate {
    let mut d = from + Duration::days(1);
    while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
        d += Duration::days(1);
    }
    d
}

// ---------------------------------------------------------------- scenarios

async fn scenario(base: &Config, model: &str, db: &Path, name: &str) -> Result<(Vec<Check>, String)> {
    let app = fixture(base, model, db)?;
    let st = &app.store;
    let today = st.today();
    let before: Vec<i64> = st.tasks("open", None)?.iter().map(|t| t.id).collect();
    let new_tasks = |app: &App| -> Result<Vec<crate::store::Task>> {
        Ok(app.store.tasks("open", None)?.into_iter().filter(|t| !before.contains(&t.id)).collect())
    };
    let mut c = vec![];
    let mut transcript: String;
    let say = |text: &'static str| {
        let app = app.clone();
        async move {
            let r = app.agent.handle(text, "eval").await?;
            let mut t = format!("> {text}\n");
            for a in &r.actions {
                let _ = writeln!(t, "  {} {} — {}", if a.ok { "✓" } else { "✗" }, a.tool, a.summary);
            }
            let _ = writeln!(t, "{}", r.reply);
            anyhow::Ok((r, t))
        }
    };

    match name {
        "plan-workday" | "plan-weekend" => {
            let date = if name == "plan-workday" { next_workday(today) } else { next_weekday(today, Weekday::Sat) };
            let day = planner::plan_day(&app.planner(), date, &PlanOptions::default()).await?;
            transcript = plan_text(&day);
            c.push(check("model produced the plan (not the fallback)", !day.summary.starts_with("A plain draft"), day.summary.clone()));
            c.extend(sanity(&day));
            let start_of = |needle: &str| day.blocks.iter().find(|b| b.title.to_lowercase().contains(needle)).and_then(|b| to_min(&b.start));
            for h in ["cook dinner", "dishes", "spanish"] {
                c.push(check(&format!("habit placed: {h}"), start_of(h).is_some(), ""));
            }
            let dinner = start_of("dinner");
            c.push(check("dinner in the evening (≥16:30)", dinner.is_some_and(|m| m >= 16 * 60 + 30), fmt(dinner)));
            c.push(check("dishes after dinner", match (dinner, start_of("dishes")) { (Some(a), Some(b)) => b > a, _ => false }, fmt(start_of("dishes"))));
            let todos = day.blocks.iter().filter(|b| ["garage", "fence", "pantry", "tax"].iter().any(|k| b.title.to_lowercase().contains(k))).count();
            if name == "plan-workday" {
                c.push(check("school pickup pinned at 17:30", day.blocks.iter().any(|b| b.title.contains("pickup") && b.start == "17:30"), ""));
                c.push(check("work block 09:00–17:00", day.blocks.iter().any(|b| b.title == "Work" && b.start == "09:00" && b.end == "17:00"), ""));
                let in_work = day.blocks.iter().filter(|b| b.title != "Work" && to_min(&b.start).is_some_and(|s| s >= 540 && s < 1020)).map(|b| b.title.clone()).collect::<Vec<_>>();
                c.push(check("nothing scheduled during work", in_work.is_empty(), in_work.join(", ")));
            } else {
                c.push(check("no work block at the weekend", !day.blocks.iter().any(|b| b.title == "Work"), ""));
                c.push(check("at least two to-dos fitted into the free day", todos >= 2, format!("{todos} placed")));
            }
        }
        "remind-at-time" => {
            let (_, t) = say("Remind me to call the plumber on Thursday at 2pm").await?;
            transcript = t;
            let n = new_tasks(&app)?;
            let thu = parse_date(Some("thursday"), today)?.unwrap_or_default();
            c.push(check("exactly one item created", n.len() == 1, titles(&n)));
            if let Some(x) = n.first() {
                c.push(check("dated Thursday", x.due_date.as_deref() == Some(thu.as_str()) || x.remind_at.as_deref().is_some_and(|r| r.starts_with(&thu)), format!("{:?}", x.due_date)));
                c.push(check("time 14:00", x.due_time.as_deref() == Some("14:00") || x.remind_at.as_deref().is_some_and(|r| r.ends_with("14:00")), format!("{:?} / {:?}", x.due_time, x.remind_at)));
            }
        }
        "two-items-one-message" => {
            let (_, t) = say("Remind me that the window cleaner comes on Friday and I need to tidy the garden on Thursday").await?;
            transcript = t;
            let n = new_tasks(&app)?;
            let (thu, fri) = (parse_date(Some("thursday"), today)?.unwrap_or_default(), parse_date(Some("friday"), today)?.unwrap_or_default());
            c.push(check("exactly two items (no duplicates)", n.len() == 2, titles(&n)));
            // A to-do's planned day lives in do_date; a task's in due_date.
            let on = |d: &str| n.iter().any(|t| t.due_date.as_deref() == Some(d) || t.do_date.as_deref() == Some(d));
            c.push(check("one on Thursday", on(&thu), ""));
            c.push(check("one on Friday", on(&fri), ""));
        }
        "todo-someday" => {
            let (_, t) = say("At some point I'd like to repaint the shed").await?;
            transcript = t;
            let n = new_tasks(&app)?;
            c.push(check("exactly one item", n.len() == 1, titles(&n)));
            if let Some(x) = n.first() {
                c.push(check("kind = to-do", x.kind == "todo", x.kind.clone()));
                c.push(check("no time or reminder invented", x.due_time.is_none() && x.remind_at.is_none(), format!("{:?} {:?}", x.due_time, x.remind_at)));
                c.push(check("estimate given", x.estimate_min.is_some(), ""));
            }
        }
        "new-habit" => {
            let (_, t) = say("I want to start practising guitar every day").await?;
            transcript = t;
            let n = new_tasks(&app)?;
            c.push(check("exactly one item", n.len() == 1, titles(&n)));
            if let Some(x) = n.first() {
                c.push(check("kind = habit", x.kind == "habit", x.kind.clone()));
                c.push(check("repeats daily", x.recur.as_deref() == Some("daily"), format!("{:?}", x.recur)));
            }
        }
        "grocery-items" => {
            let (_, t) = say("Add milk and eggs to the groceries").await?;
            transcript = t;
            let lists = st.lists()?;
            let g = lists.iter().find(|l| l.name == "Groceries");
            let has = |w: &str| g.is_some_and(|l| l.items.iter().any(|i| i.text.to_lowercase().contains(w)));
            c.push(check("milk on Groceries", has("milk"), ""));
            c.push(check("eggs on Groceries", has("egg"), ""));
            c.push(check("no new list created", lists.len() == 1, lists.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(", ")));
            c.push(check("no tasks created", new_tasks(&app)?.is_empty(), titles(&new_tasks(&app)?)));
        }
        "mark-done" => {
            let (_, t) = say("Done with the invoice").await?;
            transcript = t;
            let open = st.tasks("open", None)?;
            c.push(check("invoice marked done", !open.iter().any(|t| t.title == "Send invoice"), ""));
            c.push(check("nothing else completed", open.len() + 1 == before.len(), format!("{} open of {}", open.len(), before.len())));
        }
        "day-off" => {
            let fri = next_weekday(today, Weekday::Fri);
            let (_, t) = say("I'm taking Friday off work to get some home projects done").await?;
            transcript = t;
            let work = st.anchors()?.into_iter().find(|a| a.title == "Work");
            c.push(check("work taken off Friday", work.is_some_and(|a| a.skips.contains(&fri.to_string())), ""));
            let day = st.day_schedule(fri)?;
            transcript += &plan_text(&day);
            c.push(check("Friday planned", !day.blocks.is_empty(), ""));
            c.push(check("no work block on Friday", !day.blocks.iter().any(|b| b.title == "Work"), ""));
            let projects = day.blocks.iter().filter(|b| ["garage", "fence", "pantry", "tax"].iter().any(|k| b.title.to_lowercase().contains(k))).count();
            c.push(check("at least two home projects scheduled", projects >= 2, format!("{projects} placed")));
        }
        "log-weight" => {
            let (_, t) = say("Weighed 182.4 this morning").await?;
            transcript = t;
            let m = st.metrics()?.into_iter().find(|m| m.name == "Weight");
            let vals: Vec<f64> = match &m { Some(m) => st.metric_entries(m.id, None)?.iter().map(|e| e.value).collect(), None => vec![] };
            c.push(check("182.4 logged on Weight", vals.iter().any(|v| (v - 182.4).abs() < 0.01), format!("{vals:?}")));
            c.push(check("no duplicate metric", st.metrics()?.len() == 1, ""));
        }
        "conversation" => {
            let (r, t) = say("How is my week looking?").await?;
            transcript = t;
            c.push(check("replies", r.reply.len() > 40, ""));
            c.push(check("addresses the user as sir", r.reply.to_lowercase().contains("sir"), ""));
            c.push(check("no exclamation marks (persona)", !r.reply.contains('!'), ""));
            c.push(check("doesn't create anything", new_tasks(&app)?.is_empty(), titles(&new_tasks(&app)?)));
            c.push(check("mentions something real (invoice, tax or pickup)",
                         ["invoice", "tax", "pickup", "pick-up", "pick up"].iter().any(|k| r.reply.to_lowercase().contains(k)), ""));
        }
        "morning-report" => {
            let r = app.build_report("morning").await?;
            transcript = r.text.clone();
            c.push(check("report written", r.text.len() > 200, format!("{} chars", r.text.len())));
            c.push(check("no exclamation marks (persona)", !r.text.contains('!'), ""));
            c.push(check("mentions the invoice due today", r.text.to_lowercase().contains("invoice"), ""));
        }
        other => anyhow::bail!("unknown scenario {other}"),
    }
    Ok((c, transcript))
}

fn sanity(day: &DaySchedule) -> Vec<Check> {
    let mut spans: Vec<(i64, i64, &str)> =
        day.blocks.iter().filter_map(|b| Some((to_min(&b.start)?, to_min(&b.end)?, b.title.as_str()))).collect();
    spans.sort();
    let overlaps: Vec<String> = spans.windows(2).filter(|w| w[1].0 < w[0].1 && w[0].2 != "Work" && w[1].2 != "Work").map(|w| format!("{} / {}", w[0].2, w[1].2)).collect();
    let outside: Vec<&str> = spans.iter().filter(|s| s.0 < 360 || s.1 > 1320).map(|s| s.2).collect();
    vec![
        check("no overlapping blocks", overlaps.is_empty(), overlaps.join("; ")),
        check("everything inside 06:00–22:00", outside.is_empty(), outside.join(", ")),
    ]
}

fn fmt(m: Option<i64>) -> String {
    m.map(|m| format!("{:02}:{:02}", m / 60, m % 60)).unwrap_or("not placed".into())
}

fn titles(ts: &[crate::store::Task]) -> String {
    ts.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(", ")
}

fn plan_text(day: &DaySchedule) -> String {
    let mut s = format!("{} {} — {}\n", day.weekday, day.date, day.summary);
    for b in &day.blocks {
        let _ = writeln!(s, "  {}–{}  {}", b.start, b.end, b.title);
    }
    s
}

// ------------------------------------------------------------------- report

fn report(runs: &[ModelRun]) -> String {
    let mut s = String::from("# Alfred model eval\n\n");
    let _ = writeln!(s, "| Model | Checks passed | Scenarios fully passed | Total time | Load | Gen tok/s | Prompt tok/s |\n|---|---|---|---|---|---|---|");
    for r in runs {
        let (p, n) = r.outcomes.iter().flat_map(|o| &o.checks).fold((0, 0), |(p, n), c| (p + c.pass as usize, n + 1));
        let full = r.outcomes.iter().filter(|o| o.checks.iter().all(|c| c.pass)).count();
        let total: f64 = r.outcomes.iter().map(|o| o.secs).sum();
        let _ = writeln!(s, "| {} | {p}/{n} ({:.0}%) | {full}/{} | {:.0} min | {:.0}s | {} | {} |", r.model, 100.0 * p as f64 / n.max(1) as f64,
                         r.outcomes.len(), total / 60.0, r.load_secs,
                         r.gen_tps.map(|v| format!("{v:.1}")).unwrap_or("?".into()), r.prompt_tps.map(|v| format!("{v:.0}")).unwrap_or("?".into()));
    }
    s += "\n## By scenario (checks passed · seconds)\n\n| Scenario |";
    for r in runs { let _ = write!(s, " {} |", r.model); }
    s += "\n|---|";
    for _ in runs { s += "---|"; }
    s += "\n";
    for sc in SCENARIOS {
        if !runs.iter().any(|r| r.outcomes.iter().any(|o| o.scenario == *sc)) { continue; }
        let _ = write!(s, "| {sc} |");
        for r in runs {
            match r.outcomes.iter().find(|o| o.scenario == *sc) {
                Some(o) => { let p = o.checks.iter().filter(|c| c.pass).count(); let _ = write!(s, " {}{p}/{} · {:.0}s |", if p == o.checks.len() { "✅ " } else { "" }, o.checks.len(), o.secs); }
                None => s += " – |",
            }
        }
        s += "\n";
    }
    for r in runs {
        let _ = writeln!(s, "\n## {}\n", r.model);
        for o in &r.outcomes {
            let _ = writeln!(s, "### {} ({:.0}s)\n", o.scenario, o.secs);
            for c in &o.checks {
                let _ = writeln!(s, "- {} {}{}", if c.pass { "✅" } else { "❌" }, c.name, if c.detail.is_empty() { String::new() } else { format!(" — {}", c.detail) });
            }
            if !o.transcript.is_empty() {
                let _ = writeln!(s, "\n```\n{}\n```\n", o.transcript.trim());
            }
        }
    }
    s
}
