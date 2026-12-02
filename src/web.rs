//! HTTP server: JSON API + the embedded React app. LAN-facing, password protected.

use crate::app::{App, Household};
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

type H = State<Arc<Household>>;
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

fn session_uid(hh: &Household, jar: &CookieJar) -> Option<i64> {
    jar.get(COOKIE).and_then(|c| hh.dir.session_user(c.value()))
}

/// The logged-in person's Alfred. Every authenticated handler takes this, so each one only ever
/// sees its own person's database.
pub struct Me(pub Arc<App>);

impl axum::extract::FromRequestParts<Arc<Household>> for Me {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, hh: &Arc<Household>) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        match session_uid(hh, &jar).and_then(|uid| hh.app(uid).ok()) {
            Some(app) => Ok(Me(app)),
            None => Err((StatusCode::UNAUTHORIZED, Json(json!({"error": "login required"}))).into_response()),
        }
    }
}

async fn require_auth(State(hh): H, jar: CookieJar, req: Request, next: Next) -> Response {
    if session_uid(&hh, &jar).is_some() {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({"error": "login required"}))).into_response()
    }
}

#[derive(Deserialize)]
struct Login {
    username: Option<String>,
    password: String,
}

async fn login(State(hh): H, jar: CookieJar, Json(body): Json<Login>) -> Result<(CookieJar, Json<Value>), ApiError> {
    // With a username, check that person; without one (older login page), try each member.
    let candidates = match body.username.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => hh.dir.user_by_username(u)?.into_iter().collect::<Vec<_>>(),
        None => hh.dir.users()?,
    };
    let Some(user) = candidates.into_iter().find(|u| hh.dir.verify_password(u.id, &body.password)) else {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await; // slow down guessing
        return Err(anyhow::anyhow!("wrong username or password").into());
    };
    let token = hh.dir.create_session(user.id)?;
    // Behind an HTTPS proxy the cookie must never travel over plain HTTP.
    let secure = if hh.base.web.public_url.starts_with("https://") { "; Secure" } else { "" };
    let cookie = Cookie::parse(format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}", 180 * 86400))?;
    Ok((jar.add(cookie), Json(json!({"ok": true, "name": user.name}))))
}

async fn logout(State(hh): H, jar: CookieJar) -> Result<(CookieJar, Json<Value>), ApiError> {
    if let Some(c) = jar.get(COOKIE) {
        hh.dir.end_session(c.value())?;
    }
    Ok((jar.remove(Cookie::build(COOKIE).path("/")), Json(json!({"ok": true}))))
}

async fn me(State(hh): H, jar: CookieJar) -> Json<Value> {
    match session_uid(&hh, &jar).and_then(|u| hh.dir.user(u).ok()) {
        Some(u) => Json(json!({"authed": true, "id": u.id, "name": u.name, "username": u.username, "address": u.address})),
        None => Json(json!({"authed": false})),
    }
}

// ------------------------------------------------------------ household: profile, settings, sharing

async fn household(Me(app): Me) -> R {
    let d = &app.dir;
    let me = d.user(app.user.id)?;
    let others: Vec<_> = d.members()?.into_iter().filter(|m| m.id != me.id).collect();
    // My lists, each with who can see it.
    let from_me = d.shares_from(me.id)?;
    let my_lists: Vec<Value> = app.store.lists()?.into_iter().map(|l| json!({
        "id": l.id, "name": l.name,
        "shared_with": from_me.iter().filter(|s| s.kind == "list" && s.ref_ == l.id.to_string()).map(|s| s.grantee_id).collect::<Vec<_>>(),
    })).collect();
    let to_me = d.shares_to(me.id)?;
    ok(json!({
        "me": {"id": me.id, "username": me.username, "name": me.name, "address": me.address, "email": me.email,
               "telegram_linked": me.telegram_chat_id.is_some(), "settings": me.settings},
        "members": others,
        "my_lists": my_lists,
        "calendar_shared_with": from_me.iter().filter(|s| s.kind == "calendar").map(|s| s.grantee_id).collect::<Vec<_>>(),
        "calendars_shared_with_me": to_me.iter().filter(|s| s.kind == "calendar")
            .filter_map(|s| d.user(s.owner_id).ok().map(|u| json!({"id": u.id, "name": u.name}))).collect::<Vec<_>>(),
    }))
}

