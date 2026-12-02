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

**A household**
- **Separate accounts:** each person in the house gets their own login, their own Alfred, and their own private database. That covers schedule, habits, to-dos, journal, metrics and chat. Alfred addresses each person their own way ("sir", "ma'am", a first name).
- **Sharing:** you choose what to share with whom. A shared list (groceries) can be used by both people, on the web or by telling Alfred "add eggs to the groceries". A shared calendar is read-only: the other person sees it beside their own, and can ask Alfred what you're doing on Thursday.
- **Suggestions, not assignments:** Alfred never puts work on someone else's list. Say "ask Jo whether she'd pick up the dry cleaning" and he passes it along politely. Jo decides with a tap; if she accepts, it joins her own list, and either way you're told.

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
| top level | `name` (your first name), `address` (how Alfred addresses you: "sir", "ma'am", your name), `timezone`. Only read on first start (see below). |
| `[llm]` | `base_url` and `model` of your local server |
| `[telegram]` | `bot_token` from [@BotFather](https://t.me/BotFather) (`/newbot`). Optionally `chat_ids` = your Telegram user id. Otherwise, link Telegram from **Settings** in the web app after first start. |
| `[email]` | SMTP `host`/`port`/`username`/`password` and the `to` address. Leave blank to disable email. |
| `[schedule]` | Times for the morning email, evening email and Telegram check-in. Only read on first start. |
| `[planner]` | `day_start`/`day_end`, `week_day` (which evening drafts the whole week), `ping_blocks`, and `preferences`: your routine in plain words, e.g. "On workdays I'm on the bus 7–8am; deep work before noon; family dinner at 6". Only read on first start. |
| `[web]` | `host` and `port` (default 0.0.0.0:8765; use port 80 for a clean URL, or 127.0.0.1 behind HTTPS), `password` (the first member's initial password), and `public_url` (the address used in email links) |

**First start:** the person in the config becomes the household's first member, with your name, address, password, Telegram chat, email and routine.
- **Where settings live afterwards:** after first start, each person's routine, times, name, address and password live in their own **Settings** page in the web app, not in the config file. The config keeps what the household shares: the model, the bot, the mail server and the web address.
- **Upgrading from an older single-person version:** the same thing happens automatically. Your data, logins and Telegram chat carry over.

Then open `http://<your-mac>.local:8765` from any device on your network. For a friendlier name like `http://alfred.lan`, add a local DNS record on your router or Pi-hole pointing to the Mac, and set `port = 80`. To serve it over HTTPS instead, see [HTTPS](#https-optional).

**Adding someone to the household:**

```bash
alfred user add jo --name Jo                    # addressed as "ma'am" unless you pass --address "sir" (or a name)
```

It prints Jo's username and first password. Jo logs in on the web app and can then:
- change her password and how Alfred addresses her
- set her own routine and briefing times (clear a time to turn that briefing or the check-in off)
- add an email address for her briefings; until she does, they're kept on her **Reports** page
- link Telegram: **Settings → Link Telegram** gives a code to send the bot as `/link 123456`

What each of you shares is chosen in **Settings → Sharing**. Other commands:
- `alfred user list` shows the household.
- `alfred user password jo` sets a new random password.

**Getting started:** tell Alfred about your week on Telegram, for example:

> I work 8–4:30 weekdays. Gym Mon/Wed/Fri at 6am. I pick the kids up at 3:15 on weekdays. I do the dishes every night and study Spanish daily. Add some chores I'd like to get done eventually: clean the garage, fix the fence gate, organise the pantry.

Then say "plan the rest of my week".

## HTTPS (optional)

A home-network name like `alfred.lan` can't get a public certificate, so Alfred uses [Caddy](https://caddyserver.com) with its own small certificate authority. Caddy takes ports 80 and 443 and forwards to Alfred on the Mac itself.

1. Install Caddy:

   ```bash
   brew install caddy
   ```

2. In `~/.config/alfred/config.toml`, under `[web]`, set:

   ```toml
   host = "127.0.0.1"
   port = 8765
   public_url = "https://alfred.lan"
   ```

   Then run `./scripts/install.sh`.

3. Run `./scripts/https.sh alfred.lan`, using your own hostname. This writes `~/.config/alfred/Caddyfile` and registers the launchd agent `com.alfred.caddy`. Plain `http://` addresses redirect to `https://`.

4. Trust the certificate once on each device that will use Alfred. Until you do, browsers show a security warning.

   | Device | How |
   |---|---|
   | The Mac running Alfred | `sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain ~/Library/Application\ Support/Caddy/pki/authorities/local/root.crt` |
   | iPhone / iPad | In Safari, open `http://alfred.lan/alfred-ca.crt` and tap **Allow**. Install it in **Settings → General → VPN & Device Management**. Then turn it on in **Settings → General → About → Certificate Trust Settings**. |
   | Another Mac | Open `http://alfred.lan/alfred-ca.crt`, add it to Keychain Access, then set it to **Always Trust**. |
   | Android | Download `http://alfred.lan/alfred-ca.crt`, then go to **Settings → Security → Encryption & credentials → Install a certificate → CA certificate**. |
   | Windows | Download it, double-click it, choose **Install Certificate → Local Machine**, and put it in **Trusted Root Certification Authorities**. |

**Caution:** a device that trusts this certificate will accept any certificate Caddy's authority signs, not just Alfred's. Its private key is in `~/Library/Application Support/Caddy` on the Mac, so keep that Mac secure. Only install the certificate on devices whose owners understand this, such as your household. If you'd rather avoid this step, a domain you own plus a real Let's Encrypt certificate works on every device with nothing to install.

To go back to plain HTTP:
- Run `launchctl bootout gui/$(id -u)/com.alfred.caddy`.
- Restore `host`, `port` and `public_url` in `config.toml`.
- Re-run `./scripts/install.sh`.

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
alfred user add|list|password      # manage household members
```

`ask`, `report` and `weigh` act for the first member, or for someone else with `--user <username>`.

## Where things live

| | |
|---|---|
| Binary | `~/.local/bin/alfred` |
| Config (secrets) | `~/.config/alfred/config.toml` |
| Data | `~/.local/share/alfred/`: `alfred.db` (the first member), `<username>.db` for each other member, and `household.db` (accounts, sharing, suggestions). Back up the folder (Time Machine is fine). |
| Logs | `~/Library/Logs/alfred.log` |

None of these are in the repository, so the repo holds no personal data or secrets.

## Privacy & security

- **Telegram:** Alfred only talks to chats linked to a household member. Linking takes a one-time code from that person's Settings page.
- **Between members:** each person's data is in a separate database. Nothing crosses over unless its owner shares it: a list, or a read-only calendar. Passwords are stored as Argon2 hashes.
- **Web app:** password-protected and meant for your LAN or VPN (e.g. WireGuard). Don't expose it to the internet. It serves plain HTTP unless you set up [HTTPS](#https-optional); with HTTPS the login cookie is marked `Secure`. For remote access, use a VPN.
- **Model calls** go only to your local LLM server.

## Development

```bash
cargo test                                   # unit tests (recurrence, parsing, store, planner)
cd frontend && npm install && npm run dev    # Vite dev server; proxies /api → 127.0.0.1:8799
ALFRED_CONFIG=/path/to/test.toml cargo run -- serve   # a test instance (set [web] port = 8799 and a separate db_path)
alfred eval model-a model-b [--only plan]    # score local models on everyday scenarios
```

**Comparing models:** `alfred eval` runs each model through a dozen everyday scenarios:
- planning a workday and a weekend
- "remind me Thursday at 2pm"
- two items in one message
- a someday to-do and a new habit
- grocery items and marking something done
- a day off
- logging a number
- small talk and the morning report

Each scenario gets a fresh throwaway database of made-up data. Your real data, Telegram and email are never touched. The command scores each check, times every scenario and measures generation speed. It writes a side-by-side report with transcripts to `target/eval/`. Model names are the ones your LLM server knows (`/v1/models`).

- **Backend:** Rust (axum, tokio, rusqlite, reqwest, lettre, minijinja).
- **Frontend:** React 19, Vite, Tailwind v4 and Recharts, embedded in the binary at build time.
- **LLM calls are queued:** llama-server's router keeps one model loaded at a time, so requests wait their turn and slow first responses are tolerated.
- **Planning speed:** a day takes about a minute (longer with large models).

## License

Alfred is **source-available** under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). Copyright (c) 2026 KillerMech; see [NOTICE](NOTICE).

- **Free for noncommercial use.** You may use, modify and share it for personal use, hobby projects, research and study, and at charities, schools and public bodies.
- **Commercial use is not permitted** without a separate license. That includes selling it, offering it as a paid service, or using it in a business. To ask about one, open an issue on GitHub.
- If you share copies or changes, include the license (or its URL) and the `Required Notice` line from `NOTICE`.
