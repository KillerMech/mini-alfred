//! HTTP server: JSON API + the embedded React app. LAN-facing, password protected.

use crate::app::App;
use crate::planner::{self, PlanOptions};
use crate::schedule::{AnchorInput, BlockInput};
use crate::store::{GoalInput, MetricInput, TaskInput};
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::Cookie;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

type S = State<Arc<App>>;
const COOKIE: &str = "alfred_session";

#[derive(rust_embed::RustEmbed)]
#[folder = "frontend/dist/"]
#[allow_missing = true]
struct Assets;

// ------------------------------------------------------------ errors

pub struct ApiError(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        ApiError(e.into())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let msg = format!("{:#}", self.0);
        let code = if msg.starts_with("no ") { StatusCode::NOT_FOUND } else { StatusCode::BAD_REQUEST };
        (code, Json(json!({"error": msg}))).into_response()
    }
}
type R<T = Value> = Result<Json<T>, ApiError>;

fn ok<T: serde::Serialize>(v: T) -> R {
    Ok(Json(serde_json::to_value(v)?))
}

// ------------------------------------------------------------ auth

fn sessions(app: &App) -> Vec<String> {
    app.store.kv_get("web_sessions").unwrap_or_default()
}

fn authed(app: &App, jar: &CookieJar) -> bool {
    jar.get(COOKIE).is_some_and(|c| sessions(app).iter().any(|s| s == c.value()))
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn require_auth(State(app): S, jar: CookieJar, req: Request, next: Next) -> Response {
    if authed(&app, &jar) {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({"error": "login required"}))).into_response()
    }
}

#[derive(Deserialize)]
struct Login {
    password: String,
}

async fn login(State(app): S, jar: CookieJar, Json(body): Json<Login>) -> Result<(CookieJar, Json<Value>), ApiError> {
    if app.cfg.web.password.is_empty() || !ct_eq(&body.password, &app.cfg.web.password) {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await; // slow down guessing
        return Err(anyhow::anyhow!("wrong password").into());
    }
    let token = crate::config::random_token(24);
    let mut all = sessions(&app);
    all.push(token.clone());
    let keep = all.len().saturating_sub(20);
    app.store.kv_set("web_sessions", &all[keep..].to_vec())?;
    // Behind an HTTPS proxy the cookie must never travel over plain HTTP.
    let secure = if app.cfg.web.public_url.starts_with("https://") { "; Secure" } else { "" };
    let cookie = Cookie::parse(format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}", 180 * 86400))?;
    Ok((jar.add(cookie), Json(json!({"ok": true}))))
}

async fn logout(State(app): S, jar: CookieJar) -> Result<(CookieJar, Json<Value>), ApiError> {
    if let Some(c) = jar.get(COOKIE) {
        let rest: Vec<String> = sessions(&app).into_iter().filter(|s| s != c.value()).collect();
        app.store.kv_set("web_sessions", &rest)?;
    }
    Ok((jar.remove(Cookie::build(COOKIE).path("/")), Json(json!({"ok": true}))))
}

async fn me(State(app): S, jar: CookieJar) -> Json<Value> {
    Json(json!({"authed": authed(&app, &jar), "name": app.cfg.name}))
}

// ------------------------------------------------------------ dashboard

async fn dashboard(State(app): S) -> R {
    let s = &app.store;
    ok(json!({
        "name": app.cfg.name,
        "now": s.now().format("%Y-%m-%d %H:%M").to_string(),
        "agenda": s.agenda(None)?,
        "goals": s.goals("active")?,
        "metrics": s.metrics()?,
        "habits": s.habits()?,
        "lists": s.lists()?,
        "completions": s.completions(28)?,
        "areas": s.areas()?,
        "wins": s.notes(Some("win"), Some(30), 8)?,
        "schedule": s.day_schedule(s.today())?,
    }))
}

