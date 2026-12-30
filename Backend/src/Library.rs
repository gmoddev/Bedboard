//! One explicitly saved snapshot per account. The client cannot select another owner.
use crate::{ApiError, ApiResult, App, Gateway::Bearer, Sessions::Principal};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use bedboard_shared::{
    Library::{Library, MAX_LIBRARY_BYTES},
    Sessions::{Client, DigestOf},
};
use std::sync::Arc;

async fn Owner(App: &App, Headers: &HeaderMap) -> ApiResult<Principal> {
    let User = App.Authorize(Bearer(Headers)?, Some(Client::Desktop)).await?;
    if !App.Library {
        return Err(ApiError::Denied);
    }
    App.Cache
        .Limit(&format!("library:{}", DigestOf(&User.Account)), 10, 60)
        .await?;
    Ok(User)
}

pub async fn Upload(
    State(App): State<Arc<App>>,
    Headers: HeaderMap,
    Json(Data): Json<Library>,
) -> ApiResult<StatusCode> {
    let User = Owner(&App, &Headers).await?;
    if !Data.Valid() {
        return Err(ApiError::Bad);
    }
    let Bytes = serde_json::to_vec(&Data).map_err(|_| ApiError::Bad)?;
    if Bytes.len() > MAX_LIBRARY_BYTES {
        return Err(ApiError::Bad);
    }
    let Rows = App
        .Db
        .get()
        .await?
        .execute(
            "INSERT INTO libraries (account,snapshot,expires_at)
         SELECT s.account,$2,clock_timestamp()+interval '30 days' FROM sessions s
         WHERE s.id=$1 AND s.expires_at>clock_timestamp()
         ON CONFLICT (account) DO UPDATE SET snapshot=excluded.snapshot,expires_at=excluded.expires_at",
            &[&User.Session, &Bytes],
        )
        .await?;
    if Rows != 1 {
        return Err(ApiError::Invalid);
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn Download(State(App): State<Arc<App>>, Headers: HeaderMap) -> ApiResult<Json<Library>> {
    let User = Owner(&App, &Headers).await?;
    let Row = App
        .Db
        .get()
        .await?
        .query_opt(
            "SELECT snapshot FROM libraries WHERE account=$1 AND expires_at>clock_timestamp()",
            &[&User.Account],
        )
        .await?
        .ok_or(ApiError::Missing)?;
    let Data: Library = serde_json::from_slice(Row.get::<_, &[u8]>(0)).map_err(|_| ApiError::Unavailable)?;
    if !Data.Valid() {
        return Err(ApiError::Unavailable);
    }
    Ok(Json(Data))
}

pub async fn Delete(State(App): State<Arc<App>>, Headers: HeaderMap) -> ApiResult<StatusCode> {
    let User = Owner(&App, &Headers).await?;
    App.Db
        .get()
        .await?
        .execute("DELETE FROM libraries WHERE account=$1", &[&User.Account])
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
