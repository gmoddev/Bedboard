//! There are exactly two HTTPS destinations. Never forward client headers or URLs.
use crate::{ApiError, ApiResult, App};
use reqwest::{header::HeaderValue, Response};
use serde_json::Value;
use std::time::Duration;
use zeroize::Zeroizing;

pub struct Http {
    Client: reqwest::Client,
    Key: Option<HeaderValue>,
}

pub enum Source {
    Online(Http),
    #[cfg(test)]
    Fixture(crate::Tests::Fixture),
}

impl Source {
    pub fn New(Key: Option<&Zeroizing<String>>) -> ApiResult<Self> {
        let Client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .user_agent(concat!("Bedboard/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(7))
            .build()
            .map_err(|_| ApiError::Unavailable)?;
        let Key = Key
            .map(|Value| {
                let mut Header = HeaderValue::from_str(Value).map_err(|_| ApiError::Unavailable)?;
                Header.set_sensitive(true);
                Ok::<_, ApiError>(Header)
            })
            .transpose()?;
        Ok(Self::Online(Http { Client, Key }))
    }

    pub async fn Joined(&self, Name: &str, ServerId: &str) -> ApiResult<Value> {
        let Http = match self {
            Self::Online(Http) => Http,
            #[cfg(test)]
            Self::Fixture(F) => return F.Joined(Name, ServerId),
        };
        let Result = Http
            .Client
            .get("https://sessionserver.mojang.com/session/minecraft/hasJoined")
            .query(&[("username", Name), ("serverId", ServerId)])
            .send()
            .await
            .map_err(|_| ApiError::Unavailable)?;
        match Result.status().as_u16() {
            200 => Body(Result, 64 * 1024).await,
            204 | 400 | 403 | 404 => Err(ApiError::Invalid),
            _ => Err(ApiError::Unavailable),
        }
    }
}

fn Seconds(R: &Response, Header: &str) -> Option<u32> {
    R.headers().get(Header)?.to_str().ok()?.parse::<u32>().ok()
}

async fn Body(mut Reply: Response, Max: usize) -> ApiResult<Value> {
    if Reply.content_length().is_some_and(|N| N > Max as u64) {
        return Err(ApiError::Unavailable);
    }
    let mut Data = Vec::new();
    while let Some(Chunk) = Reply.chunk().await.map_err(|_| ApiError::Unavailable)? {
        if Data.len() + Chunk.len() > Max {
            return Err(ApiError::Unavailable);
        }
        Data.extend_from_slice(&Chunk);
    }
    serde_json::from_slice(&Data).map_err(|_| ApiError::Unavailable)
}

impl App {
    pub async fn Fetch(&self, Id: &str) -> ApiResult<Value> {
        self.Cache.Limit("upstream", self.Budget, 300).await?;
        let Result = match &self.Source {
            Source::Online(Http) => Http
                .Client
                .get("https://api.hypixel.net/v2/player")
                .query(&[("uuid", Id)])
                .header("API-Key", Http.Key.clone().ok_or(ApiError::Disabled)?)
                .send()
                .await
                .map_err(|_| ApiError::Unavailable)?,
            #[cfg(test)]
            Source::Fixture(F) => return F.Player(Id).await,
        };
        let Status = Result.status().as_u16();
        let Delay = Backoff(
            Status,
            Seconds(&Result, "RateLimit-Remaining"),
            Seconds(&Result, "RateLimit-Reset"),
            Seconds(&Result, "Retry-After"),
        );
        if let Some(Delay) = Delay {
            self.Cache.Pause(Delay).await?;
        }
        match Status {
            200 => Body(Result, 4 * 1024 * 1024).await,
            404 => Err(ApiError::Missing),
            429 => Err(ApiError::Limited(Delay.unwrap_or(300))),
            _ => Err(ApiError::Unavailable),
        }
    }
}

pub fn Backoff(Status: u16, Remaining: Option<u32>, Reset: Option<u32>, Retry: Option<u32>) -> Option<u32> {
    if matches!(Status, 401 | 403) {
        return Some(300);
    }
    if Status == 429 || Remaining == Some(0) {
        return Some(
            Reset
                .into_iter()
                .chain(Retry)
                .max()
                .unwrap_or(if Status == 429 { 300 } else { 60 })
                .max(1),
        );
    }
    None
}