async fn status(State(app): S) -> R {
    ok(json!({
        "llm": app.llm.healthy().await,
        "model": app.llm.model(),
        "telegram": app.telegram.enabled(),
        "email": crate::mailer::configured(&app.cfg.email),
        "schedule": {"morning": app.cfg.schedule.morning, "evening": app.cfg.schedule.evening, "checkin": app.cfg.schedule.checkin},
        "planner": {"day_start": app.cfg.planner.day_start, "day_end": app.cfg.planner.day_end, "week_day": app.cfg.planner.week_day,
                    "ping_blocks": app.cfg.planner.ping_blocks},
        "timezone": app.cfg.timezone,
    }))
}

// ------------------------------------------------------------ tasks

#[derive(Deserialize)]
struct TaskQuery {
    status: Option<String>,
    q: Option<String>,
}

async fn tasks_list(State(app): S, Query(q): Query<TaskQuery>) -> R {
    let status = q.status.unwrap_or_else(|| "open".into());
    if status == "done" && q.q.is_none() {
        return ok(app.store.recently_done(100)?);
    }
    ok(app.store.tasks(&status, q.q.as_deref())?)
}
async fn task_create(State(app): S, Json(b): Json<TaskInput>) -> R {
    ok(app.store.add_task(&b)?)
}
async fn task_update(State(app): S, Path(id): Path<i64>, Json(b): Json<TaskInput>) -> R {
    ok(app.store.update_task(id, &b)?)
}
async fn task_complete(State(app): S, Path(id): Path<i64>) -> R {
    let (t, msg) = app.store.complete_task(id)?;
    ok(json!({"task": t, "message": msg}))
}
#[derive(Deserialize)]
struct StatusBody {
    status: String,
}
async fn task_status(State(app): S, Path(id): Path<i64>, Json(b): Json<StatusBody>) -> R {
    if !matches!(b.status.as_str(), "open" | "done" | "dropped") {
        return Err(anyhow::anyhow!("bad status").into());
    }
    ok(app.store.set_task_status(id, &b.status)?)
}
#[derive(Deserialize)]
struct Snooze {
    minutes: Option<i64>,
    until: Option<String>,
}
async fn task_snooze(State(app): S, Path(id): Path<i64>, Json(b): Json<Snooze>) -> R {
    ok(app.store.snooze_task(id, b.minutes, b.until.as_deref())?)
}
async fn task_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_task(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ lists

async fn lists(State(app): S) -> R {
    ok(app.store.lists()?)
}
#[derive(Deserialize)]
struct AddItems {
    list: String,
    items: Vec<String>,
    area: Option<String>,
}
async fn list_add(State(app): S, Json(b): Json<AddItems>) -> R {
    let (name, added) = app.store.add_list_items(&b.list, &b.items, b.area.as_deref())?;
    ok(json!({"list": name, "added": added}))
}
#[derive(Deserialize)]
struct ItemPatch {
    checked: Option<bool>,
    text: Option<String>,
}
async fn item_update(State(app): S, Path(id): Path<i64>, Json(b): Json<ItemPatch>) -> R {
    if let Some(c) = b.checked {
        app.store.set_item(id, c)?;
    }
    if let Some(t) = b.text.filter(|t| !t.trim().is_empty()) {
        app.store.edit_item(id, &t)?;
    }
    ok(json!({"ok": true}))
}
async fn item_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_item(id)?;
    ok(json!({"ok": true}))
}
async fn list_clear(State(app): S, Path(id): Path<i64>) -> R {
    app.store.clear_checked(id)?;
    ok(json!({"ok": true}))
}
async fn list_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_list(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ metrics

async fn metrics(State(app): S) -> R {
    ok(app.store.metrics()?)
}
async fn metric_create(State(app): S, Json(b): Json<MetricInput>) -> R {
    ok(app.store.add_metric(&b)?)
}
async fn metric_update(State(app): S, Path(id): Path<i64>, Json(b): Json<MetricInput>) -> R {
    ok(app.store.update_metric(id, &b)?)
}
async fn metric_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_metric(id)?;
    ok(json!({"ok": true}))
}
#[derive(Deserialize)]
struct Days {
    days: Option<i64>,
}
async fn entries(State(app): S, Path(id): Path<i64>, Query(q): Query<Days>) -> R {
    ok(app.store.metric_entries(id, q.days)?)
}
#[derive(Deserialize)]
struct NewEntry {
    value: f64,
    at: Option<String>,
    note: Option<String>,
}
async fn entry_create(State(app): S, Path(id): Path<i64>, Json(b): Json<NewEntry>) -> R {
    ok(app.store.log_metric(&id.to_string(), b.value, b.at.as_deref(), &b.note.unwrap_or_default(), "")?)
}
async fn entry_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_entry(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ goals, notes, areas

#[derive(Deserialize)]
struct GoalQuery {
    status: Option<String>,
}
async fn goals(State(app): S, Query(q): Query<GoalQuery>) -> R {
    ok(app.store.goals(q.status.as_deref().unwrap_or("active"))?)
}
async fn goal_create(State(app): S, Json(b): Json<GoalInput>) -> R {
    ok(app.store.add_goal(&b)?)
}
async fn goal_update(State(app): S, Path(id): Path<i64>, Json(b): Json<GoalInput>) -> R {
    ok(app.store.update_goal(id, &b)?)
}
async fn goal_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_goal(id)?;
    ok(json!({"ok": true}))
}

