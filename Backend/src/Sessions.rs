//! One account row serializes sign-ins. A session row serializes pairing and refresh.
use crate::{ApiError, ApiResult, App, Issue};
use bedboard_shared::Sessions::{
    Client, Credentials, DigestOf, Pair, ACCESS_SECONDS, PAIR_SECONDS, SESSION_SECONDS,
};
use deadpool_postgres::Transaction;
use sha2::{Digest, Sha256};

pub struct Principal {
    pub Session: i64,
    pub Account: String,
    pub Client: Client,
    pub Remaining: i64,
}

fn Hash(Value: &str) -> Vec<u8> {
    Sha256::digest(Value.as_bytes()).to_vec()
}

fn TicketHash(Ticket: &str, Binding: &str) -> Vec<u8> {
    let mut Hasher = Sha256::new();
    Hasher.update(b"Bedboard ticket v1\n");
    Hasher.update(Ticket);
    Hasher.update(Binding);
    Hasher.finalize().to_vec()
}

fn Role(Value: &str) -> ApiResult<Client> {
    match Value {
        "Desktop" => Ok(Client::Desktop),
        "Link" => Ok(Client::Link),
        _ => Err(ApiError::Invalid),
    }
}

async fn Grant(Tx: &Transaction<'_>, User: Principal, App: &App) -> ApiResult<Credentials> {
    let Principal {
        Session,
        Account,
        Client,
        Remaining,
    } = User;
    let SessionRemaining = u64::try_from(Remaining)
        .ok()
        .filter(|N| *N > 0)
        .ok_or(ApiError::Invalid)?;
    let ExpiresIn = SessionRemaining.min(ACCESS_SECONDS);
    let Name = match Client {
        Client::Desktop => "Desktop",
        Client::Link => "Link",
    };
    let Cred = Credentials {
        Account,
        Client,
        Access: Issue()?,
        Refresh: Issue()?,
        ExpiresIn,
        SessionRemaining,
        StatsEnabled: App.Enabled(),
        LibraryEnabled: App.Library && Client == Client::Desktop,
    };
    Tx.execute(
        "DELETE FROM grants WHERE session_id=$1 AND client=$2 AND kind='access'",
        &[&Session, &Name],
    )
    .await?;
    Tx.execute(
        "INSERT INTO grants (session_id,client,digest,kind,expires_at) VALUES
        ($1,$2,$3,'access',clock_timestamp()+make_interval(secs=>$4)),
        ($1,$2,$5,'refresh',clock_timestamp()+make_interval(secs=>$6))",
        &[
            &Session,
            &Name,
            &Hash(&Cred.Access),
            &(ExpiresIn as f64),
            &Hash(&Cred.Refresh),
            &(SessionRemaining as f64),
        ],
    )
    .await?;
    Ok(Cred)
}

impl App {
    pub async fn SignIn(&self, Account: String, Binding: &str) -> ApiResult<(Credentials, String)> {
        let mut Db = self.Db.get().await?;
        let Tx = Db.transaction().await?;
        Tx.execute(
            "INSERT INTO accounts (uuid) VALUES ($1) ON CONFLICT DO NOTHING",
            &[&Account],
        )
        .await?;
        let Blocked: bool = Tx
            .query_one("SELECT blocked FROM accounts WHERE uuid=$1 FOR UPDATE", &[&Account])
            .await?
            .get(0);
        if Blocked {
            return Err(ApiError::Denied);
        }
        Tx.execute("DELETE FROM sessions WHERE account=$1", &[&Account]).await?;
        let Ticket = Issue()?;
        let Session = Tx
            .query_one(
                "INSERT INTO sessions(account,expires_at,ticket_hash,ticket_until)
            VALUES ($1,clock_timestamp()+make_interval(secs=>$2),$3,clock_timestamp()+make_interval(secs=>$4))
            RETURNING id",
                &[
                    &Account,
                    &(SESSION_SECONDS as f64),
                    &TicketHash(&Ticket, Binding),
                    &(PAIR_SECONDS as f64),
                ],
            )
            .await?
            .get(0);
        let Cred = Grant(
            &Tx,
            Principal {
                Session,
                Account,
                Client: Client::Link,
                Remaining: SESSION_SECONDS as i64,
            },
            self,
        )
        .await?;
        Tx.commit().await?;
        Ok((Cred, Ticket))
    }

