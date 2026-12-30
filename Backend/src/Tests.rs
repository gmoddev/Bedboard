use super::*;
use bedboard_shared::Sessions::{Client, DigestOf};
use serde_json::{json, Value};
use std::sync::Mutex;

const ACCOUNT: &str = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";
const TARGET: &str = "bbbbbbbbbbbb4bbb8bbbbbbbbbbbbbbb";

#[derive(Default)]
pub struct Fixture {
    ProofPath: Option<std::path::PathBuf>,
    ServerId: Mutex<Option<String>>,
    Requests: AtomicU64,
}
impl Fixture {
    pub fn Joined(&self, Name: &str, ServerId: &str) -> ApiResult<Value> {
        let Observed = if let Some(Path) = &self.ProofPath {
            let Id = std::fs::read_to_string(Path).ok();
            let _ = std::fs::remove_file(Path);
            Id
        } else {
            self.ServerId.lock().unwrap().take()
        };
        if Observed.as_deref() != Some(ServerId) {
            return Err(ApiError::Invalid);
        }
        Ok(json!({"id":ACCOUNT,"name":Name,"properties":"discarded"}))
    }
    pub async fn Player(&self, Id: &str) -> ApiResult<Value> {
        self.Requests.fetch_add(1, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(90)).await;
        Ok(
            json!({"success":true,"player":{"uuid":Id,"displayname":"Coral","extra":"private",
          "stats":{"Bedwars":{"wins_bedwars":25,"losses_bedwars":5},"OtherMode":{"coins":9}}}}),
        )
    }
}

#[test]
fn UpstreamBackoff() {
    use Upstream::Backoff;
    assert_eq!(Backoff(200, Some(3), Some(2), None), None);
    assert_eq!(Backoff(200, Some(0), Some(44), None), Some(44));
    assert_eq!(Backoff(429, None, Some(44), Some(60)), Some(60));
    assert_eq!(Backoff(429, None, None, None), Some(300));
    assert_eq!(Backoff(403, None, None, None), Some(300));
}

use crate::Auth::{Proof, Start};
use axum::{
    body::{to_bytes, Body},
    extract::ConnectInfo,
    http::{Method, Request},
};
use bedboard_shared::Sessions::{Credentials, Pair};
use tower::ServiceExt;

#[test]
fn JavaAndRustDeriveTheSameServerId() {
    let Pending = Start {
        Account: ACCOUNT.into(),
        Name: "Juniper".into(),
        Binding: "1".repeat(64),
    };
    let Proof = Proof {
        Challenge: "2".repeat(64),
        Nonce: "3".repeat(64),
    };
    let Server = Auth::ServerId("stats.example.invalid", &Pending, &Proof);
    assert_eq!(Server, "7bb48559313cf83270642fc794c271962c228829");
    assert_ne!(Server, Auth::ServerId("other.example.invalid", &Pending, &Proof));
}

#[test]
fn ProjectionDropsExtraFieldsAndRequiresNameMatch() {
    let Data = json!({"success":true,"player":{"uuid":TARGET,"displayname":"Coral","unrelated":"secret",
      "stats":{"Bedwars":{"wins_bedwars":15,"other":"secret"}}}});
    let Record = Profiles::Project(&Data, TARGET, "coral").unwrap();
    assert_eq!(Record["Modes"][0][0], 15);
    assert!(!Record.to_string().contains("secret"));
    assert_eq!(Profiles::Project(&Data, TARGET, "Different"), Err(ApiError::Missing));
}

async fn TestApp() -> Arc<App> {
    let Pg = std::env::var("BEDBOARD_TEST_POSTGRES").expect("Use Infrastructure/Test.py");
    let Redis = std::env::var("BEDBOARD_TEST_REDIS").expect("Use Infrastructure/Test.py");
    assert!(Pg.contains("@127.0.0.1:") && Redis.contains("@127.0.0.1:"));
    let Config = Config::Config {
        Host: "stats.example.invalid".into(),
        Bind: "127.0.0.1:0".parse().unwrap(),
        Proxy: None,
        Postgres: Pg.into(),
        Redis: Redis.into(),
        Key: None,
        Budget: 8,
        Signals: true,
        Library: false,
    };
    Arc::new(App {
        Db: Config.Database().await.expect("Test schema"),
        Cache: Store::Store::Connect(&Config.Redis, Issue().unwrap()).await.unwrap(),
        Host: Config.Host,
        Proxy: None,
        Source: Upstream::Source::Fixture(Fixture::default()),
        Budget: Config.Budget,
        Signals: true,
        Library: false,
        Slots: Semaphore::new(16),
        Audit: Audit::default(),
    })
}

