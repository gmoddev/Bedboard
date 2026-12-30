use bedboard_shared::Sessions::Host;
use std::{
    env, fs,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use zeroize::Zeroizing;

pub struct Config {
    pub Host: String,
    pub Bind: SocketAddr,
    pub Proxy: Option<IpAddr>,
    pub Postgres: Zeroizing<String>,
    pub Redis: Zeroizing<String>,
    pub Key: Option<Zeroizing<String>>,
    pub Budget: u32,
    pub Signals: bool,
    pub Library: bool,
}

fn Secret(Name: &str) -> Result<Option<Zeroizing<String>>, ()> {
    let Value = match (env::var_os(Name), env::var_os(format!("{Name}_FILE"))) {
        (None, None) => return Ok(None),
        (Some(V), None) => V.into_string().map_err(|_| ())?,
        (None, Some(Path)) => fs::read_to_string(Path).map_err(|_| ())?,
        _ => return Err(()),
    };
    let mut Value = Zeroizing::new(Value);
    let Size = Value.trim_end_matches(['\r', '\n']).len();
    Value.truncate(Size);
    if !(1..=4096).contains(&Value.len()) || Value.chars().any(char::is_control) {
        return Err(());
    }
    Ok(Some(Value))
}

impl Config {
    pub fn Read() -> Result<Self, ()> {
        let Hostname = env::var("BEDBOARD_HOST").map_err(|_| ())?;
        let Bind: SocketAddr = env::var("BEDBOARD_BIND")
            .unwrap_or_else(|_| "127.0.0.1:8181".into())
            .parse()
            .map_err(|_| ())?;
        let Proxy = env::var("BEDBOARD_PROXY_IP")
            .ok()
            .map(|V| V.parse::<IpAddr>())
            .transpose()
            .map_err(|_| ())?;
        if !Host(&Hostname)
            || (!Bind.ip().is_loopback() && Proxy.is_none())
            || Proxy.is_some_and(|Ip| Ip.is_unspecified())
        {
            return Err(());
        }
        let Budget = env::var("BEDBOARD_BUDGET")
            .unwrap_or_else(|_| "0".into())
            .parse::<u32>()
            .map_err(|_| ())?;
        let Key = Secret("BEDBOARD_HYPIXEL_KEY")?;
        if Key.is_some() != (Budget > 0)
            || Key.as_ref().is_some_and(|S| {
                !(16..=128).contains(&S.len()) || !S.bytes().all(|C| C.is_ascii_alphanumeric() || C == b'-')
            })
        {
            return Err(());
        }
        Ok(Self {
            Host: Hostname,
            Bind,
            Proxy,
            Postgres: Secret("BEDBOARD_POSTGRES")?.ok_or(())?,
            Redis: Secret("BEDBOARD_REDIS")?.ok_or(())?,
            Key,
            Budget,
            Library: env::var("BEDBOARD_LIBRARY").as_deref() == Ok("1"),
            Signals: env::var("BEDBOARD_SIGNALS").as_deref() == Ok("1"),
        })
    }

    pub async fn Database(&self) -> Result<deadpool_postgres::Pool, ()> {
        use deadpool_postgres::{Manager, Pool, Runtime};
        let mut Pg: tokio_postgres::Config = self.Postgres.parse().map_err(|_| ())?;
        Pg.connect_timeout(Duration::from_secs(3));
        Pg.options("-c statement_timeout=3500 -c lock_timeout=2000 -c idle_in_transaction_session_timeout=5000");
        // The database and Redis run on the same private host network as the gateway.
        let Manager = Manager::new(Pg, tokio_postgres::NoTls);
        let Pool = Pool::builder(Manager)
            .max_size(12)
            .runtime(Runtime::Tokio1)
            .wait_timeout(Some(Duration::from_secs(2)))
            .build()
            .map_err(|_| ())?;
        let mut Conn = Pool.get().await.map_err(|_| ())?;
        let Tx = Conn.transaction().await.map_err(|_| ())?;
        Tx.batch_execute("SELECT pg_advisory_xact_lock(271908164)")
            .await
            .map_err(|_| ())?;
        Tx.batch_execute(include_str!("../migrations/001_sessions.sql"))
            .await
            .map_err(|_| ())?;
        Tx.batch_execute(include_str!("../migrations/002_libraries.sql"))
            .await
            .map_err(|_| ())?;
        Tx.commit().await.map_err(|_| ())?;
        Ok(Pool)
    }
}
