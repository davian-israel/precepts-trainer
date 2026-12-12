//! HTTP adapter: axum routes that call the study service and render views.

pub mod views;

use crate::application::study::{Mode, NextStep, StudyService};
use crate::domain::card::{CardId, Grade};
use axum::{
    extract::{Form, Path, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use maud::Markup;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub study: Arc<StudyService>,
    /// sha256 of the passcode, when one is configured
    pub pass_hash: Option<String>,
}

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/", get(dashboard))
        .route("/session", get(session))
        .route("/session/next", get(session_next))
        .route("/session/answer", post(session_answer))
        .route("/session/grade", post(session_grade))
        .route("/learn/{precept}", get(learn))
        .route("/learn/{precept}/done", post(learn_done))
        .route("/unlock-next", post(unlock_next))
        .route("/precepts", get(precepts))
        .route("/decks", get(decks))
        .route("/decks/{deck}", post(select_deck))
        .route("/voice/decks", get(voice_decks))
        .route("/settings", get(settings))
        .route("/reset", post(reset))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_passcode));
    Router::new()
        .merge(protected)
        .route("/login", get(login_form).post(login))
        .route("/static/{file}", get(static_file))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(state)
}

// ---------- errors ----------

struct AppError(String);
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing_like(&self.0);
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Something went wrong: {}", self.0)).into_response()
    }
}
impl From<String> for AppError {
    fn from(s: String) -> Self {
        AppError(s)
    }
}
fn tracing_like(msg: &str) {
    eprintln!("[error] {msg}");
}
type Html = Result<Markup, AppError>;

// ---------- auth ----------

fn hash(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"precepts-trainer:");
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn passcode_hash(passcode: &str) -> String {
    hash(passcode)
}

async fn require_passcode(State(st): State<AppState>, headers: HeaderMap, req: Request, next: Next) -> Response {
    let Some(expected) = &st.pass_hash else { return next.run(req).await };
    let ok = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .any(|c| c.trim() == format!("pt_auth={expected}"));
    if ok {
        next.run(req).await
    } else if headers.contains_key("hx-request") {
        let mut r = StatusCode::UNAUTHORIZED.into_response();
        r.headers_mut().insert("HX-Redirect", "/login".parse().unwrap());
        r
    } else {
        Redirect::to("/login").into_response()
    }
}

async fn login_form() -> Markup {
    views::login_page(false)
}

#[derive(Deserialize)]
struct LoginForm {
    passcode: String,
}
async fn login(State(st): State<AppState>, Form(f): Form<LoginForm>) -> Response {
    match &st.pass_hash {
        Some(h) if *h == hash(&f.passcode) => {
            let cookie = format!("pt_auth={h}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax; Secure");
            ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response()
        }
        Some(_) => views::login_page(true).into_response(),
        None => Redirect::to("/").into_response(),
    }
}

// ---------- pages ----------

async fn dashboard(State(st): State<AppState>) -> Html {
    let deck = st.study.current_deck();
    let d = st.study.dashboard(deck)?;
    Ok(views::page("Today", deck, "home", views::dashboard(&d)))
}

async fn decks(State(st): State<AppState>) -> Html {
    let current = st.study.current_deck();
    let mut rows = Vec::new();
    for d in &st.study.catalog.decks {
        let started = st.study.plan_started(d)?.map(|s| s.format("%e %b %Y").to_string());
        rows.push((d, st.study.summary(d)?, started));
    }
    Ok(views::page("Study sets", current, "decks", views::decks_page(&rows, current)))
}

/// Deck names and spoken aliases for the voice controller.
async fn voice_decks(State(st): State<AppState>) -> Response {
    let list: Vec<serde_json::Value> = st
        .study
        .catalog
        .decks
        .iter()
        .map(|d| serde_json::json!({ "id": d.id, "name": d.name, "spoken": d.spoken }))
        .collect();
    ([(header::CONTENT_TYPE, "application/json")], serde_json::Value::Array(list).to_string()).into_response()
}

