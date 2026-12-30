#![allow(non_snake_case)]
mod Auth;
mod Config;
mod Gateway;
mod Library;
mod Profiles;
mod Sessions;
mod Store;
#[cfg(test)]
mod Tests;
mod Upstream;

use bedboard_shared::Sessions::{DigestOf, Random};
use std::{
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::Semaphore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ApiError {
    Bad,
    Invalid,
    Denied,
    Missing,
    Limited(u32),
    Disabled,
    Unavailable,
}

type ApiResult<T> = Result<T, ApiError>;
impl From<deadpool_postgres::PoolError> for ApiError {
    fn from(_: deadpool_postgres::PoolError) -> Self {
        Self::Unavailable
    }
}
impl From<tokio_postgres::Error> for ApiError {
    fn from(_: tokio_postgres::Error) -> Self {
        Self::Unavailable
    }
}
impl From<redis::RedisError> for ApiError {
    fn from(_: redis::RedisError) -> Self {
        Self::Unavailable
    }
}

fn Issue() -> ApiResult<String> {
    Random().ok_or(ApiError::Unavailable)
}

#[derive(Default)]
struct Audit([AtomicU64; 5]);
impl Audit {
    fn Observe(&self, Status: u16) {
        let Index = match Status {
            200..=299 => 0,
            401 | 403 => 1,
            429 => 2,
            500..=599 => 3,
            _ => 4,
        };
        self.0[Index].fetch_add(1, Ordering::Relaxed);
    }
    fn Report(&self) {
        let [Accepted, Denied, Limited, Error, Other] =
            std::array::from_fn(|I| self.0[I].swap(0, Ordering::Relaxed));
        if Accepted + Denied + Limited + Error + Other > 0 {
            eprintln!("[Bedboard:Gateway] accepted={Accepted} denied={Denied} limited={Limited} unavailable={Error} other={Other}");
        }
    }
}

struct App {
    Host: String,
    Proxy: Option<IpAddr>,
    Db: deadpool_postgres::Pool,
    Cache: Store::Store,
    Source: Upstream::Source,
    Budget: u32,
    Signals: bool,
    Library: bool,
    Slots: Semaphore,
    Audit: Audit,
}

impl App {
    fn Enabled(&self) -> bool {
        self.Budget > 0
    }
}

async fn Shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut Term) = signal(SignalKind::terminate()) {
            tokio::select! {_ = Term.recv()=>{}, _ = tokio::signal::ctrl_c()=>{}}
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

async fn Serve() -> Result<(), &'static str> {
    let Config = Config::Config::Read().map_err(|_| "Invalid service configuration")?;
    let Source = Upstream::Source::New(Config.Key.as_ref()).map_err(|_| "Cannot initialize HTTPS")?;
    let Db = Config
        .Database()
        .await
        .map_err(|_| "Database unavailable or schema update failed")?;
    let Prefix = format!("bedboard:v1:{}", DigestOf(&Config.Host));
    let Cache = Store::Store::Connect(&Config.Redis, Prefix)
        .await
        .map_err(|_| "Redis unavailable")?;
    let App = Arc::new(App {
        Host: Config.Host.clone(),
        Proxy: Config.Proxy,
        Db,
        Cache,
        Source,
        Budget: Config.Budget,
        Signals: Config.Signals,
        Library: Config.Library,
        Slots: Semaphore::new(96),
        Audit: Audit::default(),
    });
    let Listener = TcpListener::bind(Config.Bind)
        .await
        .map_err(|_| "Cannot bind the private listener")?;
    drop(Config);
    let Tasks = App.clone();
    let Maintenance = tokio::spawn(async move {
        let mut Clock = tokio::time::interval(Duration::from_secs(60));
        loop {
            Clock.tick().await;
            Tasks.Audit.Report();
            if Tasks.Prune().await.is_err() {
                eprintln!("[Bedboard:Storage] Expired-session cleanup deferred");
            }
        }
    });
    eprintln!("[Bedboard:Gateway] Ready. Statistics enabled={}", App.Enabled());
    let Result = axum::serve(
        Listener,
        Gateway::Routes(App.clone()).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(Shutdown())
    .await;
    Maintenance.abort();
    App.Audit.Report();
    Result.map_err(|_| "Listener stopped unexpectedly")
}

#[tokio::main]
async fn main() {
    std::panic::set_hook(Box::new(|_| eprintln!("[Bedboard:Gateway] Unexpected service error")));
    if let Err(Message) = Serve().await {
        eprintln!("[Bedboard:Gateway] {Message}");
        std::process::exit(1);
    }
}