    pub async fn Redeem(&self, Pair: &Pair) -> ApiResult<Credentials> {
        let mut Db = self.Db.get().await?;
        let Tx = Db.transaction().await?;
        let Hash = TicketHash(&Pair.Ticket, &DigestOf(&Pair.Verifier));
        let Row = Tx
            .query_opt(
                "UPDATE sessions s SET ticket_hash=NULL FROM accounts a
            WHERE s.account=a.uuid AND NOT a.blocked AND s.ticket_hash=$1
            AND s.ticket_until>clock_timestamp() AND s.expires_at>clock_timestamp()
            RETURNING s.id,s.account,floor(extract(epoch FROM s.expires_at-clock_timestamp()))::bigint",
                &[&Hash],
            )
            .await?
            .ok_or(ApiError::Invalid)?;
        let Cred = Grant(
            &Tx,
            Principal {
                Session: Row.get(0),
                Account: Row.get(1),
                Client: Client::Desktop,
                Remaining: Row.get(2),
            },
            self,
        )
        .await?;
        Tx.commit().await?;
        Ok(Cred)
    }

    pub async fn Authorize(&self, Access: &str, Required: Option<Client>) -> ApiResult<Principal> {
        let Row = self
            .Db
            .get()
            .await?
            .query_opt(
                "SELECT s.id,s.account,g.client,
            floor(extract(epoch FROM s.expires_at-clock_timestamp()))::bigint
            FROM sessions s JOIN grants g ON s.id=g.session_id JOIN accounts a ON a.uuid=s.account
            WHERE g.digest=$1 AND g.kind='access' AND NOT g.used AND NOT a.blocked
            AND g.expires_at>clock_timestamp() AND s.expires_at>clock_timestamp()",
                &[&Hash(Access)],
            )
            .await?
            .ok_or(ApiError::Invalid)?;
        let Client = Role(Row.get(2))?;
        if Required.is_some_and(|R| R != Client) {
            return Err(ApiError::Denied);
        }
        Ok(Principal {
            Session: Row.get(0),
            Account: Row.get(1),
            Client,
            Remaining: Row.get(3),
        })
    }

    pub async fn Rotate(&self, Secret: &str) -> ApiResult<Credentials> {
        let Digest = Hash(Secret);
        let mut Db = self.Db.get().await?;
        let Tx = Db.transaction().await?;
        let Row = Tx
            .query_opt(
                "SELECT s.id,s.account,g.client,
            floor(extract(epoch FROM s.expires_at-clock_timestamp()))::bigint
            FROM sessions s JOIN grants g ON g.session_id=s.id JOIN accounts a ON s.account=a.uuid
            WHERE g.digest=$1 AND g.kind='refresh' AND g.expires_at>clock_timestamp()
            AND s.expires_at>clock_timestamp() AND NOT a.blocked FOR UPDATE OF s",
                &[&Digest],
            )
            .await?
            .ok_or(ApiError::Invalid)?;
        let Session: i64 = Row.get(0);
        // Check after taking the row lock, including when two refreshes arrive together.
        let Updated = Tx
            .execute("UPDATE grants SET used=true WHERE digest=$1 AND NOT used", &[&Digest])
            .await?;
        if Updated != 1 {
            Tx.execute("DELETE FROM sessions WHERE id=$1", &[&Session]).await?;
            Tx.commit().await?;
            eprintln!("[Bedboard:Auth] Refresh reuse revoked a paired session");
            return Err(ApiError::Invalid);
        }
        // Used grants remain until session expiry for reuse detection. Bound their growth.
        self.Cache.Limit(&format!("renew:{Session}"), 6, 60).await?;
        let Cred = Grant(
            &Tx,
            Principal {
                Session,
                Account: Row.get(1),
                Client: Role(Row.get(2))?,
                Remaining: Row.get(3),
            },
            self,
        )
        .await?;
        Tx.commit().await?;
        Ok(Cred)
    }

    pub async fn Revoke(&self, Token: &str) -> ApiResult<()> {
        let Deleted = self
            .Db
            .get()
            .await?
            .execute(
                "DELETE FROM sessions s USING grants g
            WHERE s.id=g.session_id AND g.digest=$1 AND NOT g.used AND g.expires_at>clock_timestamp()",
                &[&Hash(Token)],
            )
            .await?;
        if Deleted == 0 {
            return Err(ApiError::Invalid);
        }
        Ok(())
    }

    pub async fn Prune(&self) -> ApiResult<()> {
        self.Db.get().await?.batch_execute("DELETE FROM sessions WHERE expires_at<=clock_timestamp();
            DELETE FROM libraries WHERE expires_at<=clock_timestamp();
            UPDATE sessions SET ticket_hash=NULL WHERE ticket_hash IS NOT NULL AND ticket_until<=clock_timestamp();
            DELETE FROM accounts a WHERE NOT a.blocked AND NOT EXISTS (SELECT 1 FROM sessions s WHERE s.account=a.uuid);").await?;
        Ok(())
    }
}
