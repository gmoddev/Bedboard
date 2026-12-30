use crate::{ApiError, ApiResult, App, Issue};
use bedboard_shared::{
    Sessions::{CanonicalId, DigestOf, PlayerStats},
    Stats::{ProfileIssue, Stats, TTL},
    Username,
};
use serde_json::{json, Value};
use std::time::Duration;

fn Fingerprint(Id: &str, Name: &str) -> String {
    DigestOf(&format!("{Id}:{}", Name.to_ascii_lowercase()))
}

pub fn Project(Reply: &Value, Id: &str, Name: &str) -> ApiResult<Value> {
    let Stats = Stats::Parse(Reply, Id, Name).map_err(|Reason| match Reason {
        ProfileIssue::NoMatch | ProfileIssue::NoStats => ApiError::Missing,
        ProfileIssue::Malformed => ApiError::Unavailable,
    })?;
    Ok(Stats.Encode())
}

impl App {
    pub async fn Lookup(&self, Id: &str, Name: &str) -> ApiResult<PlayerStats> {
        if !CanonicalId(Id) || !Username(Name) {
            return Err(ApiError::Bad);
        }
        if !self.Enabled() {
            return Err(ApiError::Disabled);
        }
        let Fingerprint = Fingerprint(Id, Name);
        let Path = format!("player:{}", DigestOf(Id));
        let Lock = format!("{Path}:fetch");
        let Owner = Issue()?;
        for _ in 0..90 {
            if let Some(Record) = self.Cached(&Path, Id, &Fingerprint).await? {
                return Ok(Record);
            }
            if self.Cache.Write(&Lock, &Owner, 14, true).await? {
                let Answer = self.Resolve(&Path, Id, Name, &Fingerprint).await;
                self.Cache.Release(&Lock, &Owner).await?;
                return Answer;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(ApiError::Unavailable)
    }

    async fn Cached(&self, Path: &str, Id: &str, Who: &str) -> ApiResult<Option<PlayerStats>> {
        let Some((Text, Remaining)) = self.Cache.Timed(Path).await? else {
            return Ok(None);
        };
        if Text == "missing" {
            return Err(ApiError::Missing);
        }
        if Text == "busy" {
            return Err(ApiError::Unavailable);
        }
        let Record: Value = serde_json::from_str(&Text).map_err(|_| ApiError::Unavailable)?;
        if Record["Who"] != Who {
            return Err(ApiError::Missing);
        }
        let Stats = Stats::Decode(&Record["Stats"]).ok_or(ApiError::Unavailable)?;
        Ok(Some(PlayerStats {
            Account: Id.into(),
            Age: TTL.saturating_sub(Remaining),
            Stats: Stats.Encode(),
        }))
    }

    async fn Resolve(&self, Path: &str, Id: &str, Name: &str, Who: &str) -> ApiResult<PlayerStats> {
        // A previous owner might have completed between the cache read and the lock.
        if let Some(Record) = self.Cached(Path, Id, Who).await? {
            return Ok(Record);
        }
        let Result = self.Fetch(Id).await.and_then(|V| Project(&V, Id, Name));
        match Result {
            Ok(Stats) => {
                let Record = json!({"Who":Who,"Stats":Stats}).to_string();
                self.Cache.Write(Path, &Record, TTL, false).await?;
                Ok(PlayerStats {
                    Account: Id.into(),
                    Age: 0,
                    Stats,
                })
            }
            Err(E) => {
                // A brief failure marker keeps simultaneous misses from multiplying requests.
                if matches!(E, ApiError::Missing | ApiError::Unavailable) {
                    self.Cache
                        .Write(Path, if E == ApiError::Missing { "missing" } else { "busy" }, 10, true)
                        .await?;
                }
                Err(E)
            }
        }
    }
}