#[derive(Deserialize)]
struct ProfileBody {
    name: Option<String>,
    address: Option<String>,
    email: Option<String>,
}
async fn profile_update(State(hh): H, Me(app): Me, Json(b): Json<ProfileBody>) -> R {
    let u = hh.dir.update_profile(app.user.id, b.name.as_deref(), b.address.as_deref(), b.email.as_deref())?;
    hh.refresh(u.id);
    ok(json!({"name": u.name, "address": u.address, "email": u.email}))
}

async fn settings_update(State(hh): H, Me(app): Me, Json(b): Json<crate::household::Settings>) -> R {
    // The day's window must be real times; a briefing or check-in may be left empty to switch it off.
    let valid = |t: &str| chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok();
    for t in [&b.planner.day_start, &b.planner.day_end] {
        if !valid(t) {
            return Err(anyhow::anyhow!("times look like 06:30 (got {t:?})").into());
        }
    }
    for t in [&b.schedule.morning, &b.schedule.evening, &b.schedule.checkin] {
        if !t.is_empty() && !valid(t) {
            return Err(anyhow::anyhow!("times look like 06:30, or leave it empty to switch it off (got {t:?})").into());
        }
    }
    hh.dir.set_settings(app.user.id, &b)?;
    hh.refresh(app.user.id);
    ok(b)
}

#[derive(Deserialize)]
struct PasswordBody {
    current: String,
    new: String,
}
async fn password_change(State(hh): H, Me(app): Me, Json(b): Json<PasswordBody>) -> R {
    if !hh.dir.verify_password(app.user.id, &b.current) {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        return Err(anyhow::anyhow!("current password is wrong").into());
    }
    hh.dir.set_password(app.user.id, &b.new)?;
    ok(json!({"ok": true}))
}

/// A one-time code to send the bot (`/link 123456`) from the Telegram account to link.
async fn telegram_code(State(hh): H, Me(app): Me) -> R {
    let n = u32::from_str_radix(&crate::config::random_token(3), 16).unwrap_or(0) % 900_000 + 100_000;
    let expires = chrono::Utc::now().timestamp() + 15 * 60;
    hh.dir.kv_set(&format!("link:{n}"), &(app.user.id, expires))?;
    ok(json!({"code": n.to_string(), "expires_in_minutes": 15}))
}
async fn telegram_unlink(State(hh): H, Me(app): Me) -> R {
    hh.dir.link_telegram(app.user.id, None)?;
    hh.refresh(app.user.id);
    ok(json!({"ok": true}))
}

#[derive(Deserialize)]
struct ShareBody {
    grantee: i64,
    kind: String,
    #[serde(rename = "ref", default)]
    ref_: Option<i64>,
    on: bool,
}
async fn share_set(Me(app): Me, Json(b): Json<ShareBody>) -> R {
    let r = match b.kind.as_str() {
        "list" => {
            let id = b.ref_.ok_or_else(|| anyhow::anyhow!("which list?"))?;
            if !app.store.lists()?.iter().any(|l| l.id == id) {
                return Err(anyhow::anyhow!("no such list").into());
            }
            id.to_string()
        }
        _ => String::new(),
    };
    app.dir.set_share(app.user.id, b.grantee, &b.kind, &r, b.on)?;
    ok(json!({"ok": true}))
}

async fn suggestions(Me(app): Me) -> R {
    let (incoming, outgoing) = app.dir.suggestions_for(app.user.id)?;
    ok(json!({"incoming": incoming, "outgoing": outgoing}))
}
#[derive(Deserialize)]
struct AnswerBody {
    accept: bool,
}
async fn suggestion_answer(State(hh): H, Me(app): Me, Path(id): Path<i64>, Json(b): Json<AnswerBody>) -> R {
    let message = crate::household::answer(&hh.dir, &hh.base.telegram, app.user.id, id, b.accept).await?;
    ok(json!({"message": message}))
}

