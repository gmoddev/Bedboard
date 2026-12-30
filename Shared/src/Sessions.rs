//! Wire types for the dashboard and service. Credentials have no Debug implementation.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

pub const CHALLENGE_SECONDS: u64 = 60;
pub const PAIR_SECONDS: u64 = 120;
pub const ACCESS_SECONDS: u64 = 900;
pub const SESSION_SECONDS: u64 = 86_400;

pub fn Host(S: &str) -> bool {
    (3..=253).contains(&S.len())
        && S.contains('.')
        && S.rsplit('.')
            .next()
            .is_some_and(|T| T.len() >= 2 && T.bytes().all(|C| C.is_ascii_lowercase()))
        && S.split('.').all(|L| {
            (1..=63).contains(&L.len())
                && !L.starts_with('-')
                && !L.ends_with('-')
                && L.bytes()
                    .all(|C| C.is_ascii_lowercase() || C.is_ascii_digit() || C == b'-')
        })
}

pub fn CanonicalId(S: &str) -> bool {
    crate::PublicId(S) && !S.bytes().any(|C| C.is_ascii_uppercase()) && S.bytes().any(|C| C != b'0')
}

pub fn Code(S: &str) -> bool {
    S.len() == 64 && S.bytes().all(|C| C.is_ascii_hexdigit() && !C.is_ascii_uppercase())
}

pub fn DigestOf(S: &str) -> String {
    hex::encode(Sha256::digest(S.as_bytes()))
}

pub fn Random() -> Option<String> {
    let mut Bytes = [0u8; 32];
    getrandom::fill(&mut Bytes).ok()?;
    let Text = hex::encode(Bytes);
    Bytes.zeroize();
    Some(Text)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Client {
    Desktop,
    Link,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub Ticket: String,
    pub Verifier: String,
}

impl Drop for Pair {
    fn drop(&mut self) {
        self.Ticket.zeroize();
        self.Verifier.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub Account: String,
    pub Client: Client,
    pub Access: String,
    pub Refresh: String,
    pub ExpiresIn: u64,
    pub SessionRemaining: u64,
    pub StatsEnabled: bool,
    #[serde(default)]
    pub LibraryEnabled: bool,
}

impl Credentials {
    pub fn Valid(&self, Client: Client, Account: &str) -> bool {
        self.Client == Client
            && CanonicalId(Account)
            && self.Account == Account
            && Code(&self.Access)
            && Code(&self.Refresh)
            && self.Access != self.Refresh
            && (1..=ACCESS_SECONDS).contains(&self.ExpiresIn)
            && (self.ExpiresIn..=SESSION_SECONDS).contains(&self.SessionRemaining)
    }
}

impl Drop for Credentials {
    fn drop(&mut self) {
        self.Access.zeroize();
        self.Refresh.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerStats {
    pub Account: String,
    pub Age: u64,
    pub Stats: serde_json::Value,
}

#[cfg(test)]
mod Tests {
    use super::*;

    #[test]
    fn StrictOriginAndAccount() {
        assert!(Host("stats.example.invalid"));
        for Bad in [
            "",
            "127.0.0.1",
            "one",
            "host.test:443",
            "a.test/path",
            "a.b.",
            "a.test@",
            "-a.test",
            "a..test",
            "A.test",
            "a.test\n",
        ] {
            assert!(!Host(Bad));
        }
        assert!(!CanonicalId(&"0".repeat(32)));
        assert!(!CanonicalId(&"A".repeat(32)));
        assert!(CanonicalId(&"a".repeat(32)));
        let A = Random().unwrap();
        assert!(Code(&A));
        assert_ne!(A, Random().unwrap());
        assert!(!Code(&format!("{A} ")));
    }

    #[test]
    fn AGrantIsBoundToOneAccountAndClient() {
        let Account = "1".repeat(32);
        let mut Grant = Credentials {
            Account: Account.clone(),
            Client: Client::Desktop,
            Access: Random().unwrap(),
            Refresh: Random().unwrap(),
            ExpiresIn: ACCESS_SECONDS,
            SessionRemaining: SESSION_SECONDS,
            StatsEnabled: true,
            LibraryEnabled: true,
        };
        assert!(Grant.Valid(Client::Desktop, &Account));
        assert!(!Grant.Valid(Client::Link, &Account));
        assert!(!Grant.Valid(Client::Desktop, &"2".repeat(32)));
        Grant.SessionRemaining = 0;
        assert!(!Grant.Valid(Client::Desktop, &Account));
    }
}
