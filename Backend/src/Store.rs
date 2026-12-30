//! Redis stores short-lived proofs, lookup results and admission counters only.
use crate::{ApiError, ApiResult, Issue};
use redis::aio::ConnectionManager;
use std::time::Duration;

#[derive(Clone)]
pub struct Store {
    Pool: ConnectionManager,
    Prefix: String,
}

impl Store {
    pub async fn Connect(Url: &str, Prefix: String) -> ApiResult<Self> {
        let Client = redis::Client::open(Url)?;
        let Opt = redis::aio::ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_secs(3)))
            .set_response_timeout(Some(Duration::from_secs(2)))
            .set_number_of_retries(2);
        let Pool = ConnectionManager::new_with_config(Client, Opt).await?;
        Ok(Self { Pool, Prefix })
    }

    fn Key(&self, Path: &str) -> String {
        format!("{}:{Path}", self.Prefix)
    }

    pub async fn Read(&self, Path: &str, Consume: bool) -> ApiResult<Option<String>> {
        Ok(redis::cmd(if Consume { "GETDEL" } else { "GET" })
            .arg(self.Key(Path))
            .query_async(&mut self.Pool.clone())
            .await?)
    }

    pub async fn Timed(&self, Path: &str) -> ApiResult<Option<(String, u64)>> {
        Ok(redis::Script::new(
            "local t=redis.call('TTL',KEYS[1]); if t<=0 then return nil end return {redis.call('GET',KEYS[1]), t}",
        )
        .key(self.Key(Path))
        .invoke_async(&mut self.Pool.clone())
        .await?)
    }

    pub async fn Write(&self, Path: &str, Data: &str, Seconds: u64, Exclusive: bool) -> ApiResult<bool> {
        let mut Cmd = redis::cmd("SET");
        Cmd.arg(self.Key(Path)).arg(Data).arg("EX").arg(Seconds);
        if Exclusive {
            Cmd.arg("NX");
        }
        Ok(Cmd
            .query_async::<Option<String>>(&mut self.Pool.clone())
            .await?
            .is_some())
    }

    pub async fn Release(&self, Path: &str, Owner: &str) -> ApiResult<()> {
        redis::Script::new(
            "if redis.call('GET',KEYS[1]) == ARGV[1] then return redis.call('DEL',KEYS[1]) end return 0",
        )
        .key(self.Key(Path))
        .arg(Owner)
        .invoke_async::<i64>(&mut self.Pool.clone())
        .await?;
        Ok(())
    }

    pub async fn Limit(&self, Bucket: &str, Count: u32, Window: u32) -> ApiResult<()> {
        if Count == 0 {
            return Err(ApiError::Disabled);
        }
        let Script = redis::Script::new(include_str!("Limit.lua"));
        let mut Request = Script.prepare_invoke();
        Request.key(self.Key(&format!("limit:{Bucket}")));
        if Bucket == "upstream" {
            Request.key(self.Key("pause"));
        }
        let Wait = Request
            .arg(Window)
            .arg(Count)
            .arg(Issue()?)
            .invoke_async::<u32>(&mut self.Pool.clone())
            .await?;
        if Wait > 0 {
            return Err(ApiError::Limited(Wait));
        }
        Ok(())
    }

    pub async fn Pause(&self, Delay: u32) -> ApiResult<()> {
        redis::Script::new("if redis.call('TTL',KEYS[1]) < tonumber(ARGV[1]) then redis.call('SET',KEYS[1],1,'EX',ARGV[1]) end return 1")
            .key(self.Key("pause")).arg(Delay.max(1)).invoke_async::<i64>(&mut self.Pool.clone()).await?;
        Ok(())
    }
}