// ------------------------------------------------------------ dashboard

async fn dashboard(Me(app): Me) -> R {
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

async fn status(Me(app): Me) -> R {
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

async fn tasks_list(Me(app): Me, Query(q): Query<TaskQuery>) -> R {
    let status = q.status.unwrap_or_else(|| "open".into());
    if status == "done" && q.q.is_none() {
        return ok(app.store.recently_done(100)?);
    }
    ok(app.store.tasks(&status, q.q.as_deref())?)
}
async fn task_create(Me(app): Me, Json(b): Json<TaskInput>) -> R {
    ok(app.store.add_task(&b)?)
}
async fn task_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<TaskInput>) -> R {
    ok(app.store.update_task(id, &b)?)
}
async fn task_complete(Me(app): Me, Path(id): Path<i64>) -> R {
    let (t, msg) = app.store.complete_task(id)?;
    ok(json!({"task": t, "message": msg}))
}
#[derive(Deserialize)]
struct StatusBody {
    status: String,
}
async fn task_status(Me(app): Me, Path(id): Path<i64>, Json(b): Json<StatusBody>) -> R {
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
async fn task_snooze(Me(app): Me, Path(id): Path<i64>, Json(b): Json<Snooze>) -> R {
    ok(app.store.snooze_task(id, b.minutes, b.until.as_deref())?)
}
async fn task_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_task(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ lists (own, and shared by others)

#[derive(Deserialize)]
struct OwnerQuery {
    owner: Option<i64>,
}

/// The store a list operation should use: the person's own, or another member's when that list is
/// shared with them. `list_id` None means "any list of the owner's" (checked per item instead).
fn list_store(app: &App, owner: Option<i64>, list_id: i64) -> Result<Arc<crate::store::Store>, ApiError> {
    match owner.filter(|o| *o != app.user.id) {
        None => Ok(app.store.clone()),
        Some(o) if app.dir.can_use_list(o, list_id, app.user.id) => Ok(app.dir.store_of(o)?),
        Some(_) => Err(anyhow::anyhow!("no such list (or it isn't shared with you)").into()),
    }
}

fn item_store(app: &App, owner: Option<i64>, item_id: i64) -> Result<Arc<crate::store::Store>, ApiError> {
    match owner.filter(|o| *o != app.user.id) {
        None => Ok(app.store.clone()),
        Some(o) => {
            let store = app.dir.store_of(o)?;
            let list = store.item_list_id(item_id)?;
            list_store(app, Some(o), list)
        }
    }
}

async fn lists(Me(app): Me) -> R {
    let me = app.user.id;
    let from_me = app.dir.shares_from(me)?;
    let mut out: Vec<Value> = vec![];
    for l in app.store.lists()? {
        let mut v = serde_json::to_value(&l)?;
        v["owner_id"] = json!(me);
        v["owner_name"] = json!(app.user.name);
        v["mine"] = json!(true);
        v["shared_with"] = json!(from_me.iter().filter(|s| s.kind == "list" && s.ref_ == l.id.to_string()).map(|s| s.grantee_id).collect::<Vec<_>>());
        out.push(v);
    }
    for sh in app.dir.shares_to(me)?.into_iter().filter(|s| s.kind == "list") {
        let Ok(id) = sh.ref_.parse::<i64>() else { continue };
        let owner = app.dir.user(sh.owner_id)?;
        if let Some(l) = app.dir.store_of(owner.id)?.lists()?.into_iter().find(|l| l.id == id) {
            let mut v = serde_json::to_value(&l)?;
            v["owner_id"] = json!(owner.id);
            v["owner_name"] = json!(owner.name);
            v["mine"] = json!(false);
            v["shared_with"] = json!([]);
            out.push(v);
        }
    }
    ok(out)
}
#[derive(Deserialize)]
struct AddItems {
    list: String,
    items: Vec<String>,
    area: Option<String>,
    owner: Option<i64>,
}
async fn list_add(Me(app): Me, Json(b): Json<AddItems>) -> R {
    let store = match b.owner.filter(|o| *o != app.user.id) {
        None => app.store.clone(),
        Some(o) => {
            let id = app.dir.store_of(o)?.list_id(&b.list, false, None)?;
            list_store(&app, Some(o), id)?
        }
    };
    let (name, added) = store.add_list_items(&b.list, &b.items, b.area.as_deref())?;
    ok(json!({"list": name, "added": added}))
}
#[derive(Deserialize)]
struct ItemPatch {
    checked: Option<bool>,
    text: Option<String>,
}
async fn item_update(Me(app): Me, Path(id): Path<i64>, Query(q): Query<OwnerQuery>, Json(b): Json<ItemPatch>) -> R {
    let store = item_store(&app, q.owner, id)?;
    if let Some(c) = b.checked {
        store.set_item(id, c)?;
    }
    if let Some(t) = b.text.filter(|t| !t.trim().is_empty()) {
        store.edit_item(id, &t)?;
    }
    ok(json!({"ok": true}))
}
async fn item_delete(Me(app): Me, Path(id): Path<i64>, Query(q): Query<OwnerQuery>) -> R {
    item_store(&app, q.owner, id)?.delete_item(id)?;
    ok(json!({"ok": true}))
}
async fn list_clear(Me(app): Me, Path(id): Path<i64>, Query(q): Query<OwnerQuery>) -> R {
    list_store(&app, q.owner, id)?.clear_checked(id)?;
    ok(json!({"ok": true}))
}
async fn list_delete(Me(app): Me, Path(id): Path<i64>, Query(q): Query<OwnerQuery>) -> R {
    // Only the owner can delete a list; ids repeat across members' databases, so refuse any other owner.
    if q.owner.is_some_and(|o| o != app.user.id) {
        return Err(anyhow::anyhow!("only its owner can delete a shared list").into());
    }
    app.store.delete_list(id)?;
    app.dir.drop_list_shares(app.user.id, id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ metrics

async fn metrics(Me(app): Me) -> R {
    ok(app.store.metrics()?)
}
async fn metric_create(Me(app): Me, Json(b): Json<MetricInput>) -> R {
    ok(app.store.add_metric(&b)?)
}
async fn metric_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<MetricInput>) -> R {
    ok(app.store.update_metric(id, &b)?)
}
async fn metric_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_metric(id)?;
    ok(json!({"ok": true}))
}
#[derive(Deserialize)]
struct Days {
    days: Option<i64>,
}
async fn entries(Me(app): Me, Path(id): Path<i64>, Query(q): Query<Days>) -> R {
    ok(app.store.metric_entries(id, q.days)?)
}
#[derive(Deserialize)]
struct NewEntry {
    value: f64,
    at: Option<String>,
    note: Option<String>,
}
async fn entry_create(Me(app): Me, Path(id): Path<i64>, Json(b): Json<NewEntry>) -> R {
    ok(app.store.log_metric(&id.to_string(), b.value, b.at.as_deref(), &b.note.unwrap_or_default(), "")?)
}
async fn entry_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_entry(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ goals, notes, areas

#[derive(Deserialize)]
struct GoalQuery {
    status: Option<String>,
}
async fn goals(Me(app): Me, Query(q): Query<GoalQuery>) -> R {
    ok(app.store.goals(q.status.as_deref().unwrap_or("active"))?)
}
async fn goal_create(Me(app): Me, Json(b): Json<GoalInput>) -> R {
    ok(app.store.add_goal(&b)?)
}
async fn goal_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<GoalInput>) -> R {
    ok(app.store.update_goal(id, &b)?)
}
async fn goal_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_goal(id)?;
    ok(json!({"ok": true}))
}

#[derive(Deserialize)]
struct NoteQuery {
    kind: Option<String>,
}
async fn notes(Me(app): Me, Query(q): Query<NoteQuery>) -> R {
    ok(app.store.notes(q.kind.as_deref().filter(|k| !k.is_empty()), None, 200)?)
}
#[derive(Deserialize)]
struct NewNote {
    text: String,
    kind: Option<String>,
    area: Option<String>,
}
async fn note_create(Me(app): Me, Json(b): Json<NewNote>) -> R {
    ok(app.store.add_note(&b.text, b.kind.as_deref().unwrap_or("note"), b.area.as_deref())?)
}
async fn note_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_note(id)?;
    ok(json!({"ok": true}))
}

async fn areas(Me(app): Me) -> R {
    ok(app.store.areas()?)
}
#[derive(Deserialize)]
struct AreaBody {
    name: Option<String>,
    icon: Option<String>,
    color: Option<String>,
}
async fn area_create(Me(app): Me, Json(b): Json<AreaBody>) -> R {
    let name = b.name.filter(|n| !n.trim().is_empty()).ok_or_else(|| anyhow::anyhow!("area needs a name"))?;
    let id = app.store.add_area(&name, b.icon.as_deref().unwrap_or(""), b.color.as_deref().unwrap_or(""))?;
    ok(json!({"id": id}))
}
async fn area_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<AreaBody>) -> R {
    app.store.update_area(id, b.name.as_deref(), b.icon.as_deref(), b.color.as_deref())?;
    ok(json!({"ok": true}))
}
async fn area_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_area(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ chat & reports

async fn chat_history(Me(app): Me) -> R {
    ok(app.store.recent_messages(60, 24 * 7)?)
}
#[derive(Deserialize)]
struct ChatBody {
    text: String,
}
async fn chat_send(Me(app): Me, Json(b): Json<ChatBody>) -> R {
    // Detached for the same reason as planning: finish the work even if the browser goes away.
    let app2 = app.clone();
    let job = tokio::spawn(async move { app2.agent.handle(b.text.trim(), "web").await });
    ok(job.await.map_err(|e| anyhow::anyhow!("chat task failed: {e}"))??)
}

async fn reports(Me(app): Me) -> R {
    ok(app.store.reports(60)?)
}
async fn report_view(Me(app): Me, Path(id): Path<i64>) -> Result<Html<String>, ApiError> {
    Ok(Html(app.store.report_html(id)?))
}
async fn report_preview(Me(app): Me, Path(kind): Path<String>) -> Result<Html<String>, ApiError> {
    let kind = if kind == "evening" { "evening" } else { "morning" };
    Ok(Html(app.build_report(kind).await?.html))
}
#[derive(Deserialize)]
struct SendBody {
    kind: String,
}
async fn report_send(Me(app): Me, Json(b): Json<SendBody>) -> R {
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
    /// Another member's calendar, if they share it (read-only).
    of: Option<i64>,
}
async fn schedule_range(Me(app): Me, Query(q): Query<RangeQuery>) -> R {
    let start = date_or_today(&app, q.start.as_deref())?;
    let store = match q.of.filter(|o| *o != app.user.id) {
        None => app.store.clone(),
        Some(o) if app.dir.can_see_calendar(o, app.user.id) => app.dir.store_of(o)?,
        Some(_) => return Err(anyhow::anyhow!("that calendar isn't shared with you").into()),
    };
    let shared = q.of.is_some_and(|o| o != app.user.id);
    let mut days: Vec<_> = (0..q.days.unwrap_or(7).clamp(1, 31))
        .map(|i| store.day_schedule(start + chrono::Duration::days(i)))
        .collect::<anyhow::Result<_>>()?;
    // Someone else's calendar on a day not yet planned: show their fixed commitments, since the
    // viewer's page can't draw them from its own.
    if shared {
        for d in days.iter_mut().filter(|d| d.blocks.is_empty()) {
            let date = chrono::NaiveDate::parse_from_str(&d.date, "%Y-%m-%d")?;
            d.blocks = store.anchors_for(date)?.into_iter().map(|a| crate::schedule::Block {
                id: -a.id, date: d.date.clone(), start: a.start, end: a.end, title: a.title, kind: "anchor".into(),
                task_id: None, anchor_id: Some(a.id), notes: String::new(), status: "planned".into(), pinged: false,
                area: a.area, area_icon: a.area_icon, area_color: a.area_color,
            }).collect();
        }
    }
    ok(days)
}

#[derive(Deserialize)]
struct PlanBody {
    start_date: Option<String>,
    days: Option<usize>,
    instructions: Option<String>,
    force: Option<bool>,
}
async fn schedule_plan(Me(app): Me, Json(b): Json<PlanBody>) -> R {
    let start = date_or_today(&app, b.start_date.as_deref())?;
    let opts = PlanOptions { instructions: b.instructions, force: b.force.unwrap_or(true) };
    let days = b.days.unwrap_or(1).clamp(1, 7);
    // Run detached so a dropped connection (phone asleep) doesn't cancel a multi-minute plan midway.
    let app2 = app.clone();
    let job = tokio::spawn(async move { planner::plan_range(&app2.planner(), start, days, &opts).await });
    ok(job.await.map_err(|e| anyhow::anyhow!("planning task failed: {e}"))??)
}
async fn schedule_reset(Me(app): Me, Path(date): Path<String>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    app.store.reset_day(&d.to_string())?;
    ok(app.store.day_schedule(d)?)
}
async fn schedule_approve(Me(app): Me, Path(date): Path<String>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    app.store.approve_day(&d.to_string())?;
    ok(app.store.day_schedule(d)?)
}

async fn block_create(Me(app): Me, Json(b): Json<BlockInput>) -> R {
    ok(app.store.add_block(&b)?)
}
async fn block_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<BlockInput>) -> R {
    ok(app.store.update_block(id, &b)?)
}
async fn block_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_block(id)?;
    ok(json!({"ok": true}))
}
async fn block_status(Me(app): Me, Path(id): Path<i64>, Json(b): Json<StatusBody>) -> R {
    let (block, message) = app.store.set_block_status(id, &b.status)?;
    ok(json!({"block": block, "message": message}))
}

