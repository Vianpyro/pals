//! Sign-in, sessions, spaces, submissions and verdict notifications.

use std::{
    env,
    error::Error,
    fmt, fs, io,
    net::{IpAddr, SocketAddr},
    path::{self, PathBuf},
    sync::Arc,
    time::Duration,
};

use accounts::{Admission, Erasure, IdentityKey, Refusal, VerifiedIdentity};
use axum::{
    Json, Router,
    extract::{ConnectInfo, FromRef, Path, Query, State},
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::{AppendHeaders, IntoResponse, Response},
    routing::{get, post, put},
};
use budget::{Budget, Reservation};
use contracts::{
    AccountId, Credentials, ExerciseEntry, Id, Identity, LdapSubject, ProviderSlug, RunKind,
    SignInOptions, Submission, Submitted, Work,
};
use directory::{Directory, SignInError};
use gate::{ActivityKey, ExerciseKey};
use kind::JobKind;
use notify::Changed;
use oidc::{OidcError, OidcProvider, ReturnPath};
use providers::{Providers, pin, reinstate, repoint};
use serde::Deserialize;
use session::Session;
use spaces::{Creation, Offering};
use sqlx::{PgPool, migrate::Migrator};
use tokio::sync::broadcast;
use uuid::Uuid;

mod accounts;
mod budget;
mod builds;
mod cases;
mod catalog;
mod directory;
mod drafts;
mod events;
mod export;
#[cfg(test)]
mod fixtures;
mod gate;
mod kind;
mod notify;
mod oidc;
mod preferences;
mod providers;
mod results;
mod roles;
mod roster;
mod runs;
mod schedule;
mod session;
mod sittings;
mod spaces;
mod tls;

static MIGRATOR: Migrator = sqlx::migrate!("../../db/migrations");

const CONTRACT: i32 = 1;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let database = env::var("DATABASE_URL")?;
    let pool = PgPool::connect(&database).await?;

    match env::args().nth(1).as_deref() {
        None => {
            let providers = providers(&pool).await?;
            let courses = env::var_os("COURSES").ok_or("COURSES is not set")?;
            let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
            let runs = notify::channel();
            tokio::spawn(notify::forward(pool.clone(), runs.clone()));
            tokio::spawn(purge(
                pool.clone(),
                providers.ldap.as_ref().map(Directory::budget),
            ));
            let app = app(pool, providers, courses.into(), runs);
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await?;
        }
        Some("create-offering") => create_offering(&pool)
            .await
            .map_err(|error| error.to_string())?,
        Some("migrate") => MIGRATOR.run(&pool).await?,
        Some("providers") => provider_command(&pool)
            .await
            .map_err(|error| error.to_string())?,
        Some("enroll") => enroll(&pool).await.map_err(|error| error.to_string())?,
        Some("accounts") => account_command(&pool)
            .await
            .map_err(|error| error.to_string())?,
        Some(command) => return Err(format!("unknown command: {command}").into()),
    }

    Ok(())
}

async fn create_offering(pool: &PgPool) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(2).collect();
    let [id, course, term, title, owner] = arguments.as_slice() else {
        return Err(
            "usage: api create-offering <space> <course> <term> <title> <provider>:<owner>".into(),
        );
    };
    let declared = providers(pool).await?.declared();
    let offering = Offering {
        id: id.parse()?,
        course: course.parse()?,
        term: term.parse()?,
        title: title.clone().try_into()?,
        owner: roster::designated(owner, &declared)?,
    };
    let outcome = match spaces::create_offering(pool, &offering).await? {
        Creation::Created => "created",
        Creation::Existing => "already exists, unchanged",
    };
    println!("{id}: {outcome}");
    Ok(())
}

async fn enroll(pool: &PgPool) -> Result<(), Box<dyn Error>> {
    let space: Id = env::args()
        .nth(2)
        .ok_or("usage: api enroll <space> < roster.csv")?
        .parse()?;
    let declared = providers(pool).await?.declared();
    let roster = roster::parse(&io::read_to_string(io::stdin())?, &declared)?;
    let enrolled = roster::replace(pool, &space, &roster).await?;
    println!(
        "{}: {} members, {} waiting for their first sign-in, {} conflicts",
        space.as_str(),
        enrolled.members,
        enrolled.waiting.len(),
        enrolled.conflicts.len()
    );
    for person in &enrolled.waiting {
        println!("waiting: {person}");
    }
    for person in &enrolled.conflicts {
        println!("conflict: several accounts hold {person}; list them by subject instead");
    }
    Ok(())
}

async fn account_command(pool: &PgPool) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(2).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["delete", person] => delete_account(pool, &designated(pool, person).await?).await,
        ["revoke", person] => revoke_account(pool, &designated(pool, person).await?).await,
        _ => Err("usage: api accounts delete|revoke <provider>:<subject>".into()),
    }
}

// A person as the operator names them, at a provider identity.toml declares
async fn designated(pool: &PgPool, person: &str) -> Result<IdentityKey, Box<dyn Error>> {
    Ok(roster::designated(
        person,
        &providers(pool).await?.declared(),
    )?)
}

async fn revoke_account(pool: &PgPool, key: &IdentityKey) -> Result<(), Box<dyn Error>> {
    let revoked = session::revoke_account(pool, key)
        .await?
        .ok_or("no account has this identity")?;
    println!("{revoked} sessions revoked");
    Ok(())
}

async fn delete_account(pool: &PgPool, key: &IdentityKey) -> Result<(), Box<dyn Error>> {
    let mut connection = pool.acquire().await?;
    match accounts::erase(&mut connection, key).await? {
        Erasure::Unknown => Err("no account has this identity".into()),
        Erasure::Holds(spaces) => {
            let spaces: Vec<&str> = spaces.iter().map(Id::as_str).collect();
            Err(format!(
                "still enrolled in {}: remove this person from those rosters first",
                spaces.join(", ")
            )
            .into())
        }
        Erasure::Erased(erased) => {
            let uuid = erased.account.uuid();
            println!(
                "{uuid}: erased with {} identities, {} sessions, {} drafts, {} runs",
                erased.identities, erased.sessions, erased.drafts, erased.runs
            );
            Ok(())
        }
    }
}

async fn provider_command(pool: &PgPool) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(2).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["repoint", slug, anchor] => repoint_provider(pool, &slug.parse()?, anchor).await,
        ["revoke", slug] => revoke_provider(pool, &slug.parse()?).await,
        ["reinstate", slug] => reinstate_provider(pool, &slug.parse()?).await,
        _ => Err(
            "usage: api providers repoint <slug> <anchor> | revoke <slug> | reinstate <slug>"
                .into(),
        ),
    }
}

async fn repoint_provider(
    pool: &PgPool,
    slug: &ProviderSlug,
    anchor: &str,
) -> Result<(), Box<dyn Error>> {
    let former = repoint(pool, slug, anchor).await?;
    println!("{}: {former} -> {anchor}", slug.as_str());
    Ok(())
}

async fn revoke_provider(pool: &PgPool, slug: &ProviderSlug) -> Result<(), Box<dyn Error>> {
    let revoked = session::revoke_provider(pool, slug)
        .await?
        .ok_or_else(|| format!("{}: no provider has this slug", slug.as_str()))?;
    println!("{}: {revoked} sessions revoked", slug.as_str());
    Ok(())
}

async fn reinstate_provider(pool: &PgPool, slug: &ProviderSlug) -> Result<(), Box<dyn Error>> {
    reinstate(pool, slug).await?;
    println!("{}: reinstated", slug.as_str());
    Ok(())
}

/// The host's providers, each pinned to what it names before anything uses its slug
async fn providers(pool: &PgPool) -> Result<Providers, Box<dyn Error>> {
    let config = env::var("IDENTITY_CONFIG")?;
    let providers = Providers::load(path::Path::new(&config))?;
    for retired in pin(pool, &providers).await? {
        eprintln!(
            "api: retired provider {}, {} sessions revoked",
            retired.slug, retired.sessions
        );
    }
    Ok(providers)
}

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    directory: Option<Arc<Directory>>,
    oidc: Arc<[OidcProvider]>,
    courses: Arc<path::Path>,
    runs: broadcast::Sender<Changed>,
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

impl FromRef<AppState> for Option<Arc<Directory>> {
    fn from_ref(state: &AppState) -> Self {
        state.directory.clone()
    }
}

impl FromRef<AppState> for Arc<[OidcProvider]> {
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.oidc)
    }
}

impl FromRef<AppState> for Arc<path::Path> {
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.courses)
    }
}

impl FromRef<AppState> for broadcast::Sender<Changed> {
    fn from_ref(state: &AppState) -> Self {
        state.runs.clone()
    }
}

fn app(
    pool: PgPool,
    providers: Providers,
    courses: PathBuf,
    runs: broadcast::Sender<Changed>,
) -> Router {
    let state = AppState {
        pool,
        directory: providers.ldap.map(Arc::new),
        oidc: providers.oidc.into(),
        courses: Arc::from(courses),
        runs,
    };
    Router::new()
        .route("/events", get(events::events))
        .route("/health", get(|| async { StatusCode::OK }))
        .route("/preferences", get(preferences::preferences))
        .route("/preferences/theme", put(preferences::choose_theme))
        .route("/sessions", post(sign_in).delete(sign_out))
        .route("/sessions/providers", get(providers_offered))
        .route("/sessions/oidc/{slug}", get(oidc_start))
        .route("/sessions/oidc/{slug}/callback", get(oidc_callback))
        .route("/spaces", get(spaces::listed))
        .route("/spaces/{space}/activities/{activity}", get(activity))
        .route(
            "/spaces/{space}/activities/{activity}/exercises/{exercise}/cases",
            get(visible_cases),
        )
        .route(
            "/spaces/{space}/activities/{activity}/exercises/{exercise}/draft",
            get(drafts::draft).put(drafts::save),
        )
        .route(
            "/spaces/{space}/activities/{activity}/exercises/{exercise}/statement",
            get(statement),
        )
        .route(
            "/spaces/{space}/activities/{activity}/exercises/{exercise}/submissions",
            get(runs::history),
        )
        .route(
            "/spaces/{space}/activities/{activity}/results",
            get(results::results),
        )
        .route(
            "/spaces/{space}/activities/{activity}/results.csv",
            get(results::download::<export::Csv>),
        )
        .route("/spaces/{space}/activities", get(catalog::catalog))
        .route("/spaces/{space}/capabilities", get(roles::capabilities))
        .route("/submissions", post(submit))
        .route("/submissions/{id}", get(runs::progress))
        .with_state(state)
}

