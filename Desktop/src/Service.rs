use crate::{
    Network::{self, Response},
    Protocol::{Identity, Username},
    Stats::{Stats, TTL},
    Vault::Key,
};
use qck_native_app::Work::JobToken;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
#[cfg(feature = "hosted")]
pub mod Hosted;

#[cfg(any(test, not(feature = "hosted")))]
mod Developer;
#[cfg(not(feature = "hosted"))]
pub use Developer::Service;

const CACHE_LIMIT: usize = 384;

pub fn Now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum KeyState {
    #[default]
    Missing,
    Stored,
    Accepted,
    Rejected,
    #[cfg_attr(feature = "hosted", allow(dead_code))]
    Unreadable,
}
impl KeyState {
    pub fn Label(self) -> &'static str {
        match self {
            Self::Missing => "No key saved",
            Self::Stored => "Saved on this PC",
            Self::Accepted => "Key accepted",
            Self::Rejected => "Key expired or rejected",
            Self::Unreadable => "Saved key unavailable",
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Account {
    #[default]
    SignedOut,
    Waiting,
    Connected,
    Paused,
    Expired,
    Failed,
    Unconfirmed,
}
impl Account {
    pub fn SignedIn(self) -> bool {
        matches!(self, Self::Connected | Self::Paused)
    }
    pub fn Label(self) -> &'static str {
        match self {
            Self::SignedOut => "Sign in",
            Self::Waiting => "Pairing",
            Self::Connected => "Paired",
            Self::Paused => "Stats offline",
            Self::Expired => "Sign in again",
            Self::Failed => "Pairing failed",
            Self::Unconfirmed => "Signed out",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Health {
    #[cfg(feature = "hosted")]
    pub Library: bool,
    #[cfg(feature = "hosted")]
    pub Owner: Option<[u8; 32]>,
    pub Account: Account,
    pub Expires: u64,
    pub State: KeyState,
    pub Used: usize,
    pub Today: u32,
    pub Month: u32,
    pub Until: u64,
    pub Cached: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    Ready(Arc<Stats>, u64),
    Loading,
    Manual,
    Missing,
    Rejected,
    Limited(u64),
    Unavailable,
    NoStats,
    Offline,
    Error,
    #[cfg_attr(feature = "hosted", allow(dead_code))]
    Storage,
}

impl Profile {
    pub fn CanRetry(&self) -> bool {
        matches!(
            self,
            Self::Unavailable | Self::NoStats | Self::Offline | Self::Error | Self::Storage
        )
    }
}

#[cfg(feature = "hosted")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transfer {
    Upload,
    Merge,
    Delete,
}
#[cfg(feature = "hosted")]
pub enum Archive {
    Uploaded,
    Data(Box<crate::Saved::Saved>),
    Deleted,
    Empty,
    Failed,
}

pub enum Request {
    #[cfg(feature = "hosted")]
    Transfer(Transfer, [u8; 32], Option<Box<crate::Saved::Saved>>),
    // Cache reads are separate from deliberate user lookups.
    Cached(Identity),
    Lookup(Identity),
    Set(Key),
    Remove,
    Clear,
    Health,
    Pair,
    SignOut,
}

pub enum ResponseUi {
    #[cfg(feature = "hosted")]
    Archive([u8; 32], Archive),
    Health(Health),
    Profile(Identity, Profile),
    #[cfg_attr(feature = "hosted", allow(dead_code))]
    Key(bool),
    Cleared(bool),
    #[cfg_attr(feature = "hosted", allow(dead_code))]
    CacheError,
}

struct Entry {
    Who: Identity,
    At: u64,
    Data: Arc<Stats>,
}
#[derive(Default)]
struct Store {
    Rows: VecDeque<Entry>,
}
impl Store {
    fn Prune(&mut self, Time: u64) -> bool {
        let Before = self.Rows.len();
        self.Rows.retain(|E| E.At <= Time && Time - E.At < TTL);
        Before != self.Rows.len()
    }
    fn Find(&self, Who: &Identity) -> Option<Profile> {
        self.Rows
            .iter()
            .find(|E| E.Who.Id == Who.Id && E.Who.Name.eq_ignore_ascii_case(&Who.Name))
            .map(|E| Profile::Ready(E.Data.clone(), E.At))
    }
    fn Put(&mut self, Entry: Entry) {
        self.Rows.retain(|E| E.Who.Id != Entry.Who.Id);
        if self.Rows.len() >= CACHE_LIMIT {
            self.Rows.pop_front();
        }
        self.Rows.push_back(Entry);
    }
}
