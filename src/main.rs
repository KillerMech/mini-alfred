//! Alfred — a fully local life organizer and coach.

mod agent;
mod app;
mod config;
mod db;
mod eval;
mod llm;
mod mailer;
mod persona;
mod planner;
mod recur;
mod reports;
mod schedule;
mod scheduler;
mod store;
mod telegram;
mod web;

use anyhow::Result;
use config::{Config, config_path};

const USAGE: &str = "alfred — local life organizer & coach

USAGE:
  alfred serve                 run web UI, Telegram bot and scheduler (default)
  alfred init                  write a starter config to ~/.config/alfred/config.toml
  alfred ask \"<message>\"       talk to Alfred from the terminal
  alfred report morning|evening [--print]   build and send (or print) a report
  alfred weigh                 let Alfred assign importance to unweighted tasks
  alfred telegram-test         send a test Telegram message
  alfred eval <model> [<model>...] [--only <scenario>]
                               score local models on everyday scenarios (throwaway data; report in target/eval/)
";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "alfred=info,tower_http=warn".into()))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    let path = config_path();

    if cmd == "init" {
        if path.exists() {
            println!("Config already exists at {}", path.display());
        } else {
            let pw = config::write_template(&path)?;
            println!("Wrote {}\nWeb password: {pw}\nFill in the telegram and email sections, then run `alfred serve`.", path.display());
        }
        return Ok(());
    }
    if matches!(cmd, "-h" | "--help" | "help") {
        print!("{USAGE}");
        return Ok(());
    }

    let cfg = Config::load(&path)?;
    let app = app::App::new(cfg)?;

    match cmd {
        "serve" => {
            let addr = format!("{}:{}", app.cfg.web.host, app.cfg.web.port);
            if app.cfg.web.password.is_empty() {
                anyhow::bail!("web.password is empty in {} — set one before exposing Alfred on the network", path.display());
            }
            tokio::spawn(telegram::Telegram::run(app.clone()));
            tokio::spawn(scheduler::run(app.clone()));
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            tracing::info!("Alfred is up at http://{addr}  (emails link to {})", app.web_url());
            axum::serve(listener, web::router(app)).await?;
        }
        "ask" => {
            let text = args[1..].join(" ");
            let r = app.agent.handle(&text, "cli").await?;
            for a in &r.actions {
                println!("  {} {}", if a.ok { "✓" } else { "✗" }, a.summary);
            }
            println!("\n{}", r.reply);
        }
        "report" => {
            let kind = args.get(1).map(String::as_str).unwrap_or("morning");
            if args.iter().any(|a| a == "--print") {
                let r = app.build_report(kind).await?;
                println!("Subject: {}\n\n{}", r.subject, r.html);
            } else {
                println!("Sent: {}", app.send_report(kind).await?);
            }
        }
        "weigh" => {
            let n = planner::weigh_unweighted(&app.planner()).await?;
            println!("weighted {n} task(s)");
            for t in app.store.tasks("open", None)? {
                println!("  {:>4}  {}", t.weight.map(|w| format!("{w:.2}")).unwrap_or("-".into()), t.title);
            }
        }
        "telegram-test" => {
            app.telegram.send_html("👋 Alfred here. Telegram is wired up.", None, None).await?;
            println!("sent");
        }
        "eval" => {
            let mut models = vec![];
            let mut only = None;
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                if a == "--only" { only = it.next().cloned(); } else { models.push(a.clone()); }
            }
            if models.is_empty() { models.push(app.cfg.llm.model.clone()); }
            let path = eval::run(&app.cfg, &models, only.as_deref()).await?;
            println!("\nReport: {}", path.display());
        }
        _ => print!("{USAGE}"),
    }
    Ok(())
}
