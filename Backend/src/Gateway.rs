use crate::{
    ApiError, ApiResult, App,
    Auth::{Proof, Start},
};
use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Path, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bedboard_shared::{
    Sessions::{
        Client, Code, Credentials, DigestOf, Pair, PlayerStats, ACCESS_SECONDS, CHALLENGE_SECONDS, PAIR_SECONDS,
        SESSION_SECONDS,
    },
    Stats::TTL,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

type Service = Arc<App>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (Status, Message) = match self {
            Self::Bad => (StatusCode::BAD_REQUEST, "Invalid request"),
            Self::Invalid => (StatusCode::UNAUTHORIZED, "Sign in again"),
            Self::Denied => (StatusCode::FORBIDDEN, "Permission denied"),
            Self::Missing => (StatusCode::NOT_FOUND, "Profile unavailable"),
            Self::Limited(_) => (StatusCode::TOO_MANY_REQUESTS, "Try again later"),
            Self::Disabled => (StatusCode::SERVICE_UNAVAILABLE, "Statistics unavailable"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "Service unavailable"),
        };
        let mut Result = (Status, Json(json!({"Error":Message}))).into_response();
        if let Self::Limited(Delay) = self {
            Result
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(Delay));
        }
        Result
    }
}

fn One<'a>(Headers: &'a HeaderMap, Name: &str) -> Option<&'a str> {
    let mut Values = Headers.get_all(Name).iter();
    let Text = Values.next()?.to_str().ok()?;
    if Values.next().is_some() {
        None
    } else {
        Some(Text)
    }
}

pub(crate) fn Bearer(Headers: &HeaderMap) -> ApiResult<&str> {
    One(Headers, "authorization")
        .and_then(|V| V.strip_prefix("Bearer "))
        .filter(|S| Code(S))
        .ok_or(ApiError::Invalid)
}

fn Address(Proxy: Option<IpAddr>, Peer: IpAddr, Headers: &HeaderMap) -> ApiResult<IpAddr> {
    match Proxy {
        Some(Expected) if Expected == Peer => One(Headers, "x-real-ip")
            .and_then(|Ip| Ip.parse::<IpAddr>().ok())
            .map(|Ip| Ip.to_canonical())
            .ok_or(ApiError::Denied),
        None if Peer.is_loopback() => Ok(Peer),
        _ => Err(ApiError::Denied),
    }
}

async fn Dispatch(App: &App, Req: Request, Next: Next) -> ApiResult<Response> {
    let Peer = Req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .ok_or(ApiError::Denied)?
        .0
        .ip();
    let Ip = Address(App.Proxy, Peer, Req.headers())?;
    let Client = DigestOf(&Ip.to_string());
    App.Cache.Limit("gateway", 6000, 60).await?;
    App.Cache.Limit(&format!("ip:{Client}"), 180, 60).await?;
    let Library = Req.uri().path() == "/v1/library";
    if Req.uri().query().is_some()
        || !(matches!(*Req.method(), Method::POST | Method::GET) || Library && *Req.method() == Method::DELETE)
    {
        return Err(ApiError::Bad);
    }
    if Req.uri().path().starts_with("/v1/auth/") {
        App.Cache.Limit(&format!("auth:{Client}"), 30, 60).await?;
    }
    let NeedsBody =
        *Req.method() == Method::POST && !matches!(Req.uri().path(), "/v1/auth/refresh" | "/v1/auth/logout");
    let (Parts, Body) = Req.into_parts();
    let Bytes = to_bytes(
        Body,
        if Library {
            bedboard_shared::Library::MAX_LIBRARY_BYTES
        } else {
            2048
        },
    )
    .await
    .map_err(|_| ApiError::Bad)?;
    if NeedsBody == Bytes.is_empty() {
        return Err(ApiError::Bad);
    }
    let Result = Next.run(Request::from_parts(Parts, Body::from(Bytes))).await;
    // Never return extractor diagnostics (they can include submitted values).
    if matches!(Result.status().as_u16(), 400 | 405 | 413 | 415 | 422) {
        return Err(ApiError::Bad);
    }
    Ok(Result)
}

async fn Guard(State(App): State<Service>, Req: Request, Next: Next) -> Response {
    let mut Result = match App.Slots.try_acquire() {
        Err(_) => ApiError::Limited(1).into_response(),
        Ok(_Slot) => match tokio::time::timeout(Duration::from_secs(13), Dispatch(&App, Req, Next)).await {
            Ok(Ok(Reply)) => Reply,
            Ok(Err(E)) => E.into_response(),
            Err(_) => ApiError::Unavailable.into_response(),
        },
    };
    let Status = Result.status();
    App.Audit.Observe(Status.as_u16());
    Result
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Result
        .headers_mut()
        .insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    Result
}

