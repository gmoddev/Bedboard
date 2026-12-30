//! Link chooses its own nonce after receiving the challenge. The desktop verifier
//! never passes through Link, and the session service never sees a Bedboard token.
use crate::{ApiError, ApiResult, App, Issue};
use bedboard_shared::{
    Sessions::{CanonicalId, Code, Credentials, DigestOf, Pair, CHALLENGE_SECONDS, PAIR_SECONDS},
    Username,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub Account: String,
    pub Name: String,
    pub Binding: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub Challenge: String,
    pub Nonce: String,
}

#[derive(Deserialize, Serialize)]
struct Pending {
    Request: Start,
    Deadline: u64,
}

fn Now() -> ApiResult<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ApiError::Unavailable)?
        .as_secs())
}

pub fn ServerId(Host: &str, Request: &Start, Proof: &Proof) -> String {
    let Body = format!(
        "Bedboard v1\n{Host}\n{}\n{}\n{}\n{}\n{}",
        Request.Account, Request.Name, Request.Binding, Proof.Challenge, Proof.Nonce
    );
    format!("7{}", &DigestOf(&Body)[..39])
}

impl App {
    pub async fn Challenge(&self, Request: Start) -> ApiResult<Value> {
        if !CanonicalId(&Request.Account) || !Username(&Request.Name) || !Code(&Request.Binding) {
            return Err(ApiError::Bad);
        }
        let Challenge = Issue()?;
        let Pending = Pending {
            Request,
            Deadline: Now()? + CHALLENGE_SECONDS,
        };
        let Data = serde_json::to_string(&Pending).map_err(|_| ApiError::Unavailable)?;
        if !self
            .Cache
            .Write(
                &format!("proof:{}", DigestOf(&Challenge)),
                &Data,
                CHALLENGE_SECONDS,
                true,
            )
            .await?
        {
            return Err(ApiError::Unavailable);
        }
        Ok(json!({"Challenge":Challenge,"ExpiresIn":CHALLENGE_SECONDS}))
    }

    pub async fn Verify(&self, Proof: Proof) -> ApiResult<Value> {
        if !Code(&Proof.Challenge) || !Code(&Proof.Nonce) {
            return Err(ApiError::Bad);
        }
        let Data = self
            .Cache
            .Read(&format!("proof:{}", DigestOf(&Proof.Challenge)), true)
            .await?
            .ok_or(ApiError::Invalid)?;
        let Pending { Request, Deadline } = serde_json::from_str(&Data).map_err(|_| ApiError::Invalid)?;
        if Now()? >= Deadline {
            return Err(ApiError::Invalid);
        }
        let Id = ServerId(&self.Host, &Request, &Proof);
        let Profile = self.Source.Joined(&Request.Name, &Id).await?;
        let Verified = Profile["id"]
            .as_str()
            .filter(|Id| CanonicalId(Id) && *Id == Request.Account)
            .ok_or(ApiError::Invalid)?;
        if !Profile["name"]
            .as_str()
            .is_some_and(|N| N.eq_ignore_ascii_case(&Request.Name))
            || Now()? >= Deadline
        {
            return Err(ApiError::Invalid);
        }
        let (Grant, Ticket) = self.SignIn(Verified.to_string(), &Request.Binding).await?;
        Ok(json!({"Session":Grant,"Ticket":Ticket,"ExpiresIn":PAIR_SECONDS}))
    }

    pub async fn Pair(&self, Request: Pair) -> ApiResult<Credentials> {
        if !Code(&Request.Ticket) || !Code(&Request.Verifier) {
            return Err(ApiError::Bad);
        }
        self.Redeem(&Request).await
    }
}
