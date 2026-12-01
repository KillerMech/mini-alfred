//! SQLite schema. One file, easy to back up.

use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS areas (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    icon TEXT NOT NULL DEFAULT '•',
    color TEXT NOT NULL DEFAULT '#64748b',
    sort INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS metrics (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    unit TEXT NOT NULL DEFAULT '',
    direction TEXT NOT NULL DEFAULT 'down' CHECK (direction IN ('up','down','none')),
    target REAL,
    remind_time TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS metric_entries (
    id INTEGER PRIMARY KEY,
    metric_id INTEGER NOT NULL REFERENCES metrics(id) ON DELETE CASCADE,
    value REAL NOT NULL,
    at TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_metric_entries ON metric_entries(metric_id, at);

CREATE TABLE IF NOT EXISTS goals (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '',
    target_date TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','done','paused','dropped')),
    metric_id INTEGER REFERENCES metrics(id) ON DELETE SET NULL,
    start_value REAL,
    target_value REAL,
    progress INTEGER,
    created_at TEXT NOT NULL,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS tasks (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    goal_id INTEGER REFERENCES goals(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    due_date TEXT,
    due_time TEXT,
    remind_at TEXT,
    reminded INTEGER NOT NULL DEFAULT 0,
    priority INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
    recur TEXT,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done','dropped')),
    created_at TEXT NOT NULL,
    completed_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status, due_date);

CREATE TABLE IF NOT EXISTS task_log (
    id INTEGER PRIMARY KEY,
    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    due_date TEXT,
    missed INTEGER NOT NULL DEFAULT 0,
    done_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS lists (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE IF NOT EXISTS list_items (
    id INTEGER PRIMARY KEY,
    list_id INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    checked INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    checked_at TEXT
);

CREATE TABLE IF NOT EXISTS notes (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    kind TEXT NOT NULL DEFAULT 'note' CHECK (kind IN ('note','journal','win')),
    text TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY,
    channel TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reports (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    subject TEXT NOT NULL,
    html TEXT NOT NULL,
    sent INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS anchors (
    id INTEGER PRIMARY KEY,
    area_id INTEGER REFERENCES areas(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    days TEXT,                     -- 'mon,tue,...' for recurring anchors
    date TEXT,                     -- YYYY-MM-DD for one-off appointments
    start TEXT NOT NULL,           -- HH:MM
    end TEXT NOT NULL,             -- HH:MM
    active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schedule_days (
    date TEXT PRIMARY KEY,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','edited','approved')),
    summary TEXT NOT NULL DEFAULT '',
    unplaced TEXT NOT NULL DEFAULT '[]',   -- JSON array of task ids that didn't fit
    generated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schedule_blocks (
    id INTEGER PRIMARY KEY,
    date TEXT NOT NULL,
    start TEXT NOT NULL,
    end TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'task',     -- anchor | task | habit | focus | break | meal | admin | buffer
    task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
    anchor_id INTEGER REFERENCES anchors(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned','done','skipped')),
    pinged INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_blocks_date ON schedule_blocks(date, start);

CREATE TABLE IF NOT EXISTS kv (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

const DEFAULT_AREAS: &[(&str, &str, &str, i64)] = &[
    ("Health", "💪", "#10b981", 1),
    ("Home", "🏠", "#f59e0b", 2),
    ("Business", "💼", "#6366f1", 3),
    ("Personal", "🌱", "#0ea5e9", 4), // catch-all; add more from the web UI
];

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
    conn.execute_batch(SCHEMA)?;
    migrate(&conn)?;
    let has: i64 = conn.query_row("SELECT COUNT(*) FROM areas", [], |r| r.get(0))?;
    if has == 0 {
        for (name, icon, color, sort) in DEFAULT_AREAS {
            conn.execute(
                "INSERT INTO areas(name, icon, color, sort) VALUES (?1,?2,?3,?4)",
                rusqlite::params![name, icon, color, sort],
            )?;
        }
    }
    Ok(conn)
}

/// Additive column migrations for databases created by older versions.
fn migrate(conn: &Connection) -> Result<()> {
    let has = |table: &str, col: &str| -> Result<bool> {
        let mut st = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let cols: Vec<String> = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        Ok(cols.iter().any(|c| c == col))
    };
    if !has("tasks", "kind")? {
        // habit = recurring, flexible time · task = happens at a set time · todo = backlog, get it done eventually
        conn.execute_batch(
            "ALTER TABLE tasks ADD COLUMN kind TEXT NOT NULL DEFAULT 'todo';
             ALTER TABLE tasks ADD COLUMN do_date TEXT;
             UPDATE tasks SET kind = CASE WHEN due_time IS NOT NULL THEN 'task' WHEN recur IS NOT NULL THEN 'habit' ELSE 'todo' END;",
        )?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS anchor_skips (
            anchor_id INTEGER NOT NULL REFERENCES anchors(id) ON DELETE CASCADE,
            date TEXT NOT NULL,
            PRIMARY KEY (anchor_id, date)
        );",
    )?;
    if !has("tasks", "weight")? {
        conn.execute_batch("ALTER TABLE tasks ADD COLUMN weight REAL")?;
    }
    if !has("tasks", "estimate_min")? {
        conn.execute_batch("ALTER TABLE tasks ADD COLUMN estimate_min INTEGER")?;
    }
    Ok(())
}