#[derive(Deserialize)]
struct NoteQuery {
    kind: Option<String>,
}
async fn notes(State(app): S, Query(q): Query<NoteQuery>) -> R {
    ok(app.store.notes(q.kind.as_deref().filter(|k| !k.is_empty()), None, 200)?)
}
#[derive(Deserialize)]
struct NewNote {
    text: String,
    kind: Option<String>,
    area: Option<String>,
}
async fn note_create(State(app): S, Json(b): Json<NewNote>) -> R {
    ok(app.store.add_note(&b.text, b.kind.as_deref().unwrap_or("note"), b.area.as_deref())?)
}
async fn note_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_note(id)?;
    ok(json!({"ok": true}))
}

async fn areas(State(app): S) -> R {
    ok(app.store.areas()?)
}
#[derive(Deserialize)]
struct AreaBody {
    name: Option<String>,
    icon: Option<String>,
    color: Option<String>,
}
async fn area_create(State(app): S, Json(b): Json<AreaBody>) -> R {
    let name = b.name.filter(|n| !n.trim().is_empty()).ok_or_else(|| anyhow::anyhow!("area needs a name"))?;
    let id = app.store.add_area(&name, b.icon.as_deref().unwrap_or(""), b.color.as_deref().unwrap_or(""))?;
    ok(json!({"id": id}))
}
async fn area_update(State(app): S, Path(id): Path<i64>, Json(b): Json<AreaBody>) -> R {
    app.store.update_area(id, b.name.as_deref(), b.icon.as_deref(), b.color.as_deref())?;
    ok(json!({"ok": true}))
}
async fn area_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_area(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ chat & reports

async fn chat_history(State(app): S) -> R {
    ok(app.store.recent_messages(60, 24 * 7)?)
}
#[derive(Deserialize)]
struct ChatBody {
    text: String,
}
async fn chat_send(State(app): S, Json(b): Json<ChatBody>) -> R {
    // Detached for the same reason as planning: finish the work even if the browser goes away.
    let app2 = app.clone();
    let job = tokio::spawn(async move { app2.agent.handle(b.text.trim(), "web").await });
    ok(job.await.map_err(|e| anyhow::anyhow!("chat task failed: {e}"))??)
}

async fn reports(State(app): S) -> R {
    ok(app.store.reports(60)?)
}
async fn report_view(State(app): S, Path(id): Path<i64>) -> Result<Html<String>, ApiError> {
    Ok(Html(app.store.report_html(id)?))
}
async fn report_preview(State(app): S, Path(kind): Path<String>) -> Result<Html<String>, ApiError> {
    let kind = if kind == "evening" { "evening" } else { "morning" };
    Ok(Html(app.build_report(kind).await?.html))
}
#[derive(Deserialize)]
struct SendBody {
    kind: String,
}
async fn report_send(State(app): S, Json(b): Json<SendBody>) -> R {
    let kind = if b.kind == "evening" { "evening" } else { "morning" };
    ok(json!({"subject": app.send_report(kind).await?}))
}

// ------------------------------------------------------------ schedules

fn date_or_today(app: &App, d: Option<&str>) -> Result<chrono::NaiveDate, ApiError> {
    let iso = crate::store::parse_date(d, app.store.today())?.unwrap_or(app.store.today().to_string());
    Ok(chrono::NaiveDate::parse_from_str(&iso, "%Y-%m-%d")?)
}

#[derive(Deserialize)]
struct RangeQuery {
    start: Option<String>,
    days: Option<i64>,
}
async fn schedule_range(State(app): S, Query(q): Query<RangeQuery>) -> R {
    let start = date_or_today(&app, q.start.as_deref())?;
    let days: Vec<_> = (0..q.days.unwrap_or(7).clamp(1, 31))
        .map(|i| app.store.day_schedule(start + chrono::Duration::days(i)))
        .collect::<anyhow::Result<_>>()?;
    ok(days)
}

#[derive(Deserialize)]
struct PlanBody {
    start_date: Option<String>,
    days: Option<usize>,
    instructions: Option<String>,
    force: Option<bool>,
}
async fn schedule_plan(State(app): S, Json(b): Json<PlanBody>) -> R {
    let start = date_or_today(&app, b.start_date.as_deref())?;
    let opts = PlanOptions { instructions: b.instructions, force: b.force.unwrap_or(true) };
    let days = b.days.unwrap_or(1).clamp(1, 7);
    // Run detached so a dropped connection (phone asleep) doesn't cancel a multi-minute plan midway.
    let app2 = app.clone();
    let job = tokio::spawn(async move { planner::plan_range(&app2.planner(), start, days, &opts).await });
    ok(job.await.map_err(|e| anyhow::anyhow!("planning task failed: {e}"))??)
}
async fn schedule_reset(State(app): S, Path(date): Path<String>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    app.store.reset_day(&d.to_string())?;
    ok(app.store.day_schedule(d)?)
}
async fn schedule_approve(State(app): S, Path(date): Path<String>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    app.store.approve_day(&d.to_string())?;
    ok(app.store.day_schedule(d)?)
}

async fn block_create(State(app): S, Json(b): Json<BlockInput>) -> R {
    ok(app.store.add_block(&b)?)
}
async fn block_update(State(app): S, Path(id): Path<i64>, Json(b): Json<BlockInput>) -> R {
    ok(app.store.update_block(id, &b)?)
}
async fn block_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_block(id)?;
    ok(json!({"ok": true}))
}
async fn block_status(State(app): S, Path(id): Path<i64>, Json(b): Json<StatusBody>) -> R {
    let (block, message) = app.store.set_block_status(id, &b.status)?;
    ok(json!({"block": block, "message": message}))
}