async fn select_deck(State(st): State<AppState>, Path(id): Path<String>) -> Result<Response, AppError> {
    Ok(match st.study.select_deck(&id)? {
        Some(_) => Redirect::to("/").into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

#[derive(Deserialize, Default)]
struct ModeQuery {
    mode: Option<String>,
    after: Option<String>,
}

async fn session(State(st): State<AppState>, Query(q): Query<ModeQuery>) -> Html {
    let mode = Mode::parse(q.mode.as_deref().unwrap_or("review"));
    let minutes = st.study.minutes_today()?;
    let deck = st.study.current_deck();
    Ok(views::page("Session", deck, "session", views::session_shell(deck, mode, minutes)))
}

fn next_fragment(st: &AppState, mode: Mode, after: Option<&str>) -> Html {
    let minutes = st.study.minutes_today()?;
    let deck = st.study.current_deck();
    let body = match st.study.next(deck, mode, after)? {
        NextStep::Ask(id) => {
            let q = st.study.question(id).ok_or_else(|| "unknown card".to_string())?;
            let due = st.study.due_now(deck)?;
            views::question(&q, mode, due)
        }
        NextStep::Learn(p) => views::learn_prompt(deck, &deck.corpus.precepts[p]),
        NextStep::Done { more_to_unlock } => views::done(minutes, more_to_unlock, mode),
    };
    Ok(maud::html! { (body) (views::minutes_badge(minutes, true)) })
}

async fn session_next(State(st): State<AppState>, Query(q): Query<ModeQuery>) -> Html {
    let mode = Mode::parse(q.mode.as_deref().unwrap_or("review"));
    next_fragment(&st, mode, q.after.as_deref())
}

#[derive(Deserialize)]
struct AnswerForm {
    card: String,
    mode: String,
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    elapsed_ms: i64,
    skip: Option<String>,
}

async fn session_answer(State(st): State<AppState>, Form(f): Form<AnswerForm>) -> Html {
    let id = CardId::decode(&f.card).ok_or_else(|| "bad card".to_string())?;
    let mode = Mode::parse(&f.mode);
    let q = st.study.question(id).ok_or_else(|| "unknown card".to_string())?;
    let transcript = if f.skip.is_some() { String::new() } else { f.transcript.trim().to_string() };
    let a = st.study.assess(id, &transcript).ok_or_else(|| "cannot assess".to_string())?;
    Ok(views::feedback(&q, &a, mode, &transcript, f.elapsed_ms))
}

#[derive(Deserialize)]
struct GradeForm {
    card: String,
    mode: String,
    grade: String,
    score: f64,
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    elapsed_ms: i64,
    #[serde(default)]
    extra_ms: i64,
}

async fn session_grade(State(st): State<AppState>, Form(f): Form<GradeForm>) -> Html {
    let id = CardId::decode(&f.card).ok_or_else(|| "bad card".to_string())?;
    let mode = Mode::parse(&f.mode);
    let grade = Grade::from_code(&f.grade).ok_or_else(|| "bad grade".to_string())?;
    st.study.grade(id, mode, grade, f.score.clamp(0.0, 1.0), &f.transcript, f.elapsed_ms, f.extra_ms)?;
    next_fragment(&st, mode, Some(&f.card))
}

async fn learn(State(st): State<AppState>, Path(p): Path<usize>) -> Result<Response, AppError> {
    let deck = st.study.current_deck();
    let Some(pr) = deck.corpus.precepts.get(p) else { return Ok(StatusCode::NOT_FOUND.into_response()) };
    Ok(views::page(&pr.title_case(), deck, "learn", views::learn_page(deck, pr)).into_response())
}

#[derive(Deserialize)]
struct ElapsedForm {
    #[serde(default)]
    elapsed_ms: i64,
}

async fn learn_done(State(st): State<AppState>, Path(p): Path<usize>, Form(f): Form<ElapsedForm>) -> Result<Response, AppError> {
    let deck = st.study.current_deck();
    if p >= deck.corpus.precepts.len() || deck.corpus.precepts[p].references.is_empty() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    st.study.learn_done(deck, p, f.elapsed_ms)?;
    Ok(Redirect::to("/session").into_response())
}

async fn unlock_next(State(st): State<AppState>) -> Result<Response, AppError> {
    Ok(match st.study.unlock_next_early(st.study.current_deck())? {
        Some(p) => Redirect::to(&format!("/learn/{p}")).into_response(),
        None => Redirect::to("/").into_response(),
    })
}

async fn precepts(State(st): State<AppState>) -> Html {
    let deck = st.study.current_deck();
    let progress = st.study.progress(deck)?;
    Ok(views::page("List", deck, "list", views::precepts_page(deck, &progress)))
}

async fn settings(State(st): State<AppState>) -> Html {
    let deck = st.study.current_deck();
    let plan = st.study.plan(deck)?;
    Ok(views::page("Settings", deck, "settings", views::settings_page(deck, &plan.start.format("%A %e %B %Y").to_string())))
}

#[derive(Deserialize)]
struct ResetForm {
    confirm: Option<String>,
}
async fn reset(State(st): State<AppState>, Form(f): Form<ResetForm>) -> Result<Response, AppError> {
    if f.confirm.as_deref() == Some("yes") {
        st.study.reset(st.study.current_deck())?;
    }
    Ok(Redirect::to("/").into_response())
}

// ---------- static assets (embedded, so the binary is self-contained) ----------

async fn static_file(Path(file): Path<String>) -> Response {
    let (body, ctype): (&'static [u8], &str) = match file.as_str() {
        "htmx.min.js" => (include_bytes!("../../static/htmx.min.js"), "text/javascript; charset=utf-8"),
        "app.js" => (include_bytes!("../../static/app.js"), "text/javascript; charset=utf-8"),
        "style.css" => (include_bytes!("../../static/style.css"), "text/css; charset=utf-8"),
        "icon.svg" => (include_bytes!("../../static/icon.svg"), "image/svg+xml"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, ctype), (header::CACHE_CONTROL, "public, max-age=3600")], body).into_response()
}

async fn manifest() -> Response {
    (
        [(header::CONTENT_TYPE, "application/manifest+json")],
        include_str!("../../static/manifest.webmanifest"),
    )
        .into_response()
}

async fn service_worker() -> Response {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")],
        include_str!("../../static/sw.js"),
    )
        .into_response()
}