async fn Config(State(App): State<Service>) -> Json<Value> {
    Json(
        json!({"Version":1,"StatsEnabled":App.Enabled(),"Signals":App.Signals,"LibraryEnabled":App.Library,
        "ChallengeSeconds":CHALLENGE_SECONDS,"PairSeconds":PAIR_SECONDS,"AccessSeconds":ACCESS_SECONDS,
        "SessionSeconds":SESSION_SECONDS,"CacheSeconds":TTL,"LookupsPerMinute":20}),
    )
}
async fn Challenge(State(App): State<Service>, Json(Req): Json<Start>) -> ApiResult<Json<Value>> {
    Ok(Json(App.Challenge(Req).await?))
}
async fn Verify(State(App): State<Service>, Json(Proof): Json<Proof>) -> ApiResult<Json<Value>> {
    Ok(Json(App.Verify(Proof).await?))
}
async fn PairDesktop(State(App): State<Service>, Json(Pair): Json<Pair>) -> ApiResult<Json<Credentials>> {
    Ok(Json(App.Pair(Pair).await?))
}
async fn Refresh(State(App): State<Service>, Headers: HeaderMap) -> ApiResult<Json<Credentials>> {
    Ok(Json(App.Rotate(Bearer(&Headers)?).await?))
}
async fn Logout(State(App): State<Service>, Headers: HeaderMap) -> ApiResult<StatusCode> {
    App.Revoke(Bearer(&Headers)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn Session(State(App): State<Service>, Headers: HeaderMap) -> ApiResult<Json<Value>> {
    let User = App.Authorize(Bearer(&Headers)?, None).await?;
    let mut Scopes = vec!["session:read"];
    match User.Client {
        Client::Desktop if App.Enabled() => Scopes.push("stats:read"),
        Client::Link if App.Signals => Scopes.extend(["presence:write", "match:write"]),
        _ => {}
    }
    if App.Library && User.Client == Client::Desktop {
        Scopes.extend(["library:read", "library:write"]);
    }
    let mut Data = json!({"Account":User.Account,"Client":User.Client,"Scopes":Scopes,"SessionRemaining":User.Remaining,
         "StatsEnabled":App.Enabled()});
    if App.Signals && User.Client == Client::Desktop {
        for Part in ["Presence", "Phase"] {
            Data[Part] = json!(
                App.Cache
                    .Read(&format!("signal:{}:{Part}", User.Session), false)
                    .await?
            );
        }
    }
    Ok(Json(Data))
}

async fn Player(
    State(App): State<Service>,
    Headers: HeaderMap,
    Path(Id): Path<String>,
) -> ApiResult<Json<PlayerStats>> {
    let Token = Bearer(&Headers)?;
    let User = App.Authorize(Token, Some(Client::Desktop)).await?;
    let Name = One(&Headers, "x-bedboard-player").ok_or(ApiError::Bad)?;
    App.Cache
        .Limit(&format!("account:{}", DigestOf(&User.Account)), 20, 60)
        .await?;
    let Stats = App.Lookup(&Id, Name).await?;
    // Recheck after a potentially slow upstream call so logout wins.
    App.Authorize(Token, Some(Client::Desktop)).await?;
    Ok(Json(Stats))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Presence {
    Connected: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    Phase: Phase,
}

#[derive(Deserialize)]
enum Phase {
    Started,
    Ended,
}

async fn Signal(App: &App, Headers: &HeaderMap, Part: &str, Value: &str) -> ApiResult<StatusCode> {
    let User = App.Authorize(Bearer(Headers)?, Some(Client::Link)).await?;
    if !App.Signals {
        return Err(ApiError::Denied);
    }
    App.Cache.Limit(&format!("signal:{}", User.Session), 12, 60).await?;
    App.Cache
        .Write(&format!("signal:{}:{Part}", User.Session), Value, 75, false)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn Update(
    State(App): State<Service>,
    Headers: HeaderMap,
    Json(Body): Json<Presence>,
) -> ApiResult<StatusCode> {
    Signal(
        &App,
        &Headers,
        "Presence",
        if Body.Connected { "Connected" } else { "Disconnected" },
    )
    .await
}
async fn Match(State(App): State<Service>, Headers: HeaderMap, Json(Body): Json<Event>) -> ApiResult<StatusCode> {
    Signal(
        &App,
        &Headers,
        "Phase",
        match Body.Phase {
            Phase::Started => "Started",
            Phase::Ended => "Ended",
        },
    )
    .await
}

pub fn Routes(App: Service) -> Router {
    Router::new()
        .route("/v1/config", get(Config))
        .route("/v1/auth/challenge", post(Challenge))
        .route("/v1/auth/verify", post(Verify))
        .route("/v1/auth/pair", post(PairDesktop))
        .route("/v1/auth/refresh", post(Refresh))
        .route("/v1/auth/logout", post(Logout))
        .route("/v1/session", get(Session))
        .route("/v1/player/{uuid}", get(Player))
        .route(
            "/v1/library",
            get(crate::Library::Download)
                .post(crate::Library::Upload)
                .delete(crate::Library::Delete),
        )
        .route("/v1/presence", post(Update))
        .route("/v1/match/events", post(Match))
        .fallback(|| async { ApiError::Bad })
        .layer(middleware::from_fn_with_state(App.clone(), Guard))
        .with_state(App)
}