async fn anchors(State(app): S) -> R {
    ok(app.store.anchors()?)
}
async fn anchor_create(State(app): S, Json(b): Json<AnchorInput>) -> R {
    ok(app.store.add_anchor(&b)?)
}
async fn anchor_update(State(app): S, Path(id): Path<i64>, Json(b): Json<AnchorInput>) -> R {
    ok(app.store.update_anchor(id, &b)?)
}
async fn anchor_delete(State(app): S, Path(id): Path<i64>) -> R {
    app.store.delete_anchor(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ day exceptions for commitments

#[derive(Deserialize)]
struct SkipBody {
    date: String,
}
async fn anchor_skip(State(app): S, Path(id): Path<i64>, Json(b): Json<SkipBody>) -> R {
    let d = date_or_today(&app, Some(&b.date))?;
    ok(app.store.skip_anchor(id, &d.to_string())?)
}
async fn anchor_unskip(State(app): S, Path((id, date)): Path<(i64, String)>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    ok(app.store.unskip_anchor(id, &d.to_string())?)
}

// ------------------------------------------------------------ end-of-day check-in

async fn checkin_items(State(app): S) -> R {
    let s = &app.store;
    ok(json!({"date": s.today().to_string(), "time": app.cfg.schedule.checkin, "items": s.checkin_items(s.today())?,
              "done_today": s.agenda(None)?.done_today}))
}
#[derive(Deserialize)]
struct CheckinBody {
    /// done | tomorrow | week | cancel | date
    action: String,
    date: Option<String>,
}
async fn checkin_act(State(app): S, Path(id): Path<i64>, Json(b): Json<CheckinBody>) -> R {
    let s = &app.store;
    let (task, message) = match b.action.as_str() {
        "done" => s.complete_task(id)?,
        "tomorrow" => s.push_task(id, s.today() + chrono::Duration::days(1))?,
        "week" => s.push_task(id, s.today() + chrono::Duration::days(7))?,
        "date" => {
            let d = date_or_today(&app, b.date.as_deref())?;
            s.push_task(id, d)?
        }
        "cancel" => s.cancel_task(id)?,
        "back" => s.back_to_list(id)?,
        other => return Err(anyhow::anyhow!("unknown action {other:?}").into()),
    };
    ok(json!({"task": task, "message": message}))
}

// ------------------------------------------------------------ static frontend

async fn static_handler(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(f) = Assets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        return ([(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, cache.to_string())], f.data).into_response();
    }
    match Assets::get("index.html") {
        Some(f) => ([(header::CONTENT_TYPE, "text/html".to_string()), (header::CACHE_CONTROL, "no-cache".to_string())], f.data).into_response(),
        None => (StatusCode::NOT_FOUND, "Frontend not built. Run: cd frontend && npm install && npm run build").into_response(),
    }
}

async fn api_not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({"error": "no such API route"}))).into_response()
}

pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/dashboard", get(dashboard))
        .route("/status", get(status))
        .route("/tasks", get(tasks_list).post(task_create))
        .route("/tasks/{id}", patch(task_update).delete(task_delete))
        .route("/tasks/{id}/complete", post(task_complete))
        .route("/tasks/{id}/status", post(task_status))
        .route("/tasks/{id}/snooze", post(task_snooze))
        .route("/lists", get(lists).post(list_add))
        .route("/lists/{id}", axum::routing::delete(list_delete))
        .route("/lists/{id}/clear", post(list_clear))
        .route("/items/{id}", patch(item_update).delete(item_delete))
        .route("/metrics", get(metrics).post(metric_create))
        .route("/metrics/{id}", patch(metric_update).delete(metric_delete))
        .route("/metrics/{id}/entries", get(entries).post(entry_create))
        .route("/entries/{id}", axum::routing::delete(entry_delete))
        .route("/goals", get(goals).post(goal_create))
        .route("/goals/{id}", patch(goal_update).delete(goal_delete))
        .route("/notes", get(notes).post(note_create))
        .route("/notes/{id}", axum::routing::delete(note_delete))
        .route("/areas", get(areas).post(area_create))
        .route("/areas/{id}", patch(area_update).delete(area_delete))
        .route("/chat", get(chat_history).post(chat_send))
        .route("/schedule", get(schedule_range))
        .route("/schedule/plan", post(schedule_plan))
        .route("/schedule/{date}/approve", post(schedule_approve))
        .route("/schedule/{date}", axum::routing::delete(schedule_reset))
        .route("/blocks", post(block_create))
        .route("/blocks/{id}", patch(block_update).delete(block_delete))
        .route("/blocks/{id}/status", post(block_status))
        .route("/anchors", get(anchors).post(anchor_create))
        .route("/anchors/{id}", patch(anchor_update).delete(anchor_delete))
        .route("/anchors/{id}/skip", post(anchor_skip))
        .route("/anchors/{id}/skip/{date}", axum::routing::delete(anchor_unskip))
        .route("/checkin", get(checkin_items))
        .route("/checkin/{id}", post(checkin_act))
        .route("/reports", get(reports))
        .route("/reports/send", post(report_send))
        .route("/reports/preview/{kind}", get(report_preview))
        .route("/reports/{id}", get(report_view))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_auth));
    let public = Router::new().route("/login", post(login)).route("/logout", post(logout)).route("/me", get(me));
    Router::new()
        .nest("/api", api.merge(public).fallback(api_not_found))
        .fallback(static_handler)
        .with_state(app)
}
