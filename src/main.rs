//! Alfred — a fully local life organizer and coach.

mod agent;
mod app;
mod config;
mod db;
mod eval;
mod household;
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
  alfred user add <username> --name <Name> [--address <how to address them>] [--email <addr>]
                               add a household member (prints their first password)
  alfred user list             list household members
  alfred user password <username>   set a new random password and print it
  (ask, report and weigh act for the first member, or --user <username>)
  alfred eval <model> [<model>...] [--only <scenario>]
                               score local models on everyday scenarios (throwaway data; report in target/eval/)
";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "alfred=info,tower_http=warn".into()))
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "serve".into());
    let cmd = cmd.as_str();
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
    let hh = app::Household::open(cfg)?;
    // --user <username> picks whose Alfred a command acts for (default: the first member).
    let mut args = args.clone();
    let who = match args.iter().position(|a| a == "--user") {
        Some(i) if i + 1 < args.len() => {
            let u = args.remove(i + 1);
            args.remove(i);
            Some(hh.dir.user_by_username(&u)?.ok_or_else(|| anyhow::anyhow!("no member called {u}"))?.id)
        }
        _ => None,
    };
    let uid = match who {
        Some(id) => id,
        None => hh.dir.users()?.first().map(|u| u.id).ok_or_else(|| anyhow::anyhow!("no household members yet"))?,
    };
    let app = hh.app(uid)?;

    match cmd {
        "serve" => {
            let addr = format!("{}:{}", hh.base.web.host, hh.base.web.port);
            tokio::spawn(telegram::Telegram::run(hh.clone()));
            tokio::spawn(scheduler::run(hh.clone()));
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            let names: Vec<String> = hh.dir.users()?.into_iter().map(|u| u.username).collect();
            tracing::info!("Alfred is up at http://{addr} for {} member(s) (emails link to {})", names.len(), app.web_url());
            axum::serve(listener, web::router(hh)).await?;
        }
        "user" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
            match sub {
                "add" => {
                    let username = args.get(2).filter(|a| !a.starts_with("--")).ok_or_else(|| anyhow::anyhow!("usage: alfred user add <username> --name <Name>"))?;
                    let name = flag("--name").unwrap_or_else(|| username.clone());
                    let address = flag("--address").unwrap_or_else(|| "ma'am".into());
                    let password = config::random_token(8);
                    let db = hh.base.db_path.parent().map(|p| p.join(format!("{}.db", username.to_lowercase()))).unwrap_or_default();
                    // A new member starts from the household's default settings, not anyone else's routine.
                    let mut settings = household::Settings::default();
                    settings.schedule = hh.base.schedule.clone();
                    let u = hh.dir.add_user(username, &name, &address, &password, &db, &settings)?;
                    if let Some(e) = flag("--email") {
                        hh.dir.update_profile(u.id, None, None, Some(&e))?;
                    }
                    println!("Added {} ({}), addressed as \"{}\".\nUsername: {}\nPassword: {password}\n\
                              They can change it, link Telegram and set their routine under Settings in the web app.",
                             u.name, u.username, u.address, u.username);
                }
                "password" => {
                    let username = args.get(2).ok_or_else(|| anyhow::anyhow!("usage: alfred user password <username>"))?;
                    let u = hh.dir.user_by_username(username)?.ok_or_else(|| anyhow::anyhow!("no member called {username}"))?;
                    let password = config::random_token(8);
                    hh.dir.set_password(u.id, &password)?;
                    println!("New password for {}: {password}", u.username);
                }
                _ => {
                    for u in hh.dir.users()? {
                        println!("{:>3}  {:<12} {:<16} addressed as \"{}\"{}", u.id, u.username, u.name, u.address,
                                 if u.telegram_chat_id.is_some() { " · Telegram linked" } else { "" });
                    }
                }
            }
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
