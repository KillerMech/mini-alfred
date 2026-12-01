# Alfred

**A private butler for your life that runs on your own computer.**

Alfred keeps track of your habits, appointments, to-dos, checklists, goals and long-term numbers like your weight. He drafts a time-blocked schedule for each day around your fixed commitments, pings you on Telegram as each block starts, and checks in at the end of the day. Each morning and evening he writes you a short briefing by email. You talk to him in plain English, on Telegram or in the web app.

He speaks as an English butler of the old school: courteous, unflappable, quietly witty, and honest with you when you're letting something slide.

Everything runs locally: a single Rust binary, a SQLite file, and a local LLM (Gemma via [llama.cpp](https://github.com/ggml-org/llama.cpp)'s `llama-server`). Nothing leaves your machine except the Telegram messages and emails you configure.

```
            ┌──────────────── alfred (one Rust binary) ────────────────┐
 Telegram ⇄ │ telegram.rs ─┐                                           │
            │              ├─► agent.rs ─► llm.rs ─► llama-server :8080 │──► Gemma (local)
 Browser  ⇄ │ web.rs (API +│     │ tools                               │
  (LAN)     │  React app)  │     ▼                                     │
            │ scheduler.rs ┴─► store.rs / planner.rs ─► SQLite         │
 Email   ◄─ │ reports.rs + mailer.rs ─► any SMTP server                │
            └──────────────────────────────────────────────────────────┘
```

## What it does

**Three kinds of things to do**

| Kind | What it is | How Alfred handles it |
|---|---|---|
| **Habit** | Something you do daily or every so often: study, dishes, mow the lawn on Saturdays | Finds a sensible slot each day, tracks your 🔥 streak, and moves on if you miss one |
| **Task** | Happens at a set date and time: school pickup at 5:15, the dentist on Thursday at 2 | Pinned to its time on the schedule. Optional Telegram reminder |
| **To-do** | Something to get done eventually: clean the garage, fix the fence | Kept in a backlog with an importance weight and a time estimate. Alfred fits to-dos into free time, earlier as a deadline nears |

**Daily schedules**
- **Fixed commitments ("anchors"):** work hours, commutes, the gym, standing appointments. Tag one with an area (e.g. a bus commute → Business) and that area's items can go inside it.
- **Drafts:** Alfred drafts tomorrow every evening and the whole week on Sunday evening. Gemma lays out the day, and Rust checks there are no overlaps, nothing outside your hours, and that pinned items stay put. If the model is unavailable, a simple slot-filler drafts the day instead.
- **Days off:** "I'm taking Thursday off to get some home projects done" takes work (and its commutes) off that day and fills the time from your backlog.
- **Changing a plan:** move or resize blocks in the web app, or tell Alfred ("move the gym to 7", "replan the rest of today"). Days you've edited by hand are left alone.

**Keeping you on track**
- **Telegram pings** as each block starts, with ✅ Done / ⏭ Skip buttons.
- **End-of-day check-in at 20:00.** For anything still open you can mark it done, push it to tomorrow or next week, put it back on the list, skip it, or cancel it.
- **Morning briefing and evening wrap-up emails**, written by Gemma from your real data.
- **Importance weights** (0.0–1.0) on every item. Alfred sets them, weighing your active goals.

**Also included**
- Checklists (groceries, packing).
- Metrics with targets and charts (weight, sleep, revenue).
- Goals linked to metrics or tasks.
- A journal.

**Web app**
- Pages: Today, Schedule (week view with drag to move), Habits / Tasks / To-dos, Goals, Tracking, Lists, Chat, Journal, Reports and Settings.
- Styled like a gentleman's study: parchment, leather and brass.
- Password-protected and served on your home network.

## Requirements

- **macOS**: the install script sets up a launchd service. The binary itself also runs on Linux; there you'd run it under systemd or similar.
- **[Rust](https://rustup.rs)** (stable, 2024 edition) and **Node.js 20+**.
- **An OpenAI-compatible local LLM server** with tool calling, e.g. `llama-server` running a Gemma instruct model. Alfred was built against `gemma-4-26B-it-Q8_0.gguf`, which needs a Mac with plenty of unified memory. A smaller instruct model will work, but plans less well.
- **Optional:**
  - A Telegram bot, for chat, reminders, pings and the check-in.
  - An SMTP account, for the emails. Proton Mail Bridge, Fastmail and Gmail app passwords all work.

## Install

```bash
git clone <this repo> && cd motivate-me-alfred

# 1. Start your model server, e.g.
llama-server -m ~/models/gemma-4-26B-it-Q8_0.gguf --port 8080 --jinja

# 2. Build, install and start Alfred (creates a config on first run)
./scripts/install.sh
```

`install.sh` does the following:
- Builds the React frontend and the release binary.
- Installs the binary to `~/.local/bin/alfred`.
- On first run, writes `~/.config/alfred/config.toml` (mode 600) with a random web password, and prints it.
- Registers the launchd agent `com.alfred.server`, which starts at login and restarts if it crashes.

Run it again after every `git pull` to upgrade. Your data and config are left alone.

## Configure

Edit `~/.config/alfred/config.toml`, then restart with `./scripts/install.sh`, or `launchctl kickstart -k gui/$(id -u)/com.alfred.server`.

| Section | What to set |
|---|---|
| top level | `name` (your first name), `address` (how Alfred addresses you: "sir", "ma'am", your name), `timezone` |
| `[llm]` | `base_url` and `model` of your local server |
| `[telegram]` | `bot_token` from [@BotFather](https://t.me/BotFather) (`/newbot`). `chat_ids` = your Telegram user id. If you don't know it, press **Start** in your bot and send `/start`; Alfred replies with it. Only listed chats can talk to him. |
| `[email]` | SMTP `host`/`port`/`username`/`password` and the `to` address. Leave blank to disable email. |
| `[schedule]` | Times for the morning email, evening email and Telegram check-in |
| `[planner]` | `day_start`/`day_end`, `week_day` (which evening drafts the whole week), `ping_blocks`, and `preferences`: your routine in plain words, e.g. "On workdays I'm on the bus 7–8am; deep work before noon; family dinner at 6" |
| `[web]` | `port` (default 8765; use 80 for a clean URL), `password`, and `public_url` (the address used in email links) |

Then open `http://<your-mac>.local:8765` from any device on your network. For a friendlier name like `http://alfred.lan`, add a local DNS record on your router or Pi-hole pointing to the Mac, and set `port = 80`.

**Getting started:** tell Alfred about your week on Telegram, for example:

> I work 8–4:30 weekdays. Gym Mon/Wed/Fri at 6am. I pick the kids up at 3:15 on weekdays. I do the dishes every night and study Spanish daily. Add some chores I'd like to get done eventually: clean the garage, fix the fence gate, organise the pantry.

Then say "plan the rest of my week".

## Everyday use

| On Telegram | |
|---|---|
| plain English | "weighed 199 this morning", "done with the invoice", "remind me to call the plumber Thursday at 2pm", "move the gym to 7" |
| `/today` · `/plan [tomorrow\|day]` | what's on today, and a day's schedule |
| `/checkin` | run the end-of-day check-in now |
| `/lists` · `/goals` · `/done n` · `/report` | quick views and actions that work even when the model is down |

```
alfred serve                       # web + Telegram + scheduler (what launchd runs)
alfred init                        # write a starter config
alfred ask "plan tomorrow"         # talk to Alfred from the terminal
alfred report morning|evening      # build and email a report now (--print to preview the HTML)
alfred weigh                       # have Alfred weigh and estimate items that lack it
alfred telegram-test               # send a test Telegram message
```

## Where things live

| | |
|---|---|
| Binary | `~/.local/bin/alfred` |
| Config (secrets) | `~/.config/alfred/config.toml` |
| Data | `~/.local/share/alfred/alfred.db`. Back this file up (Time Machine is fine) |
| Logs | `~/Library/Logs/alfred.log` |

None of these are in the repository, so the repo holds no personal data or secrets.

## Privacy & security

- **Telegram:** only chat ids listed in `chat_ids` can talk to Alfred.
- **Web app:** password-protected and meant for your LAN or VPN (e.g. WireGuard). It uses plain HTTP, so don't expose it to the internet. If you need remote access, use a VPN, or put it behind a reverse proxy with TLS.
- **Model calls** go only to your local LLM server.

## Development

```bash
cargo test                                   # unit tests (recurrence, parsing, store, planner)
cd frontend && npm install && npm run dev    # Vite dev server; proxies /api → 127.0.0.1:8799
ALFRED_CONFIG=/path/to/test.toml cargo run -- serve   # a test instance (set [web] port = 8799 and a separate db_path)
```

- **Backend:** Rust (axum, tokio, rusqlite, reqwest, lettre, minijinja).
- **Frontend:** React 19, Vite, Tailwind v4 and Recharts, embedded in the binary at build time.
- **LLM calls are queued:** llama-server's router keeps one model loaded at a time, so requests wait their turn and slow first responses are tolerated.
- **Planning speed:** a day takes about a minute (longer with large models).

## License

Alfred is **source-available** under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). Copyright (c) 2026 KillerMech; see [NOTICE](NOTICE).

- **Free for noncommercial use.** You may use, modify and share it for personal use, hobby projects, research and study, and at charities, schools and public bodies.
- **Commercial use is not permitted** without a separate license. That includes selling it, offering it as a paid service, or using it in a business. To ask about one, open an issue on GitHub.
- If you share copies or changes, include the license (or its URL) and the `Required Notice` line from `NOTICE`.