async fn sign_in(
    State(pool): State<PgPool>,
    State(directory): State<Option<Arc<Directory>>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(credentials): Json<Credentials>,
) -> Result<(AppendHeaders<[(HeaderName, String); 2]>, Json<Identity>), Rejection> {
    // A host with no directory signs in elsewhere (ADR-0057)
    let directory = directory.ok_or(Rejection::Status(StatusCode::NOT_FOUND))?;
    // Neither reaches the directory, so neither counts against its lockout
    let Ok(subject) = credentials.id.parse::<LdapSubject>() else {
        return Err(Rejection::Status(StatusCode::UNAUTHORIZED));
    };
    if credentials.password.is_empty() {
        return Err(Rejection::Status(StatusCode::UNAUTHORIZED));
    }

    let reservation = directory
        .budget()
        .reserve(&pool, &subject, client(peer, &headers))
        .await
        .map_err(failed)?;
    let attempt = match reservation {
        Reservation::Granted(attempt) => attempt,
        Reservation::Exhausted { retry_after } => return Err(Rejection::Wait(retry_after)),
    };
    let outcome = directory.sign_in(&subject, &credentials.password).await;
    attempt.settle(&pool, &outcome).await.map_err(failed)?;
    let identity = outcome.map_err(|error| {
        Rejection::Status(match error {
            SignInError::Refused => StatusCode::UNAUTHORIZED,
            SignInError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        })
    })?;

    let account = admit(&pool, &identity, directory.admission())
        .await
        .map_err(|refusal| match refusal {
            Refusal::NotEnrolled => Rejection::Status(StatusCode::FORBIDDEN),
            Refusal::Database(error) => failed(error),
        })?;
    let (token, theme) = open_session(&pool, account, &identity.key)
        .await
        .map_err(failed)?;
    let cookies = [
        (header::SET_COOKIE, session::cookie(&token)),
        (header::SET_COOKIE, preferences::cookie(theme)),
    ];
    Ok((AppendHeaders(cookies), Json(identity.into())))
}

/// Why a sign-in opened no session
enum Rejection {
    Status(StatusCode),
    // A budget is spent, and the student may try again once it has room
    Wait(Duration),
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Self::Status(status) => status.into_response(),
            Self::Wait(retry_after) => {
                let wait = [(header::RETRY_AFTER, retry_after.as_secs().to_string())];
                (StatusCode::TOO_MANY_REQUESTS, wait).into_response()
            }
        }
    }
}

fn failed(error: impl fmt::Display) -> Rejection {
    eprintln!("api: sign-in: {error}");
    Rejection::Status(StatusCode::INTERNAL_SERVER_ERROR)
}

/// Who signs in. The address nginx reports when nginx is the one asking, else the peer's
fn client(peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    let peer = peer.ip().to_canonical();
    let reported = headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok()?.parse().ok());
    match reported {
        Some(address) if peer.is_loopback() => address,
        _ => peer,
    }
}

/// Forgets, every hour, the sessions that expired and the failures no budget counts
async fn purge(pool: PgPool, budget: Option<Budget>) {
    let mut hourly = tokio::time::interval(Duration::from_secs(3600));
    loop {
        hourly.tick().await;
        if let Err(error) = session::purge(&pool).await {
            eprintln!("api: purging sessions: {error}");
        }
        if let Some(budget) = budget
            && let Err(error) = budget.purge(&pool).await
        {
            eprintln!("api: purging sign-in failures: {error}");
        }
        if let Err(error) = oidc::purge(&pool).await {
            eprintln!("api: purging OpenID sign-ins: {error}");
        }
    }
}

/// The ways this host signs people in, for its sign-in page. Public, like the page
async fn providers_offered(
    State(directory): State<Option<Arc<Directory>>>,
    State(oidc): State<Arc<[OidcProvider]>>,
) -> Json<SignInOptions> {
    Json(SignInOptions {
        directory: directory.map(|directory| directory.offered()),
        openid: oidc.iter().map(OidcProvider::offered).collect(),
    })
}

#[derive(Deserialize)]
struct Start {
    return_to: Option<String>,
}

/// Sends the browser to the provider, its state kept in a cookie for the way back
async fn oidc_start(
    State(pool): State<PgPool>,
    State(oidc): State<Arc<[OidcProvider]>>,
    Path(slug): Path<String>,
    Query(start): Query<Start>,
) -> Response {
    let Some(provider) = oidc
        .iter()
        .find(|provider| provider.slug().as_str() == slug)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match provider
        .start(&pool, &ReturnPath::new(start.return_to.as_deref()))
        .await
    {
        Ok(started) => {
            let headers = [
                (header::LOCATION, started.authorize),
                (header::SET_COOKIE, oidc::cookie(&started.state)),
            ];
            (StatusCode::SEE_OTHER, AppendHeaders(headers)).into_response()
        }
        Err(error) => back_to_sign_in(error),
    }
}

// The provider's `error` and anything else are ignored, so no code means a refusal
#[derive(Deserialize)]
struct Callback {
    code: Option<String>,
    state: Option<String>,
}

/// Opens a session for whom the provider vouches, then goes back where the student was
async fn oidc_callback(
    State(pool): State<PgPool>,
    State(oidc): State<Arc<[OidcProvider]>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Query(callback): Query<Callback>,
) -> Response {
    let Some(provider) = oidc
        .iter()
        .find(|provider| provider.slug().as_str() == slug)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (Some(code), Some(state)) = (callback.code, callback.state) else {
        return back_to_sign_in(OidcError::Refused);
    };
    let cookie = session::read_cookie(&headers, oidc::COOKIE);
    let (identity, return_to) = match provider.finish(&pool, &state, cookie, &code).await {
        Ok(finished) => finished,
        Err(error) => return back_to_sign_in(error),
    };
    let account = match admit(&pool, &identity, provider.admission()).await {
        Ok(account) => account,
        Err(Refusal::NotEnrolled) => return back_to_sign_in(OidcError::NotEnrolled),
        Err(Refusal::Database(error)) => {
            eprintln!("api: OpenID sign-in: {error}");
            return back_to_sign_in(OidcError::Unavailable);
        }
    };
    match open_session(&pool, account, &identity.key).await {
        Ok((token, theme)) => {
            let headers = [
                (header::LOCATION, return_to.as_str().to_owned()),
                (header::SET_COOKIE, session::cookie(&token)),
                (header::SET_COOKIE, preferences::cookie(theme)),
                (header::SET_COOKIE, oidc::cleared()),
            ];
            (StatusCode::SEE_OTHER, AppendHeaders(headers)).into_response()
        }
        Err(error) => {
            eprintln!("api: OpenID sign-in: {error}");
            back_to_sign_in(OidcError::Unavailable)
        }
    }
}

// The page reads the reason and says it; nothing about the provider's answer is kept
fn back_to_sign_in(error: OidcError) -> Response {
    let headers = [
        (
            header::LOCATION,
            format!("/?sign-in={}", error.failure().code()),
        ),
        (header::SET_COOKIE, oidc::cleared()),
    ];
    (StatusCode::SEE_OTHER, AppendHeaders(headers)).into_response()
}

async fn admit(
    pool: &PgPool,
    identity: &VerifiedIdentity,
    admission: Admission,
) -> Result<AccountId, Refusal> {
    accounts::sign_in(&mut *pool.acquire().await?, identity, admission).await
}

async fn open_session(
    pool: &PgPool,
    account: AccountId,
    identity: &IdentityKey,
) -> Result<(String, preferences::Theme), Box<dyn Error>> {
    let theme = preferences::theme(pool, account).await?;
    Ok((session::open(pool, identity).await?, theme))
}