fn Stub(App: &App) -> &Fixture {
    match &App.Source {
        Upstream::Source::Fixture(F) => F,
        _ => panic!("Test source required"),
    }
}

async fn Call(App: &Arc<App>, Path: &str, Token: Option<&str>, Data: Option<Value>, Expected: u16) -> Value {
    let Delete = Path == "/v1/library" && Data.as_ref() == Some(&Value::Null);
    let Method = if Delete {
        Method::DELETE
    } else if (Path == "/v1/library" && Data.is_none())
        || Path.starts_with("/v1/player/")
        || Path == "/v1/session"
        || Path == "/v1/config"
    {
        Method::GET
    } else {
        Method::POST
    };
    let mut Req = Request::builder()
        .method(Method)
        .uri(Path)
        .extension(ConnectInfo("127.0.0.1:12899".parse::<SocketAddr>().unwrap()))
        .header("content-type", "application/json");
    if let Some(Token) = Token {
        Req = Req.header("authorization", format!("Bearer {Token}"));
    }
    if Path.starts_with("/v1/player/") {
        Req = Req.header("x-bedboard-player", "Coral");
    }
    let Req = Req
        .body(
            Data.filter(|_| !Delete)
                .map(|V| Body::from(V.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let Resp = Gateway::Routes(App.clone()).oneshot(Req).await.unwrap();
    assert_eq!(Resp.status().as_u16(), Expected, "{Path}");
    assert_eq!(Resp.headers()["cache-control"], "private, no-store");
    if Expected == 429 {
        assert!(Resp.headers().contains_key("retry-after"));
    }
    let Body = to_bytes(Resp.into_body(), 16 * 1024).await.unwrap();
    if Expected == 204 {
        assert!(Body.is_empty());
        return Value::Null;
    }
    serde_json::from_slice(&Body).unwrap()
}

async fn Login(App: &Arc<App>) -> (Credentials, Credentials) {
    let Verifier = Issue().unwrap();
    let Start = Start {
        Account: ACCOUNT.into(),
        Name: "Juniper".into(),
        Binding: DigestOf(&Verifier),
    };
    let Response = Call(App, "/v1/auth/challenge", None, Some(json!(Start)), 200).await;
    let Proof = Proof {
        Challenge: Response["Challenge"].as_str().unwrap().to_string(),
        Nonce: Issue().unwrap(),
    };
    *Stub(App).ServerId.lock().unwrap() = Some(Auth::ServerId(&App.Host, &Start, &Proof));
    let Body = json!({"Challenge":Proof.Challenge,"Nonce":Proof.Nonce});
    let Verified = Call(App, "/v1/auth/verify", None, Some(Body.clone()), 200).await;
    Call(App, "/v1/auth/verify", None, Some(Body), 401).await;
    let Link: Credentials = serde_json::from_value(Verified["Session"].clone()).unwrap();
    assert!(Link.Valid(Client::Link, ACCOUNT));
    let Pair = json!({"Ticket":Verified["Ticket"],"Verifier":Verifier});
    let mut Wrong = Pair.clone();
    Wrong["Verifier"] = Value::String(Issue().unwrap());
    Call(App, "/v1/auth/pair", None, Some(Wrong), 401).await;
    let Desktop: Credentials =
        serde_json::from_value(Call(App, "/v1/auth/pair", None, Some(Pair.clone()), 200).await).unwrap();
    assert!(Desktop.Valid(Client::Desktop, ACCOUNT));
    Call(App, "/v1/auth/pair", None, Some(Pair), 401).await;
    (Link, Desktop)
}

#[tokio::test]
#[ignore = "Run through Infrastructure/Test.py with disposable PostgreSQL and Redis"]
async fn GatewayContract() {
    let App = TestApp().await;
    let Path = format!("/v1/player/{TARGET}");
    let Config = Call(&App, "/v1/config", None, None, 200).await;
    assert_eq!(Config["CacheSeconds"], 14_400);
    Call(
        &App,
        "/v1/auth/challenge",
        None,
        Some(json!({"Name":"bad input","Account":ACCOUNT})),
        400,
    )
    .await;
    Call(
        &App,
        "/v1/auth/challenge",
        None,
        Some(json!({"Name":"x".repeat(2200)})),
        400,
    )
    .await;
    Call(&App, &Path, None, None, 401).await;
    let (Link, Desktop) = Login(&App).await;
    let SelfInfo = Call(&App, "/v1/session", Some(&Desktop.Access), None, 200).await;
    assert_eq!(SelfInfo["Scopes"], json!(["session:read", "stats:read"]));
    assert!(!SelfInfo.to_string().contains(&Desktop.Access));
    Call(&App, "/v1/session", Some(&Desktop.Refresh), None, 401).await;
    Call(&App, "/v1/auth/refresh", Some(&Desktop.Access), None, 401).await;
    Call(
        &App,
        "/v1/presence",
        Some(&Desktop.Access),
        Some(json!({"Connected":true})),
        403,
    )
    .await;
    Call(
        &App,
        "/v1/presence",
        Some(&Link.Access),
        Some(json!({"Connected":true})),
        204,
    )
    .await;
    Call(
        &App,
        "/v1/match/events",
        Some(&Link.Access),
        Some(json!({"Phase":"Started","Players":[]})),
        400,
    )
    .await;
    Call(
        &App,
        "/v1/match/events",
        Some(&Link.Access),
        Some(json!({"Phase":"Started"})),
        204,
    )
    .await;
    let Info = Call(&App, "/v1/session", Some(&Desktop.Access), None, 200).await;
    assert_eq!(Info["Presence"], "Connected");
    assert_eq!(Info["Phase"], "Started");
    Call(&App, &Path, Some(&Link.Access), None, 403).await;
    Call(&App, "/v1/player/nobody", Some(&Desktop.Access), None, 400).await;
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 0);
    let Lookup = || Call(&App, &Path, Some(&Desktop.Access), None, 200);
    let (A, B, C) = tokio::join!(Lookup(), Lookup(), Lookup());
    assert_eq!(A["Stats"], B["Stats"]);
    assert_eq!(B["Stats"], C["Stats"]);
    assert_eq!(C["Stats"]["Modes"][0][0], 25);
    assert!(!A.to_string().contains("private"));
    assert!(matches!(App.Lookup(TARGET, "Other").await, Err(ApiError::Missing)));
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 1);
    for _ in 4..20 {
        Lookup().await;
    }
    Call(&App, &Path, Some(&Desktop.Access), None, 429).await;
    let Response = Call(&App, "/v1/auth/refresh", Some(&Desktop.Refresh), None, 200).await;
    let New: Credentials = serde_json::from_value(Response).unwrap();
    assert!(New.Valid(Client::Desktop, ACCOUNT));
    Call(&App, "/v1/session", Some(&Desktop.Access), None, 401).await;
    Call(&App, "/v1/session", Some(&New.Access), None, 200).await;
    Call(&App, "/v1/session", Some(&Link.Access), None, 200).await;
    Call(&App, "/v1/auth/refresh", Some(&Desktop.Refresh), None, 401).await;
    Call(&App, "/v1/session", Some(&New.Access), None, 401).await;
    Call(&App, "/v1/session", Some(&Link.Access), None, 401).await;
    let (Link, Desktop) = Login(&App).await;
    Call(&App, "/v1/auth/logout", Some(&Link.Access), None, 204).await;
    Call(&App, "/v1/session", Some(&Desktop.Access), None, 401).await;
    App.Prune().await.unwrap();
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn ConcurrentRefreshAndSingleUseTicket() {
    let App = TestApp().await;
    let Verifier = Issue().unwrap();
    let (Old, _) = App.SignIn(ACCOUNT.into(), &DigestOf(&Verifier)).await.unwrap();
    let (Link, Ticket) = App.SignIn(ACCOUNT.into(), &DigestOf(&Verifier)).await.unwrap();
    assert!(App.Authorize(&Old.Access, None).await.is_err());
    let Pair = Pair { Verifier, Ticket };
    let (A, B) = tokio::join!(App.Redeem(&Pair), App.Redeem(&Pair));
    assert_ne!(A.is_ok(), B.is_ok());
    let Desk = A.or(B).unwrap();
    let (A, B) = tokio::join!(App.Rotate(&Link.Refresh), App.Rotate(&Link.Refresh));
    assert_ne!(A.is_ok(), B.is_ok());
    assert!(App.Authorize(&Desk.Access, None).await.is_err());
    assert!(App.Authorize(&A.or(B).unwrap().Access, None).await.is_err());
    App.Prune().await.unwrap();
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn SharedAdmissionBudget() {
    let App = TestApp().await;
    let Cache = &App.Cache;
    let (A, B, C) = tokio::join!(
        Cache.Limit("window", 2, 1),
        Cache.Limit("window", 2, 1),
        Cache.Limit("window", 2, 1)
    );
    assert_eq!([A, B, C].iter().filter(|V| **V == Ok(())).count(), 2);
    tokio::time::sleep(Duration::from_millis(1050)).await;
    Cache.Limit("window", 2, 1).await.unwrap();
    Cache.Pause(60).await.unwrap();
    Cache.Pause(1).await.unwrap();
    assert!(matches!(
        App.Lookup(TARGET, "Coral").await,
        Err(ApiError::Limited(50..=60))
    ));
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 0);
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn AccountCopiesAreExplicitPrivateAndDeletable() {
    let mut App = TestApp().await;
    let Path = "/v1/library";
    let (Link, Desktop) = Login(&App).await;
    assert!(!Desktop.LibraryEnabled);
    Call(&App, Path, Some(&Desktop.Access), None, 403).await;
    Arc::get_mut(&mut App).unwrap().Library = true;
    Call(&App, Path, Some(&Link.Access), None, 403).await;
    let Body = json!({"Version":1,"Players":[{"Name":"Juniper","Id":TARGET}],"Games":[]});
    let mut Invalid = Body.clone();
    Invalid["Me"] = json!("Juniper");
    Call(&App, Path, Some(&Desktop.Access), Some(Invalid), 400).await;
    Call(&App, Path, Some(&Desktop.Access), Some(Body.clone()), 204).await;
    let Copy = Call(&App, Path, Some(&Desktop.Access), None, 200).await;
    assert_eq!(Copy, Body);
    let Verifier = Issue().unwrap();
    let (_, Ticket) = App.SignIn(TARGET.into(), &DigestOf(&Verifier)).await.unwrap();
    let Other = App.Redeem(&Pair { Verifier, Ticket }).await.unwrap();
    assert!(Other.LibraryEnabled);
    Call(&App, Path, Some(&Other.Access), None, 404).await;
    Call(&App, Path, Some(&Desktop.Access), Some(Value::Null), 204).await;
    Call(&App, Path, Some(&Desktop.Access), None, 404).await;
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 0);
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Run Build.py with --test-service on an isolated Windows worker"]
async fn PairedWindowsClients() {
    use std::os::windows::process::CommandExt;
    let Client = std::env::var_os("BEDBOARD_TEST_CLIENT").expect("No test executable");
    let Dir = std::env::temp_dir().join(format!("Bedboard-Exchange-{}", std::process::id()));
    std::fs::create_dir(&Dir).unwrap();
    let mut App = TestApp().await;
    {
        let App = Arc::get_mut(&mut App).unwrap();
        App.Library = true;
        if let Upstream::Source::Fixture(F) = &mut App.Source {
            F.ProofPath = Some(Dir.join("Proof"));
        }
    }
    let Listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let Port = Listener.local_addr().unwrap().port();
    let Router = Gateway::Routes(App.clone());
    let Server = tokio::spawn(async move {
        axum::serve(Listener, Router.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap();
    });
    let Output = std::process::Command::new(Client)
        .args(["--ignored", "--exact", "Service::Hosted::PairedExchange"])
        .env("BEDBOARD_TEST_PORT", Port.to_string())
        .env("BEDBOARD_TEST_DIR", &Dir)
        .creation_flags(0x08000000)
        .output()
        .unwrap();
    Server.abort();
    let Summary = String::from_utf8_lossy(&Output.stdout);
    if !Output.status.success() {
        for Line in Summary
            .lines()
            .filter(|V| V.contains("panicked at") || V.starts_with("test result"))
        {
            eprintln!("{Line}");
        }
    }
    assert!(
        Output.status.success() && Summary.contains("1 passed"),
        "Desktop integration test failed"
    );
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 1);
    let Db = App.Db.get().await.unwrap();
    assert_eq!(
        Db.query_one("SELECT count(*) FROM sessions WHERE account=$1", &[&ACCOUNT])
            .await
            .unwrap()
            .get::<_, i64>(0),
        0
    );
    assert_eq!(
        Db.query_one("SELECT count(*) FROM libraries WHERE account=$1", &[&ACCOUNT])
            .await
            .unwrap()
            .get::<_, i64>(0),
        0
    );
    assert!(Dir.read_dir().unwrap().next().is_none());
    std::fs::remove_dir(&Dir).unwrap();
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn ExpiryAndAccountRevocation() {
    let App = TestApp().await;
    let Db = App.Db.get().await.unwrap();
    let Verifier = Issue().unwrap();
    let (Link, Ticket) = App.SignIn(ACCOUNT.into(), &DigestOf(&Verifier)).await.unwrap();
    Db.execute(
        "UPDATE sessions SET ticket_until=clock_timestamp()-interval '1 second' WHERE account=$1",
        &[&ACCOUNT],
    )
    .await
    .unwrap();
    assert!(matches!(
        App.Redeem(&Pair { Verifier, Ticket }).await,
        Err(ApiError::Invalid)
    ));
    Db.execute("UPDATE accounts SET blocked=true WHERE uuid=$1", &[&ACCOUNT])
        .await
        .unwrap();
    assert!(App.Authorize(&Link.Access, None).await.is_err());
    assert!(App.Rotate(&Link.Refresh).await.is_err());
    assert!(matches!(
        App.SignIn(ACCOUNT.into(), &Issue().unwrap()).await,
        Err(ApiError::Denied)
    ));
    Db.execute("UPDATE accounts SET blocked=false WHERE uuid=$1", &[&ACCOUNT])
        .await
        .unwrap();
    Db.execute(
        "UPDATE sessions SET expires_at=clock_timestamp()-interval '1 second' WHERE account=$1",
        &[&ACCOUNT],
    )
    .await
    .unwrap();
    assert!(App.Authorize(&Link.Access, None).await.is_err());
    assert!(App.Rotate(&Link.Refresh).await.is_err());
    App.Prune().await.unwrap();
    assert_eq!(
        Db.query_one("SELECT count(*) FROM accounts WHERE uuid=$1", &[&ACCOUNT])
            .await
            .unwrap()
            .get::<_, i64>(0),
        0
    );
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn MissingProofIsConsumedAndTheQuotaIsShared() {
    let App = TestApp().await;
    let Body = App
        .Challenge(Start {
            Account: ACCOUNT.into(),
            Name: "Juniper".into(),
            Binding: Issue().unwrap(),
        })
        .await
        .unwrap();
    let Challenge = Body["Challenge"].as_str().unwrap().to_string();
    let Nonce = Issue().unwrap();
    let Proof = || Proof {
        Challenge: Challenge.clone(),
        Nonce: Nonce.clone(),
    };
    assert!(matches!(App.Verify(Proof()).await, Err(ApiError::Invalid)));
    assert!(App
        .Cache
        .Read(&format!("proof:{}", DigestOf(&Challenge)), false)
        .await
        .unwrap()
        .is_none());
    for _ in 0..App.Budget {
        App.Cache.Limit("upstream", App.Budget, 300).await.unwrap();
    }
    assert!(matches!(App.Lookup(TARGET, "Coral").await, Err(ApiError::Limited(_))));
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 0);
}

#[tokio::test]
#[ignore = "Needs disposable PostgreSQL and Redis"]
async fn AccountWritesAndStatsAreOffWithoutConfiguration() {
    let mut App = TestApp().await;
    let Settings = Arc::get_mut(&mut App).unwrap();
    Settings.Signals = false;
    Settings.Budget = 0;
    let (Link, Desk) = Login(&App).await;
    assert!(!Desk.LibraryEnabled && !Desk.StatsEnabled);
    let Info = Call(&App, "/v1/session", Some(&Desk.Access), None, 200).await;
    assert_eq!(Info["Scopes"], json!(["session:read"]));
    Call(&App, &format!("/v1/player/{TARGET}"), Some(&Desk.Access), None, 503).await;
    Call(
        &App,
        "/v1/presence",
        Some(&Link.Access),
        Some(json!({"Connected":true})),
        403,
    )
    .await;
    assert_eq!(Stub(&App).Requests.load(Ordering::Relaxed), 0);
}