async fn anchors(Me(app): Me) -> R {
    ok(app.store.anchors()?)
}
async fn anchor_create(Me(app): Me, Json(b): Json<AnchorInput>) -> R {
    ok(app.store.add_anchor(&b)?)
}
async fn anchor_update(Me(app): Me, Path(id): Path<i64>, Json(b): Json<AnchorInput>) -> R {
    ok(app.store.update_anchor(id, &b)?)
}
async fn anchor_delete(Me(app): Me, Path(id): Path<i64>) -> R {
    app.store.delete_anchor(id)?;
    ok(json!({"ok": true}))
}

// ------------------------------------------------------------ day exceptions for commitments

#[derive(Deserialize)]
struct SkipBody {
    date: String,
}
async fn anchor_skip(Me(app): Me, Path(id): Path<i64>, Json(b): Json<SkipBody>) -> R {
    let d = date_or_today(&app, Some(&b.date))?;
    ok(app.store.skip_anchor(id, &d.to_string())?)
}
async fn anchor_unskip(Me(app): Me, Path((id, date)): Path<(i64, String)>) -> R {
    let d = date_or_today(&app, Some(&date))?;
    ok(app.store.unskip_anchor(id, &d.to_string())?)
}

// ------------------------------------------------------------ end-of-day check-in

async fn checkin_items(Me(app): Me) -> R {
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
async fn checkin_act(Me(app): Me, Path(id): Path<i64>, Json(b): Json<CheckinBody>) -> R {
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

pub fn router(app: Arc<Household>) -> Router {
    let api = Router::new()
        .route("/household", get(household))
        .route("/me/profile", patch(profile_update))
        .route("/me/settings", axum::routing::put(settings_update))
        .route("/me/password", post(password_change))
        .route("/me/telegram", post(telegram_code).delete(telegram_unlink))
        .route("/shares", post(share_set))
        .route("/suggestions", get(suggestions))
        .route("/suggestions/{id}", post(suggestion_answer))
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
