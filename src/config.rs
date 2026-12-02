//! Configuration. Secrets live outside the repo in ~/.config/alfred/config.toml (mode 600).

use anyhow::{Context, Result};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

pub fn config_path() -> PathBuf {
    std::env::var("ALFRED_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home().join(".config/alfred/config.toml"))
}

fn default_db() -> PathBuf {
    home().join(".local/share/alfred/alfred.db")
}
/// The macOS account's first name (e.g. "Jane" from "Jane Doe"), else "friend". Set `name` in the config.
fn default_name() -> String {
    std::process::Command::new("id").arg("-F").output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "friend".into())
}
fn default_tz() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "America/Chicago".into())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    pub base_url: String,
    pub model: String,
    pub timeout_seconds: u64,
    pub max_tokens: u32,
}
impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:8080/v1".into(),
            model: "gemma-4-26B-it-Q8_0.gguf".into(),
            timeout_seconds: 900, // router may need to swap the model in
            max_tokens: 4096,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct TelegramConfig {
    pub bot_token: String,
    pub chat_ids: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct EmailConfig {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub username: String,
    pub password: String,
    pub to: String,
    pub from_name: String,
}
impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            smtp_host: "127.0.0.1".into(),
            smtp_port: 1025,
            username: String::new(),
            password: String::new(),
            to: String::new(),
            from_name: "Alfred".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ScheduleConfig {
    pub morning: String,
    pub evening: String,
    /// End-of-day check-in on Telegram (Done / Tomorrow / In a week / Cancel per open item).
    pub checkin: String,
    /// Also send a short Telegram summary alongside the morning email.
    pub morning_telegram: bool,
    /// Evening Telegram check-in nudging metrics that weren't logged.
    pub evening_checkin: bool,
}
impl Default for ScheduleConfig {
    fn default() -> Self {
        Self { morning: "06:30".into(), evening: "20:30".into(), checkin: "20:00".into(), morning_telegram: true, evening_checkin: true }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct PlannerConfig {
    /// Waking/planning window.
    pub day_start: String,
    pub day_end: String,
    /// Free-text preferences handed to the planner, e.g. "deep work before noon, gym at 6am, no work after 6pm".
    pub preferences: String,
    /// Day whose evening drafts the whole following week (mon..sun).
    pub week_day: String,
    /// Default minutes for tasks without an estimate.
    pub default_estimate: i64,
    /// Telegram ping at the start of each block.
    pub ping_blocks: bool,
}
impl Default for PlannerConfig {
    fn default() -> Self {
        Self {
            day_start: "06:00".into(),
            day_end: "22:00".into(),
            preferences: String::new(),
            week_day: "sun".into(),
            default_estimate: 30,
            ping_blocks: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WebConfig {
    pub host: String,
    pub port: u16,
    pub password: String,
    /// Base URL used for links inside emails, e.g. http://alfred.lan or http://192.168.1.50:8765
    pub public_url: String,
}
impl Default for WebConfig {
    fn default() -> Self {
        Self { host: "0.0.0.0".into(), port: 8765, password: String::new(), public_url: String::new() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub name: String,
    /// How Alfred addresses the user ("sir").
    pub address: String,
    pub timezone: String,
    pub db_path: PathBuf,
    pub llm: LlmConfig,
    pub telegram: TelegramConfig,
    pub email: EmailConfig,
    pub schedule: ScheduleConfig,
    pub planner: PlannerConfig,
    pub web: WebConfig,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            name: default_name(),
            address: "sir".into(),
            timezone: default_tz(),
            db_path: default_db(),
            llm: Default::default(),
            telegram: Default::default(),
            email: Default::default(),
            schedule: Default::default(),
            planner: Default::default(),
            web: Default::default(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let mut cfg: Config = if path.exists() {
            let text = std::fs::read_to_string(path)?;
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?
        } else {
            Config::default()
        };
        if let Some(rest) = cfg.db_path.to_str().and_then(|s| s.strip_prefix("~/")) {
            cfg.db_path = home().join(rest);
        }
        Ok(cfg)
    }

    pub fn tz(&self) -> Tz {
        self.timezone.parse().unwrap_or(chrono_tz::America::Chicago)
    }
}

pub fn random_token(bytes: usize) -> String {
    use std::io::Read;
    let mut buf = vec![0u8; bytes];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).expect("urandom");
    hex::encode(buf)
}

pub fn write_template(path: &Path) -> Result<String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let password = random_token(6);
    let text = format!(
        r#"# Alfred configuration. Keep private (chmod 600).
name = "{name}"       # your first name
address = "sir"      # how Alfred addresses you
timezone = "{tz}"

[llm]
base_url = "http://127.0.0.1:8080/v1"
model = "gemma-4-26B-it-Q8_0.gguf"

[telegram]
bot_token = ""     # from @BotFather
chat_ids = []      # your Telegram user id; only these chats may talk to Alfred

[email]
smtp_host = "127.0.0.1"   # Proton Mail Bridge
smtp_port = 1025
username = ""
password = ""
to = ""

[schedule]
morning = "06:30"
evening = "20:30"
checkin = "20:00"   # end-of-day check-in on Telegram

[planner]
day_start = "06:00"
day_end = "22:00"
preferences = ""   # e.g. "deep work before noon; gym 6am; family time after 6pm"
week_day = "sun"   # that evening drafts the whole next week
ping_blocks = true

[web]
host = "0.0.0.0"
port = 8765
password = "{password}"
public_url = ""
"#,
        tz = default_tz(),
        name = default_name()
    );
    std::fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(password)
}