async fn sign_out(
    State(pool): State<PgPool>,
    headers: HeaderMap,
) -> Result<(StatusCode, AppendHeaders<[(HeaderName, String); 2]>), StatusCode> {
    if let Some(token) = session::token(&headers) {
        session::close(&pool, token).await.map_err(|error| {
            eprintln!("api: sign-out: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    }
    let cookies = [
        (
            header::SET_COOKIE,
            format!("{}; Max-Age=0", session::cookie("")),
        ),
        (header::SET_COOKIE, preferences::cleared()),
    ];
    Ok((StatusCode::NO_CONTENT, AppendHeaders(cookies)))
}

async fn activity(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(key): Path<ActivityKey>,
) -> Result<Json<Vec<ExerciseEntry>>, StatusCode> {
    gate::drawn_exercises(&pool, &courses, &session, &key)
        .await
        .map(Json)
}

async fn statement(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(key): Path<ExerciseKey>,
) -> Result<String, StatusCode> {
    let dir = gate::open_exercise(&pool, &courses, &session, &key, contracts::Access::Read)
        .await?
        .dir;
    fs::read_to_string(dir.join("statement.md")).map_err(gate::status_of)
}

async fn visible_cases(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(key): Path<ExerciseKey>,
) -> Result<([(HeaderName, &'static str); 1], Vec<u8>), StatusCode> {
    let dir = gate::open_exercise(&pool, &courses, &session, &key, contracts::Access::Read)
        .await?
        .dir;
    let cases = content::published_cases(&dir).map_err(gate::status_of)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], cases))
}

async fn submit(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Json(submission): Json<Submission>,
) -> Result<(StatusCode, Json<Submitted>), StatusCode> {
    let Submission {
        space,
        activity,
        exercise,
        work,
        kind,
    } = submission;
    let choice_precheck = kind == RunKind::Precheck && matches!(work, Work::Choice { .. });
    if work.is_blank() || choice_precheck {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let key = ExerciseKey {
        space,
        activity,
        exercise,
    };
    let opened =
        gate::open_exercise(&pool, &courses, &session, &key, contracts::Access::Write).await?;

    let id = enqueue_replacing(&pool, session.account, &key, &opened.release, work, kind)
        .await
        .map_err(|error| {
            eprintln!("api: enqueue: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    Ok((StatusCode::ACCEPTED, Json(Submitted { id })))
}

// At most one run in progress per student, so a newer one replaces the run still waiting (ADR-0008, ADR-0030)
async fn enqueue_replacing(
    pool: &PgPool,
    author: AccountId,
    key: &ExerciseKey,
    release: &content::Revision,
    work: Work,
    kind: RunKind,
) -> sqlx::Result<Uuid> {
    let mut transaction = pool.begin().await?;

    sqlx::query!(
        "SELECT pg_advisory_xact_lock(uuid_hash_extended($1, 0))",
        author.uuid()
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query!(
        "UPDATE jobs SET state = 'replaced', finished_at = now() WHERE author = $1 AND state = 'waiting' AND kind <> 'final'",
        author.uuid()
    )
    .execute(&mut *transaction).await?;

    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO jobs (contract, release, space, activity, exercise, work, author, kind)
        VALUES ($1, $2::text, $3::text, $4, $5::text, $6, $7, $8)
        RETURNING id AS "id!"
        "#,
        CONTRACT,
        release.as_str(),
        key.space.as_str(),
        key.activity.as_str(),
        key.exercise.as_str(),
        sqlx::types::Json(work) as _,
        author.uuid(),
        JobKind::from(kind) as JobKind,
    )
    .fetch_one(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::account;
    use axum::{
        body::Body,
        extract::connect_info::MockConnectInfo,
        http::{Request, header},
        response::Response,
    };
    use tower::ServiceExt;

    const RIGHT_PASSWORD: &str = r#"{"id": "etudiant1", "password": "pals-dev"}"#;
    const WRONG_PASSWORD: &str = r#"{"id": "etudiant1", "password": "wrong"}"#;
    const SUM: &str = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;

    // A router without the queue's notifications. Tests build one per request, and each listener
    // would hold one of the test pool's 5 connections until the test ends (sqlx::test)
    fn app(pool: PgPool, directory: Directory, courses: PathBuf) -> Router {
        super::app(
            pool,
            fixtures::ldap_only(Some(directory)),
            courses,
            notify::channel(),
        )
        .layer(nginx())
    }

    // Requests come from nginx on the same host, so tests connect from localhost
    fn nginx() -> MockConnectInfo<SocketAddr> {
        MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000)))
    }

    struct Events {
        body: axum::body::BodyDataStream,
        pending: String,
    }

    impl Events {
        async fn open(pool: &PgPool, cookie: &str) -> (StatusCode, Events) {
            let request = Request::get("/events")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap();
            let runs = notify::channel();
            tokio::spawn(notify::forward(pool.clone(), runs.clone()));
            let response = super::app(
                pool.clone(),
                fixtures::ldap_only(Some(Directory::unreachable())),
                PathBuf::new(),
                runs,
            )
            .oneshot(request)
            .await
            .unwrap();
            let status = response.status();
            let body = response.into_body().into_data_stream();
            (
                status,
                Events {
                    body,
                    pending: String::new(),
                },
            )
        }

        async fn next_event(&mut self) -> Option<(String, String)> {
            use futures_util::StreamExt;
            loop {
                if let Some(end) = self.pending.find("\n\n") {
                    let event: String = self.pending.drain(..end + 2).collect();
                    let field = |name: &str| {
                        event
                            .lines()
                            .find_map(|line| line.strip_prefix(name))
                            .map(str::to_owned)
                    };
                    match (field("event: "), field("data: ")) {
                        (Some(name), Some(data)) => return Some((name, data)),
                        _ => continue, // A keep-alive comment
                    }
                }
                let chunk =
                    tokio::time::timeout(std::time::Duration::from_secs(2), self.body.next())
                        .await
                        .ok()??
                        .unwrap();
                self.pending.push_str(std::str::from_utf8(&chunk).unwrap());
            }
        }

        async fn next(&mut self) -> Option<String> {
            self.next_event().await.map(|(_, data)| data)
        }

        async fn ended(&mut self) -> bool {
            use futures_util::StreamExt;
            loop {
                match tokio::time::timeout(std::time::Duration::from_secs(2), self.body.next())
                    .await
                {
                    Ok(None) => return true,
                    Ok(Some(_)) => continue,
                    Err(_) => return false,
                }
            }
        }

        async fn next_of(&mut self, wanted: &str) -> Option<String> {
            loop {
                let (name, data) = self.next_event().await?;
                if name == wanted {
                    return Some(data);
                }
            }
        }
    }

    async fn sign_in_with(pool: &PgPool, directory: Directory, body: &'static str) -> Response {
        let request = Request::post("/sessions")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        app(pool.clone(), directory, PathBuf::new())
            .oneshot(request)
            .await
            .unwrap()
    }

    async fn sign_out_with(pool: &PgPool, cookie: &str) -> Response {
        let request = Request::delete("/sessions")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        app(pool.clone(), Directory::unreachable(), PathBuf::new())
            .oneshot(request)
            .await
            .unwrap()
    }

    async fn signed_in(pool: &PgPool) -> String {
        signed_in_as(pool, "etudiant1").await
    }

    async fn give_role(pool: &PgPool, space: &str, student: &str) {
        sqlx::query("INSERT INTO member_roles VALUES ($1, $2, 'student') ON CONFLICT DO NOTHING")
            .bind(space)
            .bind(account(pool, student).await.uuid())
            .execute(pool)
            .await
            .unwrap();
    }

    async fn signed_in_as(pool: &PgPool, student: &str) -> String {
        give_role(pool, "log200", student).await;
        signed_in_without_role(pool, student).await
    }

    async fn signed_in_without_role(pool: &PgPool, student: &str) -> String {
        let token = crate::fixtures::token(pool, student).await;
        format!("{}={token}", session::COOKIE)
    }

    async fn accounts(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM accounts WHERE id NOT IN (SELECT owner FROM spaces)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn sessions(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM sessions")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn post_submission(
        pool: &PgPool,
        courses: PathBuf,
        cookie: &str,
        body: &'static str,
    ) -> StatusCode {
        let request = Request::post("/submissions")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookie)
            .body(Body::from(body))
            .unwrap();
        app(pool.clone(), Directory::unreachable(), courses)
            .oneshot(request)
            .await
            .unwrap()
            .status()
    }

    async fn fetch(router: Router, cookie: &str, uri: &str) -> (StatusCode, String) {
        let request = Request::get(uri)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        read(router.oneshot(request).await.unwrap()).await
    }

    async fn read(response: Response) -> (StatusCode, String) {
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn get_submission(pool: &PgPool, cookie: &str, id: &str) -> (StatusCode, String) {
        let router = app(pool.clone(), Directory::unreachable(), PathBuf::new());
        fetch(router, cookie, &format!("/submissions/{id}")).await
    }

    const SUM_CASES: &str = r#"[{"input":"3 5\n","expected":"8\n"}]"#;
    const SUM_MANIFEST: &str = r#"{"title":"Somme de deux entiers"}"#;
    const PRACTICE: &str = "title = \"Somme\"\n[[slots]]\npool = [\"sum\"]\n";

    // The log200 space with the sum exercise, as the publisher leaves it
    fn published_courses(name: &str) -> PathBuf {
        let courses = env::temp_dir().join("api-tests").join(name);
        let _ = fs::remove_dir_all(&courses); // left by a previous run
        let sum = courses.join("log200/releases/abc123/exercises/sum");
        fs::create_dir_all(&sum).unwrap();
        fs::write(sum.join("statement.md"), "# Somme").unwrap();
        fs::write(sum.join(content::CASES), SUM_CASES).unwrap();
        fs::write(sum.join(content::PUBLIC_MANIFEST), SUM_MANIFEST).unwrap();
        let activities = courses.join("log200/releases/abc123/activities");
        fs::create_dir_all(&activities).unwrap();
        fs::write(activities.join("sum.toml"), PRACTICE).unwrap();
        fs::write(courses.join("log200/current"), "abc123").unwrap();
        courses
    }

    async fn get_statement(
        pool: &PgPool,
        courses: PathBuf,
        cookie: &str,
        exercise: &str,
    ) -> (StatusCode, String) {
        let router = app(pool.clone(), Directory::unreachable(), courses);
        let uri = format!("/spaces/log200/activities/sum/exercises/{exercise}/statement");
        fetch(router, cookie, &uri).await
    }

    async fn schedule_sum(pool: &PgPool, opens_in: &str, closes_in: Option<&str>) {
        sqlx::query(
            "INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200', 'sum', now() + $1::interval, now() + $2::interval)",
        )
        .bind(opens_in)
        .bind(closes_in)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn waiting_jobs(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE state = 'waiting'")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn waiting_kind(pool: &PgPool) -> String {
        sqlx::query_scalar("SELECT kind::text FROM jobs WHERE state = 'waiting'")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn enqueue(pool: &PgPool) -> Uuid {
        sqlx::query_scalar(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author)
                VALUES (1, 'abc123', 'log200', 'sum', 'sum', '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(0)"}]}', $1)
                RETURNING id
            "#,
        )
        .bind(account(pool, "etudiant1").await.uuid())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn enqueue_at(pool: &PgPool, author: &str, exercise: &str, at: &str) -> Uuid {
        sqlx::query_scalar(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author, enqueued_at)
                VALUES (1, 'abc123', 'log200', $1, $1, '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(0)"}]}', $2, $3::timestamptz)
                RETURNING id
            "#,
        )
        .bind(exercise)
        .bind(account(pool, author).await.uuid())
        .bind(at)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn get_history(pool: &PgPool, cookie: &str) -> (StatusCode, String) {
        let router = app(pool.clone(), Directory::unreachable(), PathBuf::new());
        fetch(
            router,
            cookie,
            "/spaces/log200/activities/sum/exercises/sum/submissions",
        )
        .await
    }

    async fn claim(pool: &PgPool) {
        sqlx::query("SELECT id FROM claim_job()")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn report(pool: &PgPool, job: Uuid, position: i32, verdict: &str, actual: &str) {
        let reported: bool =
            sqlx::query_scalar("SELECT report_case($1, $2, $3::case_verdict, $4, false)")
                .bind(job)
                .bind(position)
                .bind(verdict)
                .bind(actual)
                .fetch_one(pool)
                .await
                .unwrap();
        assert!(reported);
    }

    async fn report_test(pool: &PgPool, job: Uuid, position: i32, name: &str, message: &str) {
        let verdict = if message.is_empty() {
            "passed"
        } else {
            "failed"
        };
        let reported: bool =
            sqlx::query_scalar("SELECT report_test($1, $2, $3, $4::case_verdict, NULLIF($5, ''))")
                .bind(job)
                .bind(position)
                .bind(name)
                .bind(verdict)
                .bind(message)
                .fetch_one(pool)
                .await
                .unwrap();
        assert!(reported);
    }

    async fn judge(pool: &PgPool, job: Uuid, verdicts: &str) {
        claim(pool).await;
        let finished: bool = sqlx::query_scalar("SELECT finish_job($1, $2::case_verdict[])")
            .bind(job)
            .bind(verdicts)
            .fetch_one(pool)
            .await
            .unwrap();
        assert!(finished);
    }

    async fn enqueue_choice_at(pool: &PgPool, at: &str) -> Uuid {
        sqlx::query_scalar(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author, enqueued_at)
                VALUES (1, 'abc123', 'log200', 'sum', 'sum', '{"type":"choice","selected":[1]}', $1, $2::timestamptz)
                RETURNING id
            "#,
        )
        .bind(account(pool, "etudiant1").await.uuid())
        .bind(at)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn score(pool: &PgPool, job: Uuid, score: i16) {
        claim(pool).await;
        let finished: bool = sqlx::query_scalar("SELECT finish_choice($1, $2)")
            .bind(job)
            .bind(score)
            .fetch_one(pool)
            .await
            .unwrap();
        assert!(finished);
    }

    async fn open_sum(pool: &PgPool, name: &str) -> PathBuf {
        schedule_sum(pool, "-1 hour", Some("1 hour")).await;
        published_courses(name)
    }

    async fn listening(pool: &PgPool) {
        for _ in 0..100 {
            let listeners: i64 = sqlx::query_scalar(
                r#"SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND state = 'idle' AND query LIKE 'LISTEN %"cases"%'"#,
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if listeners > 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("the API never listened");
    }

    #[tokio::test]
    async fn health_is_ok() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        let request = Request::get("/health").body(Body::empty()).unwrap();
        let response = app(pool, Directory::unreachable(), PathBuf::new())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn empty_password_is_unauthorized() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        let body = r#"{"id": "etudiant1", "password": ""}"#;
        let response = sign_in_with(&pool, Directory::unreachable(), body).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    async fn get_with(router: Router, uri: &str, cookie: Option<&str>) -> Response {
        let mut request = Request::get(uri);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    fn cookies(response: &Response) -> Vec<String> {
        response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|cookie| cookie.to_str().unwrap().to_owned())
            .collect()
    }

    fn location(response: &Response) -> &str {
        response.headers()[header::LOCATION].to_str().unwrap()
    }

    async fn with_dex(pool: &PgPool) -> Router {
        let providers = fixtures::providers();
        pin(pool, &providers).await.unwrap();
        super::app(pool.clone(), providers, PathBuf::new(), notify::channel()).layer(nginx())
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn dex_sign_in_opens_session(pool: PgPool) {
        let start = get_with(
            with_dex(&pool).await,
            "/sessions/oidc/dex?return_to=/spaces",
            None,
        )
        .await;
        assert_eq!(start.status(), StatusCode::SEE_OTHER);
        let attempt = cookies(&start).remove(0);
        assert!(
            attempt.ends_with("; Max-Age=600; Path=/; Secure; HttpOnly; SameSite=Lax"),
            "{attempt}"
        );
        let cookie = attempt.split(';').next().unwrap().to_owned();

        let (code, state) = fixtures::signed_in_at_dex(location(&start)).await;
        let callback = format!("/sessions/oidc/dex/callback?code={code}&state={state}");
        let back = get_with(with_dex(&pool).await, &callback, Some(&cookie)).await;
        assert_eq!(back.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&back), "/spaces");
        let set = cookies(&back);
        assert!(
            set.iter()
                .any(|cookie| cookie.starts_with("__Host-session=")),
            "{set:?}"
        );
        assert!(
            set.iter()
                .any(|cookie| cookie.starts_with("__Host-oidc=; Max-Age=0")),
            "{set:?}"
        );
        assert_eq!(sessions(&pool).await, 1);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn enrolled_dex_sends_back(pool: PgPool) {
        let mut providers = fixtures::providers();
        providers.oidc = providers
            .oidc
            .into_iter()
            .map(OidcProvider::enrolled)
            .collect();
        pin(&pool, &providers).await.unwrap();
        let app =
            super::app(pool.clone(), providers, PathBuf::new(), notify::channel()).layer(nginx());

        let start = get_with(app.clone(), "/sessions/oidc/dex?return_to=/spaces", None).await;
        let cookie = cookies(&start)
            .remove(0)
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let (code, state) = fixtures::signed_in_at_dex(location(&start)).await;
        let callback = format!("/sessions/oidc/dex/callback?code={code}&state={state}");
        let back = get_with(app, &callback, Some(&cookie)).await;
        assert_eq!(location(&back), "/?sign-in=not-enrolled");
        assert_eq!(sessions(&pool).await, 0);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn refused_callback_goes_back(pool: PgPool) {
        let denied = "/sessions/oidc/dex/callback?error=access_denied&state=anything";
        let back = get_with(with_dex(&pool).await, denied, None).await;
        assert_eq!(back.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&back), "/?sign-in=refused");
        assert_eq!(sessions(&pool).await, 0);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and Dex"]
    async fn unknown_provider_is_not_found(pool: PgPool) {
        let response = get_with(with_dex(&pool).await, "/sessions/oidc/nowhere", None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    #[ignore = "needs the dev container's identity.toml"]
    async fn providers_are_offered() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        let router = super::app(
            pool,
            fixtures::providers(),
            PathBuf::new(),
            notify::channel(),
        );
        let response = get_with(router, "/sessions/providers", None).await;
        assert_eq!(
            read(response).await,
            (
                StatusCode::OK,
                r#"{"directory":{"slug":"dev","label":"PALS"},"openid":[{"slug":"dex","label":"Dex"}]}"#
                    .to_owned()
            )
        );
    }

    #[tokio::test]
    async fn sign_in_needs_directory() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        let request = Request::post("/sessions")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(RIGHT_PASSWORD))
            .unwrap();
        let response = super::app(
            pool,
            fixtures::ldap_only(None),
            PathBuf::new(),
            notify::channel(),
        )
        .layer(nginx())
        .oneshot(request)
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn nginx_reports_the_address() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", "192.0.2.7".parse().unwrap());
        let reported = IpAddr::from([192, 0, 2, 7]);
        assert_eq!(
            client(SocketAddr::from(([127, 0, 0, 1], 1)), &headers),
            reported
        );
        assert_eq!(client("[::1]:1".parse().unwrap(), &headers), reported);
    }

    #[test]
    fn others_cannot_report_an_address() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", "192.0.2.7".parse().unwrap());
        let peer = SocketAddr::from(([198, 51, 100, 1], 1));
        assert_eq!(client(peer, &headers), peer.ip());
        assert_eq!(client(peer, &HeaderMap::new()), peer.ip());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn unreachable_directory_is_unavailable(pool: PgPool) {
        let response = sign_in_with(&pool, Directory::unreachable(), RIGHT_PASSWORD).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn sign_out_always_clears_cookie() {
        let pool = PgPool::connect_lazy("postgres://unused").unwrap();
        let response = sign_out_with(&pool, "").await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let cookies: Vec<_> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .collect();
        assert_eq!(
            cookies,
            [
                "__Host-session=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0",
                "__Host-theme=; Path=/; Secure; SameSite=Lax; Max-Age=0",
            ]
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_exercise_shows_its_statement(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", Some("1 hour")).await;
        let courses = published_courses("statement-open");
        assert_eq!(
            get_statement(&pool, courses, &signed_in(&pool).await, "sum").await,
            (StatusCode::OK, "# Somme".to_string())
        );
    }

    const GRADED: &str = "title = \"Somme\"\nscale = [0, 100]\n[[slots]]\npool = [\"sum\"]\n";

    fn graded_courses(name: &str) -> PathBuf {
        let courses = published_courses(name);
        let activity = courses.join("log200/releases/abc123/activities/sum.toml");
        fs::write(activity, GRADED).unwrap();
        courses
    }

    // def456, the same activity with a new statement of sum, becomes current
    fn republish(courses: &path::Path) {
        let (old, new) = (
            courses.join("log200/releases/abc123"),
            courses.join("log200/releases/def456"),
        );
        fs::create_dir_all(new.join("exercises/sum")).unwrap();
        fs::create_dir_all(new.join("activities")).unwrap();
        fs::write(new.join("exercises/sum/statement.md"), "# Somme v2").unwrap();
        fs::write(new.join("exercises/sum").join(content::CASES), SUM_CASES).unwrap();
        fs::copy(
            old.join("activities/sum.toml"),
            new.join("activities/sum.toml"),
        )
        .unwrap();
        fs::write(courses.join("log200/current"), "def456").unwrap();
    }

    async fn statement_of(pool: &PgPool, courses: &path::Path, student: &str) -> String {
        let cookie = signed_in_as(pool, student).await;
        let (status, statement) = get_statement(pool, courses.to_path_buf(), &cookie, "sum").await;
        assert_eq!(status, StatusCode::OK);
        statement
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn graded_sitting_keeps_release(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", Some("1 hour")).await;
        let courses = graded_courses("sitting-graded");
        assert_eq!(statement_of(&pool, &courses, "etudiant1").await, "# Somme");
        republish(&courses);
        assert_eq!(statement_of(&pool, &courses, "etudiant1").await, "# Somme");
        assert_eq!(statement_of(&pool, &courses, "etudiant2").await, "# Somme");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn practice_follows_active_release(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", Some("1 hour")).await;
        let courses = published_courses("sitting-practice");
        assert_eq!(statement_of(&pool, &courses, "etudiant1").await, "# Somme");
        republish(&courses);
        assert_eq!(
            statement_of(&pool, &courses, "etudiant1").await,
            "# Somme v2"
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_sitting_pins_nothing(pool: PgPool) {
        schedule_sum(&pool, "1 hour", Some("2 hours")).await;
        let courses = graded_courses("sitting-closed");
        let (status, _) = get_statement(&pool, courses, &signed_in(&pool).await, "sum").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let pinned: i64 = sqlx::query_scalar("SELECT count(*) FROM sittings")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(pinned, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn pinned_submission_holds_release(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", Some("1 hour")).await;
        let courses = graded_courses("sitting-submission");
        statement_of(&pool, &courses, "etudiant1").await;
        republish(&courses);
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        let cookie = signed_in(&pool).await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, body).await,
            StatusCode::ACCEPTED
        );
        let release: String = sqlx::query_scalar("SELECT release FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(release, "abc123");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn accommodation_extends_timed(pool: PgPool) {
        let courses = published_courses("statement-accommodated");
        let timed = PRACTICE.replace("[[slots]]", "minutes = 60\n[[slots]]");
        fs::write(
            courses.join("log200/releases/abc123/activities/sum.toml"),
            timed,
        )
        .unwrap();
        schedule_sum(&pool, "-70 minutes", None).await;
        sqlx::query("INSERT INTO accommodations (space, account, extra_numerator, extra_denominator) VALUES ('log200', $1, 1, 2)")
            .bind(account(&pool, "etudiant1").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let accommodated = signed_in(&pool).await;
        let (status, _) = get_statement(&pool, courses.clone(), &accommodated, "sum").await;
        assert_eq!(status, StatusCode::OK);
        let other = signed_in_as(&pool, "etudiant2").await;
        let (status, _) = get_statement(&pool, courses, &other, "sum").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn undrawn_exercise_is_forbidden(pool: PgPool) {
        let courses = open_sum(&pool, "statement-undrawn").await;
        let product = courses.join("log200/releases/abc123/exercises/product");
        fs::create_dir_all(&product).unwrap();
        fs::write(product.join("statement.md"), "# Produit").unwrap();
        let (status, _) = get_statement(&pool, courses, &signed_in(&pool).await, "product").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    async fn get_activity(pool: &PgPool, courses: PathBuf) -> (StatusCode, String) {
        let router = app(pool.clone(), Directory::unreachable(), courses);
        fetch(
            router,
            &signed_in(pool).await,
            "/spaces/log200/activities/sum",
        )
        .await
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_activity_lists_draw(pool: PgPool) {
        let courses = open_sum(&pool, "activity-open").await;
        let expected = (
            StatusCode::OK,
            r#"[{"id":"sum","title":"Somme de deux entiers"}]"#.to_owned(),
        );
        assert_eq!(get_activity(&pool, courses).await, expected);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_activity_is_forbidden(pool: PgPool) {
        schedule_sum(&pool, "1 hour", None).await;
        let courses = published_courses("activity-closed");
        assert_eq!(get_activity(&pool, courses).await.0, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unscheduled_activity_forbidden(pool: PgPool) {
        let courses = published_courses("activity-unscheduled");
        assert_eq!(get_activity(&pool, courses).await.0, StatusCode::FORBIDDEN);
    }

    async fn get_cases(pool: &PgPool, courses: PathBuf) -> Response {
        let request = Request::get("/spaces/log200/activities/sum/exercises/sum/cases")
            .header(header::COOKIE, signed_in(pool).await)
            .body(Body::empty())
            .unwrap();
        app(pool.clone(), Directory::unreachable(), courses)
            .oneshot(request)
            .await
            .unwrap()
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn open_exercise_lists_its_cases(pool: PgPool) {
        let response = get_cases(&pool, open_sum(&pool, "cases-open").await).await;
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(read(response).await, (StatusCode::OK, SUM_CASES.to_owned()));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn closed_exercise_hides_cases(pool: PgPool) {
        schedule_sum(&pool, "-2 hours", Some("-1 hour")).await;
        let response = get_cases(&pool, published_courses("cases-closed")).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn release_without_cases_is_404(pool: PgPool) {
        let courses = open_sum(&pool, "cases-missing").await;
        fs::remove_file(courses.join("log200/releases/abc123/exercises/sum/cases.json")).unwrap();
        assert_eq!(
            get_cases(&pool, courses).await.status(),
            StatusCode::NOT_FOUND
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn space_reads_its_course_content(pool: PgPool) {
        sqlx::raw_sql(
            r#"
                INSERT INTO spaces SELECT 'log200-h27', course, 'h27', title, owner FROM spaces WHERE id = 'log200';
                INSERT INTO roles SELECT 'log200-h27', name, rank FROM roles WHERE space = 'log200';
                INSERT INTO role_capabilities SELECT 'log200-h27', role, capability FROM role_capabilities WHERE space = 'log200';
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200-h27', 'sum', now() - interval '1 hour', NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let cookie = signed_in(&pool).await;
        give_role(&pool, "log200-h27", "etudiant1").await;
        let router = app(
            pool.clone(),
            Directory::unreachable(),
            published_courses("statement-space"),
        );
        let (status, body) = fetch(
            router,
            &cookie,
            "/spaces/log200-h27/activities/sum/exercises/sum/statement",
        )
        .await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "# Somme"));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn exercise_without_closing_stays_open(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", None).await;
        let courses = published_courses("statement-practice");
        assert_eq!(
            get_statement(&pool, courses, &signed_in(&pool).await, "sum")
                .await
                .0,
            StatusCode::OK
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn exercise_not_yet_open_is_forbidden(pool: PgPool) {
        schedule_sum(&pool, "1 hour", Some("2 hours")).await;
        let courses = published_courses("statement-not-yet-open");
        assert_eq!(
            get_statement(&pool, courses, &signed_in(&pool).await, "sum")
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unscheduled_exercise_is_forbidden(pool: PgPool) {
        let courses = published_courses("statement-unscheduled");
        assert_eq!(
            get_statement(&pool, courses, &signed_in(&pool).await, "sum")
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn path_escape_is_bad_request(pool: PgPool) {
        let courses = published_courses("statement-escape");
        assert_eq!(
            get_statement(&pool, courses, &signed_in(&pool).await, "%2E%2E")
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn statement_requires_session(pool: PgPool) {
        schedule_sum(&pool, "-1 hour", Some("1 hour")).await;
        let courses = published_courses("statement-anonymous");
        assert_eq!(
            get_statement(&pool, courses, "", "sum").await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs PostgreSQL"]
    async fn migrations_apply_once(pool: PgPool) {
        MIGRATOR.run(&pool).await.unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn submission_is_queued(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(
                &pool,
                open_sum(&pool, "submission-queued").await,
                &signed_in(&pool).await,
                body
            )
            .await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_jobs(&pool).await, 1);
        let release: String = sqlx::query_scalar("SELECT release FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(release, "abc123");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn precheck_is_queued_as_a_precheck(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}, "kind": "precheck"}"#;
        let courses = open_sum(&pool, "submission-precheck").await;
        let cookie = signed_in(&pool).await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, body).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_kind(&pool).await, "precheck");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn missing_kind_is_a_check(pool: PgPool) {
        let courses = open_sum(&pool, "submission-no-kind").await;
        let cookie = signed_in(&pool).await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_kind(&pool).await, "check");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn final_submission_cannot_be_requested(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}, "kind": "final"}"#;
        let courses = open_sum(&pool, "submission-final").await;
        let cookie = signed_in(&pool).await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, body).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn invalid_identifier_is_rejected(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "../sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, PathBuf::new(), &signed_in(&pool).await, body).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn blank_work_is_rejected(pool: PgPool) {
        let cookie = signed_in(&pool).await;
        for body in [
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": ""}]}}"#,
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "choice", "selected": []}}"#,
        ] {
            assert_eq!(
                post_submission(&pool, PathBuf::new(), &cookie, body).await,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{body}"
            );
        }
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn bad_paths_are_rejected(pool: PgPool) {
        let cookie = signed_in(&pool).await;
        for body in [
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "../x", "source": "x"}]}}"#,
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "/x", "source": "x"}]}}"#,
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": ".hidden", "source": "x"}]}}"#,
            r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "a.py", "source": "x"}, {"path": "A.py", "source": "x"}]}}"#,
        ] {
            assert_eq!(
                post_submission(&pool, PathBuf::new(), &cookie, body).await,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{body}"
            );
        }
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn job_keeps_its_files(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "from lib import x"}, {"path": "lib/x.py", "source": "x = 1"}]}}"#;
        let courses = open_sum(&pool, "job-keeps-files").await;
        assert_eq!(
            post_submission(&pool, courses, &signed_in(&pool).await, body).await,
            StatusCode::ACCEPTED
        );
        let kept: bool = sqlx::query_scalar(
            r#"
                SELECT work = '{"type": "code", "language_pack": "python", "files": [
                    {"path": "lib/x.py", "source": "x = 1"},
                    {"path": "main.py", "source": "from lib import x"}
                ]}'::jsonb
                FROM jobs
            "#,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(kept);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_can_be_checked(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "choice", "selected": [2, 0]}}"#;
        let courses = open_sum(&pool, "choice-checked").await;
        assert_eq!(
            post_submission(&pool, courses, &signed_in(&pool).await, body).await,
            StatusCode::ACCEPTED
        );
        let kept: bool = sqlx::query_scalar(
            r#"SELECT kind = 'check' AND work = '{"type": "choice", "selected": [2, 0]}'::jsonb FROM jobs"#,
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(kept);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_precheck_is_rejected(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "choice", "selected": [1]}, "kind": "precheck"}"#;
        let courses = open_sum(&pool, "choice-precheck").await;
        assert_eq!(
            post_submission(&pool, courses, &signed_in(&pool).await, body).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn malformed_id_is_a_bad_request(pool: PgPool) {
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, "not-a-uuid")
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_submission_is_not_found(pool: PgPool) {
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, &Uuid::nil().to_string()).await,
            (StatusCode::NOT_FOUND, String::new())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn job_records_author_and_activity(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        let cookie = signed_in_as(&pool, "etudiant2").await;
        assert_eq!(
            post_submission(
                &pool,
                open_sum(&pool, "submission-author").await,
                &cookie,
                body
            )
            .await,
            StatusCode::ACCEPTED
        );
        let recorded: (Uuid, String) = sqlx::query_as("SELECT author, activity FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap();
        let author = account(&pool, "etudiant2").await.uuid();
        assert_eq!(recorded, (author, "sum".to_string()));
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn others_submission_is_not_found(pool: PgPool) {
        let job = enqueue(&pool).await;
        let cookie = signed_in_as(&pool, "etudiant2").await;
        assert_eq!(
            get_submission(&pool, &cookie, &job.to_string()).await,
            (StatusCode::NOT_FOUND, String::new())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn queued_submission_is_waiting(pool: PgPool) {
        let job = enqueue(&pool).await;
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, &job.to_string()).await,
            (StatusCode::OK, r#"{"state":"waiting"}"#.to_string())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn hidden_wrong_format_fails(pool: PgPool) {
        let run = enqueue(&pool).await;
        judge(&pool, run, "{passed,wrong-format}").await;
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, &run.to_string()).await,
            (
                StatusCode::OK,
                r#"{"state":"done","passed":false}"#.to_string()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn judged_submission_hides_cases(pool: PgPool) {
        let failed = enqueue(&pool).await;
        judge(&pool, failed, "{passed,wrong-answer}").await;
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, &failed.to_string()).await,
            (
                StatusCode::OK,
                r#"{"state":"done","passed":false}"#.to_string()
            )
        );

        let passed = enqueue(&pool).await;
        judge(&pool, passed, "{passed,passed}").await;
        assert_eq!(
            get_submission(&pool, &signed_in(&pool).await, &passed.to_string()).await,
            (
                StatusCode::OK,
                r#"{"state":"done","passed":true}"#.to_string()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn submission_requires_session(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, PathBuf::new(), "", body).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn expired_session_is_unauthorized(pool: PgPool) {
        let cookie = signed_in(&pool).await;
        sqlx::query(
            "UPDATE sessions SET opened_at = now() - interval '2 days', expires_at = now() - interval '1 day'",
        )
        .execute(&pool).await.unwrap();

        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, PathBuf::new(), &cookie, body).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn session_cookie_is_found_among_others(pool: PgPool) {
        let cookie = format!("theme=dark; {}", signed_in(&pool).await);
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(
                &pool,
                open_sum(&pool, "submission-cookie").await,
                &cookie,
                body
            )
            .await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_jobs(&pool).await, 1);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn right_password_opens_a_session(pool: PgPool) {
        fixtures::provider(&pool).await;
        let response = sign_in_with(&pool, fixtures::directory(), RIGHT_PASSWORD).await;
        assert_eq!(response.status(), StatusCode::OK);

        let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
        let (token, attributes) = cookie
            .strip_prefix("__Host-session=")
            .and_then(|rest| rest.split_once(';'))
            .unwrap();
        assert_eq!(attributes, " Path=/; Secure; HttpOnly; SameSite=Lax");
        assert_eq!(
            session::account(&pool, token).await.unwrap(),
            Some(account(&pool, "etudiant1").await)
        );

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            body,
            r#"{"provider":"dev","subject":"etudiant1","name":"Céline Dion","email":"etudiant1@pals.ca"}"#
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn sign_in_sets_saved_theme(pool: PgPool) {
        sqlx::query("UPDATE accounts SET theme = 'dark' WHERE id = $1")
            .bind(account(&pool, "etudiant1").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let response = sign_in_with(&pool, fixtures::directory(), RIGHT_PASSWORD).await;
        let cookies: Vec<_> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .collect();
        assert_eq!(
            cookies[1],
            "__Host-theme=dark; Path=/; Secure; SameSite=Lax"
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn wrong_passwords_spend_the_budget(pool: PgPool) {
        for _ in 0..3 {
            let response = sign_in_with(&pool, fixtures::directory(), WRONG_PASSWORD).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        let response = sign_in_with(&pool, fixtures::directory(), RIGHT_PASSWORD).await;
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let wait: u64 = response.headers()[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=30 * 60).contains(&wait), "{wait}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn wrong_password_opens_no_session(pool: PgPool) {
        let response = sign_in_with(&pool, fixtures::directory(), WRONG_PASSWORD).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        assert_eq!(sessions(&pool).await, 0);
        assert_eq!(accounts(&pool).await, 0);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn enrolled_directory_forbids(pool: PgPool) {
        fixtures::provider(&pool).await;
        let directory = fixtures::directory().enrolled();
        let response = sign_in_with(&pool, directory, RIGHT_PASSWORD).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(sessions(&pool).await, 0);
        assert_eq!(accounts(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL and LDAP"]
    async fn sign_ins_share_one_account(pool: PgPool) {
        fixtures::provider(&pool).await;
        for _ in 0..2 {
            let response = sign_in_with(&pool, fixtures::directory(), RIGHT_PASSWORD).await;
            assert_eq!(response.status(), StatusCode::OK);
        }
        assert_eq!(sessions(&pool).await, 2);
        assert_eq!(accounts(&pool).await, 1);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn submit_to_closed_is_forbidden(pool: PgPool) {
        schedule_sum(&pool, "-2 hours", Some("-1 hour")).await;
        let courses = published_courses("submission-closed");
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, courses, &signed_in(&pool).await, body).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn read_only_shows_after_close(pool: PgPool) {
        schedule_sum(&pool, "-2 hours", Some("-1 hour")).await;
        let courses = published_courses("submission-read-only");
        let activity = courses.join("log200/releases/abc123/activities/sum.toml");
        fs::write(activity, format!("after_close = \"read-only\"\n{PRACTICE}")).unwrap();
        let cookie = signed_in(&pool).await;
        let (status, _) = get_statement(&pool, courses.clone(), &cookie, "sum").await;
        assert_eq!(status, StatusCode::OK);
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, courses, &cookie, body).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn submit_to_unpublished_is_not_found(pool: PgPool) {
        let courses = published_courses("submission-unpublished");
        sqlx::query("INSERT INTO schedules (space, activity, opens_at) VALUES ('log200', 'missing', now() - interval '1 hour')")
            .execute(&pool)
            .await
            .unwrap();
        let body = r#"{"space": "log200", "activity": "missing", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}}"#;
        assert_eq!(
            post_submission(&pool, courses, &signed_in(&pool).await, body).await,
            StatusCode::NOT_FOUND
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn sign_out_closes_only_its_session(pool: PgPool) {
        let leaving = signed_in(&pool).await;
        let staying = signed_in_as(&pool, "etudiant2").await;
        assert_eq!(
            sign_out_with(&pool, &leaving).await.status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(sessions(&pool).await, 1);

        let nil = Uuid::nil().to_string();
        assert_eq!(
            get_submission(&pool, &leaving, &nil).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            get_submission(&pool, &staying, &nil).await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn signing_out_twice_is_no_content(pool: PgPool) {
        let cookie = signed_in(&pool).await;
        sign_out_with(&pool, &cookie).await;
        assert_eq!(
            sign_out_with(&pool, &cookie).await.status(),
            StatusCode::NO_CONTENT
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn new_submission_replaces_waiting(pool: PgPool) {
        let previous = enqueue(&pool).await;
        let cookie = signed_in(&pool).await;
        let courses = open_sum(&pool, "submission-replaces").await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(
            get_submission(&pool, &cookie, &previous.to_string()).await,
            (StatusCode::OK, r#"{"state":"replaced"}"#.to_string())
        );
        assert_eq!(waiting_jobs(&pool).await, 1);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn new_submission_keeps_a_waiting_final(pool: PgPool) {
        sqlx::query(
            r#"
                INSERT INTO jobs (contract, release, kind, space, activity, exercise, work, author)
                VALUES (1, 'abc123', 'final', 'log200', 'other', 'other', '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(0)"}]}', $1)
            "#,
        )
        .bind(account(&pool, "etudiant1").await.uuid())
        .execute(&pool)
        .await
        .unwrap();
        let cookie = signed_in(&pool).await;
        let courses = open_sum(&pool, "submission-keeps-final").await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_jobs(&pool).await, 2);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn running_submission_is_not_replaced(pool: PgPool) {
        let previous = enqueue(&pool).await;
        sqlx::query("SELECT id FROM claim_job()")
            .execute(&pool)
            .await
            .unwrap();
        let cookie = signed_in(&pool).await;
        let courses = open_sum(&pool, "submission-running").await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(
            get_submission(&pool, &cookie, &previous.to_string()).await,
            (StatusCode::OK, r#"{"state":"running"}"#.to_string())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn others_waiting_run_stays(pool: PgPool) {
        enqueue(&pool).await;
        let cookie = signed_in_as(&pool, "etudiant2").await;
        let courses = open_sum(&pool, "submission-other-student").await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::ACCEPTED
        );
        assert_eq!(waiting_jobs(&pool).await, 2);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn catalog_lists_open_and_locked(pool: PgPool) {
        sqlx::query("INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200', 'sum', '2000-01-01T00:00:00Z', NULL)")
            .execute(&pool)
            .await
            .unwrap();
        let courses = published_courses("catalog");
        fs::create_dir_all(courses.join("log200/releases/abc123/exercises/product")).unwrap();
        let product = "title = \"Produit\"\n[[slots]]\npool = [\"product\"]\n";
        fs::write(
            courses.join("log200/releases/abc123/activities/product.toml"),
            product,
        )
        .unwrap();

        let router = app(pool.clone(), Directory::unreachable(), courses);
        let cookie = signed_in(&pool).await;
        assert_eq!(
            fetch(router, &cookie, "/spaces/log200/activities").await,
            (
                StatusCode::OK,
                concat!(
                    r#"[{"id":"product","title":"Produit","open":false,"access":null,"opens_at":null,"closes_at":null},"#,
                    r#"{"id":"sum","title":"Somme","open":true,"access":"write","opens_at":"2000-01-01T00:00:00Z","closes_at":null}]"#
                )
                .to_string()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn catalog_tells_read_only(pool: PgPool) {
        schedule_sum(&pool, "-2 hours", Some("-1 hour")).await;
        let courses = published_courses("catalog-read-only");
        let activity = courses.join("log200/releases/abc123/activities/sum.toml");
        fs::write(activity, format!("after_close = \"read-only\"\n{PRACTICE}")).unwrap();
        let router = app(pool.clone(), Directory::unreachable(), courses);
        let (status, body) =
            fetch(router, &signed_in(&pool).await, "/spaces/log200/activities").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(r#""open":false,"access":"read""#), "{body}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn catalog_requires_session(pool: PgPool) {
        let router = app(
            pool,
            Directory::unreachable(),
            published_courses("catalog-anonymous"),
        );
        assert_eq!(
            fetch(router, "", "/spaces/log200/activities").await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn statement_requires_role(pool: PgPool) {
        let courses = open_sum(&pool, "role-statement").await;
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        assert_eq!(
            get_statement(&pool, courses, &cookie, "sum").await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn role_elsewhere_is_forbidden(pool: PgPool) {
        give_role(&pool, "log121", "visiteur").await;
        let courses = open_sum(&pool, "role-other-space").await;
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        assert_eq!(
            get_statement(&pool, courses, &cookie, "sum").await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn submission_requires_role(pool: PgPool) {
        let courses = open_sum(&pool, "role-submission").await;
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, SUM).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(waiting_jobs(&pool).await, 0);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn draft_requires_role(pool: PgPool) {
        let courses = open_sum(&pool, "role-draft").await;
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        let write = r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#;
        assert_eq!(
            put_draft(&pool, courses.clone(), &cookie, write).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            get_draft(&pool, courses, &cookie).await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn catalog_requires_role(pool: PgPool) {
        let courses = open_sum(&pool, "role-catalog").await;
        let router = app(pool.clone(), Directory::unreachable(), courses);
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        assert_eq!(
            fetch(router, &cookie, "/spaces/log200/activities").await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn role_without_run_is_forbidden(pool: PgPool) {
        sqlx::query("INSERT INTO roles VALUES ('log200', 'observer', 3)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO member_roles VALUES ('log200', $1, 'observer')")
            .bind(account(&pool, "visiteur").await.uuid())
            .execute(&pool)
            .await
            .unwrap();
        let courses = open_sum(&pool, "role-no-run").await;
        let cookie = signed_in_without_role(&pool, "visiteur").await;
        assert_eq!(
            get_statement(&pool, courses, &cookie, "sum").await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn owner_needs_no_role(pool: PgPool) {
        let token = crate::fixtures::owner_token(&pool).await;
        let cookie = format!("{}={token}", session::COOKIE);
        let courses = open_sum(&pool, "role-owner").await;
        assert_eq!(
            get_statement(&pool, courses, &cookie, "sum").await,
            (StatusCode::OK, "# Somme".to_owned())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unknown_course_is_not_found(pool: PgPool) {
        // A role but no release, so its course is not published
        give_role(&pool, "log121", "etudiant1").await;
        let router = app(
            pool.clone(),
            Directory::unreachable(),
            published_courses("catalog-unknown"),
        );
        assert_eq!(
            fetch(router, &signed_in(&pool).await, "/spaces/log121/exercises")
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn history_lists_own_runs_newest_first(pool: PgPool) {
        let older = enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T08:00:00Z").await;
        judge(&pool, older, "{passed,wrong-answer}").await;
        let newer = enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T09:00:00Z").await;

        assert_eq!(
            get_history(&pool, &signed_in(&pool).await).await,
            (
                StatusCode::OK,
                format!(
                    concat!(
                        r#"[{{"id":"{newer}","kind":"check","state":"waiting","enqueued_at":"2026-01-01T09:00:00Z"}},"#,
                        r#"{{"id":"{older}","kind":"check","state":"done","passed":false,"enqueued_at":"2026-01-01T08:00:00Z"}}]"#
                    ),
                    newer = newer,
                    older = older
                )
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn history_is_per_student_and_exercise(pool: PgPool) {
        sqlx::query(
            r#"
                INSERT INTO jobs (contract, release, space, activity, exercise, work, author)
                VALUES (1, 'abc123', 'log200', 'weekly', 'sum', '{"type":"choice","selected":[1]}', $1)
            "#,
        )
        .bind(account(&pool, "etudiant1").await.uuid())
        .execute(&pool)
        .await
        .unwrap();
        enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        enqueue_at(&pool, "etudiant1", "product", "2026-01-01T08:00:00Z").await;
        assert_eq!(
            get_history(&pool, &signed_in(&pool).await).await,
            (StatusCode::OK, "[]".to_string())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn history_says_which_kind_each_run_is(pool: PgPool) {
        let body = r#"{"space": "log200", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": "print(0)"}]}, "kind": "precheck"}"#;
        let courses = open_sum(&pool, "history-kind").await;
        let cookie = signed_in(&pool).await;
        assert_eq!(
            post_submission(&pool, courses, &cookie, body).await,
            StatusCode::ACCEPTED
        );

        let (status, history) = get_history(&pool, &cookie).await;

        assert_eq!(status, StatusCode::OK);
        assert!(history.contains(r#""kind":"precheck""#), "{history}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_check_shows_if_right(pool: PgPool) {
        let wrong = enqueue_choice_at(&pool, "2026-01-01T08:00:00Z").await;
        score(&pool, wrong, 50).await;
        let right = enqueue_choice_at(&pool, "2026-01-01T09:00:00Z").await;
        score(&pool, right, 100).await;

        assert_eq!(
            get_history(&pool, &signed_in(&pool).await).await,
            (
                StatusCode::OK,
                format!(
                    concat!(
                        r#"[{{"id":"{right}","kind":"check","state":"done","passed":true,"enqueued_at":"2026-01-01T09:00:00Z"}},"#,
                        r#"{{"id":"{wrong}","kind":"check","state":"done","passed":false,"enqueued_at":"2026-01-01T08:00:00Z"}}]"#
                    ),
                    right = right,
                    wrong = wrong
                )
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn a_final_submission_is_not_a_run(pool: PgPool) {
        let cookie = signed_in(&pool).await;
        let id = enqueue(&pool).await;
        sqlx::query("UPDATE jobs SET kind = 'final' WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let (status, _) = get_submission(&pool, &cookie, &id.to_string()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(get_history(&pool, &cookie).await.1, "[]");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn history_requires_session(pool: PgPool) {
        assert_eq!(get_history(&pool, "").await.0, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_start_with_latest_runs(pool: PgPool) {
        enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T08:00:00Z").await;
        let newer = enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T09:00:00Z").await;
        let product = enqueue_at(&pool, "etudiant1", "product", "2026-01-01T08:00:00Z").await;
        enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T10:00:00Z").await;

        let (status, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        assert_eq!(status, StatusCode::OK);
        // Ordered by space, then exercise, so product comes before sum
        assert_eq!(
            events.next().await,
            Some(format!(
                r#"{{"id":"{product}","kind":"check","state":"waiting","enqueued_at":"2026-01-01T08:00:00Z"}}"#
            ))
        );
        assert_eq!(
            events.next().await,
            Some(format!(
                r#"{{"id":"{newer}","kind":"check","state":"waiting","enqueued_at":"2026-01-01T09:00:00Z"}}"#
            ))
        );
        assert_eq!(events.next().await, None);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_follow_own_runs_only(pool: PgPool) {
        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        listening(&pool).await;

        let mine = enqueue(&pool).await;
        let next = events.next().await.unwrap();
        assert!(next.contains(&format!(
            r#""id":"{mine}","kind":"check","state":"waiting""#
        )));

        judge(&pool, mine, "{passed}").await;
        let mut next = events.next().await.unwrap();
        while next.contains(r#""state":"running""#) {
            next = events.next().await.unwrap();
        }
        assert!(next.contains(&format!(
            r#""id":"{mine}","kind":"check","state":"done","passed":true"#
        )));

        enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        let second = enqueue_at(&pool, "etudiant1", "product", "2026-01-01T08:00:00Z").await;
        let next = loop {
            let next = events.next().await.unwrap();
            if !next.contains(&mine.to_string()) {
                break next;
            }
        };
        assert!(next.contains(&second.to_string()), "{next}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_end_once_revoked(pool: PgPool) {
        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        listening(&pool).await;

        sqlx::query("DELETE FROM sessions")
            .execute(&pool)
            .await
            .unwrap();
        enqueue(&pool).await;
        assert!(events.ended().await);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_send_own_cases(pool: PgPool) {
        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        listening(&pool).await;

        let theirs = enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        let mine = enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T09:00:00Z").await;
        claim(&pool).await;
        claim(&pool).await;
        report(&pool, theirs, 0, "passed", "5\n").await;
        report(&pool, mine, 0, "wrong-answer", "3\n").await;

        assert_eq!(
            events.next_of("case").await,
            Some(format!(
                r#"{{"run":"{mine}","position":0,"kind":"output","verdict":"wrong-answer","actual":"3\n","truncated":false}}"#
            ))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_replay_cases(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim(&pool).await;
        report(&pool, job, 0, "passed", "5\n").await;
        report(&pool, job, 1, "timed-out", "").await;

        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        assert_eq!(
            events.next_of("case").await,
            Some(format!(
                r#"{{"run":"{job}","position":0,"kind":"output","verdict":"passed","actual":"5\n","truncated":false}}"#
            ))
        );
        assert_eq!(
            events.next_of("case").await,
            Some(format!(
                r#"{{"run":"{job}","position":1,"kind":"output","verdict":"timed-out","actual":"","truncated":false}}"#
            ))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_replay_tests(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim(&pool).await;
        report_test(&pool, job, 0, "test_add", "Expected 7 Was 0").await;
        report_test(&pool, job, 1, "test_sub", "").await;

        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        assert_eq!(
            events.next_of("case").await,
            Some(format!(
                r#"{{"run":"{job}","position":0,"kind":"test","name":"test_add","verdict":"failed","message":"Expected 7 Was 0"}}"#
            ))
        );
        assert_eq!(
            events.next_of("case").await,
            Some(format!(
                r#"{{"run":"{job}","position":1,"kind":"test","name":"test_sub","verdict":"passed"}}"#
            ))
        );
    }

    async fn report_build(pool: &PgPool, job: Uuid, outcome: &str, diagnostics: Option<&str>) {
        let reported: bool =
            sqlx::query_scalar("SELECT report_build($1, $2::build_outcome, $3, $4)")
                .bind(job)
                .bind(outcome)
                .bind(diagnostics)
                .bind(diagnostics.map(|_| false))
                .fetch_one(pool)
                .await
                .unwrap();
        assert!(reported);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_send_own_build(pool: PgPool) {
        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        listening(&pool).await;

        let theirs = enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        let mine = enqueue_at(&pool, "etudiant1", "sum", "2026-01-01T09:00:00Z").await;
        claim(&pool).await;
        claim(&pool).await;
        report_build(&pool, theirs, "built", Some("")).await;
        report_build(&pool, mine, "failed", Some("main.c:3: error")).await;

        assert_eq!(
            events.next_of("build").await,
            Some(format!(
                r#"{{"run":"{mine}","outcome":"failed","diagnostics":"main.c:3: error","truncated":false}}"#
            ))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_replay_build(pool: PgPool) {
        let job = enqueue(&pool).await;
        claim(&pool).await;
        report_build(&pool, job, "timed-out", None).await;

        let (_, mut events) = Events::open(&pool, &signed_in(&pool).await).await;
        assert_eq!(
            events.next_of("build").await,
            Some(format!(r#"{{"run":"{job}","outcome":"timed-out"}}"#))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn others_build_is_not_found(pool: PgPool) {
        let theirs = enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        claim(&pool).await;
        report_build(&pool, theirs, "built", Some("")).await;

        let other = account(&pool, "etudiant1").await;
        let author = account(&pool, "etudiant2").await;
        assert_eq!(builds::one(&pool, theirs, other).await, Ok(None));
        assert!(builds::one(&pool, theirs, author).await.unwrap().is_some());
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn others_cases_are_not_found(pool: PgPool) {
        let theirs = enqueue_at(&pool, "etudiant2", "sum", "2026-01-01T08:00:00Z").await;
        claim(&pool).await;
        report(&pool, theirs, 0, "passed", "5\n").await;

        let other = account(&pool, "etudiant1").await;
        let author = account(&pool, "etudiant2").await;
        assert_eq!(cases::one(&pool, theirs, 0, other).await, Ok(None));
        assert!(
            cases::one(&pool, theirs, 0, author)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn events_require_session(pool: PgPool) {
        assert_eq!(Events::open(&pool, "").await.0, StatusCode::UNAUTHORIZED);
    }

    async fn put_draft(
        pool: &PgPool,
        courses: PathBuf,
        cookie: &str,
        body: impl Into<Body>,
    ) -> (StatusCode, String) {
        let request = Request::put("/spaces/log200/activities/sum/exercises/sum/draft")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookie)
            .body(body.into())
            .unwrap();
        let router = app(pool.clone(), Directory::unreachable(), courses);
        read(router.oneshot(request).await.unwrap()).await
    }

    async fn get_draft(pool: &PgPool, courses: PathBuf, cookie: &str) -> (StatusCode, String) {
        let router = app(pool.clone(), Directory::unreachable(), courses);
        fetch(
            router,
            cookie,
            "/spaces/log200/activities/sum/exercises/sum/draft",
        )
        .await
    }

    fn answer(status: StatusCode, body: &str) -> (StatusCode, String) {
        (status, body.to_string())
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn no_draft_yet_is_revision_zero(pool: PgPool) {
        let courses = open_sum(&pool, "draft-none").await;
        assert_eq!(
            get_draft(&pool, courses, &signed_in(&pool).await).await,
            answer(StatusCode::OK, r#"{"revision":0,"work":null}"#)
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn a_saved_draft_is_read_back(pool: PgPool) {
        let courses = open_sum(&pool, "draft-saved").await;
        let cookie = signed_in(&pool).await;
        let first = r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#;
        let second = r#"{"base":1,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(2)"}]}}"#;
        assert_eq!(
            put_draft(&pool, courses.clone(), &cookie, first).await,
            answer(StatusCode::OK, r#"{"revision":1}"#)
        );
        assert_eq!(
            put_draft(&pool, courses.clone(), &cookie, second).await,
            answer(StatusCode::OK, r#"{"revision":2}"#)
        );
        assert_eq!(
            get_draft(&pool, courses, &cookie).await,
            answer(
                StatusCode::OK,
                r#"{"revision":2,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(2)"}]}}"#
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn a_stale_write_gets_the_current_draft(pool: PgPool) {
        let courses = open_sum(&pool, "draft-stale").await;
        let cookie = signed_in(&pool).await;
        put_draft(
            &pool,
            courses.clone(),
            &cookie,
            r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#,
        )
        .await;
        assert_eq!(
            put_draft(
                &pool,
                courses.clone(),
                &cookie,
                r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(2)"}]}}"#
            )
            .await,
            answer(
                StatusCode::CONFLICT,
                r#"{"revision":1,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#
            )
        );
        assert_eq!(
            get_draft(&pool, courses, &cookie).await,
            answer(
                StatusCode::OK,
                r#"{"revision":1,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn replayed_write_is_acknowledged(pool: PgPool) {
        let courses = open_sum(&pool, "draft-replayed").await;
        let cookie = signed_in(&pool).await;
        let write = r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#;
        for _ in 0..2 {
            assert_eq!(
                put_draft(&pool, courses.clone(), &cookie, write).await,
                answer(StatusCode::OK, r#"{"revision":1}"#)
            );
        }
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn racing_writes_apply_once(pool: PgPool) {
        let courses = open_sum(&pool, "draft-race").await;
        let cookie = signed_in(&pool).await;
        let (first, second) = tokio::join!(
            put_draft(
                &pool,
                courses.clone(),
                &cookie,
                r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#
            ),
            put_draft(
                &pool,
                courses.clone(),
                &cookie,
                r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(2)"}]}}"#
            ),
        );
        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn drafts_are_per_student(pool: PgPool) {
        let courses = open_sum(&pool, "draft-own").await;
        let mine = signed_in_as(&pool, "etudiant1").await;
        put_draft(
            &pool,
            courses.clone(),
            &mine,
            r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#,
        )
        .await;
        assert_eq!(
            get_draft(&pool, courses, &signed_in_as(&pool, "etudiant2").await).await,
            answer(StatusCode::OK, r#"{"revision":0,"work":null}"#)
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn renamed_person_keeps_draft(pool: PgPool) {
        let courses = open_sum(&pool, "draft-renamed").await;
        let write = r#"{"base":0,"work":{"type":"choice","selected":[1]}}"#;
        put_draft(&pool, courses.clone(), &signed_in(&pool).await, write).await;
        sqlx::query("UPDATE identities SET subject = 'nouveau1' WHERE subject = 'etudiant1'")
            .execute(&pool)
            .await
            .unwrap();
        let renamed = signed_in_without_role(&pool, "nouveau1").await;
        assert_eq!(
            get_draft(&pool, courses, &renamed).await,
            answer(
                StatusCode::OK,
                r#"{"revision":1,"work":{"type":"choice","selected":[1]}}"#
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn contest_draft_is_not_exercise_draft(pool: PgPool) {
        let courses = open_sum(&pool, "draft-activity").await;
        let cookie = signed_in(&pool).await;
        sqlx::query(
            r#"
                INSERT INTO drafts (author, space, activity, exercise, revision, work)
                VALUES ($1, 'log200', 'weekly', 'sum', 3, '{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(3)"}]}')
            "#,
        )
        .bind(account(&pool, "etudiant1").await.uuid())
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            get_draft(&pool, courses.clone(), &cookie).await,
            answer(StatusCode::OK, r#"{"revision":0,"work":null}"#)
        );
        assert_eq!(
            put_draft(
                &pool,
                courses,
                &cookie,
                r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#
            )
            .await,
            answer(StatusCode::OK, r#"{"revision":1}"#)
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn draft_of_closed_is_forbidden(pool: PgPool) {
        schedule_sum(&pool, "-2 hours", Some("-1 hour")).await;
        let courses = published_courses("draft-closed");
        let cookie = signed_in(&pool).await;
        let write = r#"{"base":0,"work":{"type":"code","language_pack":"python","files":[{"path":"main.py","source":"print(1)"}]}}"#;
        assert_eq!(
            put_draft(&pool, courses.clone(), &cookie, write).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            get_draft(&pool, courses, &cookie).await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn an_oversized_draft_is_rejected(pool: PgPool) {
        let courses = open_sum(&pool, "draft-oversized").await;
        let write = format!(
            r#"{{"base":0,"work":{{"type":"code","language_pack":"python","files":[{{"path":"main.py","source":"{}"}}]}}}}"#,
            "x".repeat(contracts::MAX_SOURCE + 1)
        );
        assert_eq!(
            put_draft(&pool, courses, &signed_in(&pool).await, write)
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn choice_draft_is_kept(pool: PgPool) {
        let courses = open_sum(&pool, "draft-choice").await;
        let cookie = signed_in(&pool).await;
        let choice = r#"{"type":"choice","selected":[0,2]}"#;
        assert_eq!(
            put_draft(
                &pool,
                courses.clone(),
                &cookie,
                format!(r#"{{"base":0,"work":{choice}}}"#)
            )
            .await,
            answer(StatusCode::OK, r#"{"revision":1}"#)
        );
        assert_eq!(
            get_draft(&pool, courses, &cookie).await,
            answer(
                StatusCode::OK,
                &format!(r#"{{"revision":1,"work":{choice}}}"#)
            )
        );
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn purge_starts_at_once(pool: PgPool) {
        fixtures::token(&pool, "etudiant1").await;
        sqlx::query("UPDATE sessions SET opened_at = now() - interval '13 hours', expires_at = now() - interval '1 hour'")
            .execute(&pool)
            .await
            .unwrap();
        let purging = tokio::spawn(purge(pool.clone(), None));
        let emptied = async {
            while sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions")
                .fetch_one(&pool)
                .await
                .unwrap()
                > 0
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let outcome = tokio::time::timeout(Duration::from_secs(5), emptied).await;
        purging.abort();
        assert!(outcome.is_ok(), "the expired session is still there");
    }
}
