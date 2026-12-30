use crate::{
    Network::{self, Response},
    Protocol::{Identity, PublicId, Username},
    Stats::{ProfileIssue, Stats, TTL},
    Vault::{Key, Protect},
};
use qck_native_app::{Storage, Work::JobToken};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const QUOTA: usize = 300;
const WINDOW: u64 = 300;
const CACHE_LIMIT: usize = 384;
const DAY: u64 = 86_400;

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
pub struct Health {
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

pub enum Request {
    // Cache reads are separate from deliberate user lookups.
    Cached(Identity),
    Lookup(Identity),
    Set(Key),
    Remove,
    Clear,
    Health,
}

pub enum ResponseUi {
    Health(Health),
    Profile(Identity, Profile),
    Key(bool),
    Cleared(bool),
    CacheError,
}

#[derive(Default)]
struct Budget {
    Times: VecDeque<u64>,
    // These are aggregate UTC day counts. Never record who was requested.
    Days: VecDeque<(u64, u32)>,
    Until: u64,
}
impl Budget {
    fn Read(File: &Path, Time: u64) -> Self {
        let Load = || -> Option<Self> {
            let Some(Bytes) = Storage::ReadBounded(File, 16384).ok()? else {
                return Some(Self::default());
            };
            let V: Value = serde_json::from_slice(&Bytes).ok()?;
            let Times: VecDeque<u64> = serde_json::from_value(V["Times"].clone()).ok()?;
            let Days: VecDeque<(u64, u32)> = match V.get("Days") {
                Some(Data) => serde_json::from_value(Data.clone()).ok()?,
                None => VecDeque::new(),
            };
            if Times.len() > QUOTA
                || !Times.iter().is_sorted()
                || Days.len() > 30
                || !Days.iter().map(|Entry| Entry.0).is_sorted()
                || Days.iter().any(|D| D.1 > 100000)
            {
                return None;
            }
            Some(Self {
                Times,
                Days,
                Until: V["Until"].as_u64()?,
            })
        };
        let mut Res = Load().unwrap_or_else(|| Self {
            Until: Time + WINDOW,
            ..Self::default()
        });
        Res.Prune(Time);
        Res
    }
    fn Save(&self, File: &Path) -> bool {
        Storage::AtomicWrite(
            File,
            json!({"Times":self.Times,"Days":self.Days,"Until":self.Until})
                .to_string()
                .as_bytes(),
        )
        .is_ok()
    }
    fn Prune(&mut self, Time: u64) {
        let Day = Time / DAY;
        self.Days.retain(|D| D.0 <= Day && Day - D.0 < 30);
        if self.Times.back().is_some_and(|T| *T > Time) {
            // Retain a conservative cooldown when the system clock goes backwards.
            self.Times.clear();
            self.Until = self.Until.max(Time.saturating_add(WINDOW));
        }
        while self.Times.front().is_some_and(|T| T.saturating_add(WINDOW) <= Time) {
            self.Times.pop_front();
        }
        if self.Until <= Time {
            self.Until = 0;
        }
    }
    fn AvailableAt(&self) -> u64 {
        if self.Times.len() >= QUOTA {
            self.Until.max(self.Times[0].saturating_add(WINDOW))
        } else {
            self.Until
        }
    }
    fn Reserve(&mut self, Time: u64) -> Result<(), u64> {
        self.Prune(Time);
        let Until = self.AvailableAt();
        if Until > Time {
            return Err(Until);
        }
        self.Times.push_back(Time);
        let Today = Time / DAY;
        if let Some((_, Count)) = self.Days.back_mut().filter(|D| D.0 == Today) {
            *Count += 1;
        } else {
            self.Days.push_back((Today, 1));
        }
        Ok(())
    }
    fn Undo(&mut self) {
        self.Times.pop_back();
        if let Some((_, Count)) = self.Days.back_mut() {
            *Count = Count.saturating_sub(1);
            if *Count == 0 {
                self.Days.pop_back();
            }
        }
    }
    fn Observe(&mut self, R: &Response, Time: u64) {
        if R.Status == 429 || R.Remaining == Some(0) {
            let Default = if R.Status == 429 { 300 } else { 60 };
            let Delay = R.Retry.into_iter().chain(R.Reset).max().unwrap_or(Default).max(1);
            self.Until = self.Until.max(Time.saturating_add(Delay as u64));
        }
    }
}

struct Entry {
    Who: Identity,
    At: u64,
    Data: Arc<Stats>,
}
impl Entry {
    fn Read(V: &Value) -> Option<Self> {
        let Name = V["Name"].as_str()?;
        let Id = V["Id"].as_str()?;
        if !PublicId(Id) || !Username(Name) {
            return None;
        }
        // Older versions stored missed lookups as null for the full cache lifetime.
        // Ignore them on upgrade without throwing away successful profiles.
        let Data = Arc::new(Stats::Decode(&V["Data"])?);
        Some(Self {
            Who: Identity {
                Name: Name.to_owned(),
                Id: Id.to_owned(),
            },
            At: V["At"].as_u64()?,
            Data,
        })
    }
}

#[derive(Default)]
struct Store {
    Rows: VecDeque<Entry>,
}
impl Store {
    fn Read(File: &Path, Time: u64) -> Self {
        let Load = || -> Option<VecDeque<Entry>> {
            let Data = Storage::ReadBounded(File, 4 * 1024 * 1024).ok()??;
            let V: Value = serde_json::from_slice(&Protect(&Data, false).ok()?).ok()?;
            Some(V.as_array()?.iter().take(CACHE_LIMIT).filter_map(Entry::Read).collect())
        };
        let mut Cache = Self {
            Rows: Load().unwrap_or_default(),
        };
        if Cache.Prune(Time) {
            let _ = Cache.Save(File);
        }
        Cache
    }
    fn Save(&self, File: &Path) -> bool {
        let Rows: Vec<Value> = self
            .Rows
            .iter()
            .map(|E| json!({"Name":E.Who.Name,"Id":E.Who.Id,"At":E.At,"Data":E.Data.Encode()}))
            .collect();
        let Ok(Data) = Protect(Value::Array(Rows).to_string().as_bytes(), true) else {
            return false;
        };
        Storage::AtomicWrite(File, &Data).is_ok()
    }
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

pub struct Service {
    Root: PathBuf,
    Secret: Option<Key>,
    State: KeyState,
    Cache: Store,
    Limit: Budget,
    WriteFailed: bool,
}

impl Service {
    pub fn Load(Root: PathBuf) -> Self {
        let Now = Now();
        let (Secret, State) = match Key::Load(&Root) {
            Ok(Some(K)) => (Some(K), KeyState::Stored),
            Ok(None) => (None, KeyState::Missing),
            Err(()) => (None, KeyState::Unreadable),
        };
        let Limit = Budget::Read(&Root.join("Usage.json"), Now);
        let Cache = Store::Read(&Root.join("Stats.dpapi"), Now);
        Self {
            Root,
            Secret,
            State,
            Cache,
            Limit,
            WriteFailed: false,
        }
    }
    pub fn Health(&mut self, Time: u64) -> Health {
        self.Limit.Prune(Time);
        if self.Cache.Prune(Time) && !self.Cache.Save(&self.Root.join("Stats.dpapi")) {
            self.WriteFailed = true;
        }
        Health {
            State: self.State,
            Used: self.Limit.Times.len(),
            Today: self.Limit.Days.back().filter(|D| D.0 == Time / DAY).map_or(0, |D| D.1),
            Month: self.Limit.Days.iter().map(|D| D.1).sum(),
            Until: self.Limit.AvailableAt(),
            Cached: self.Cache.Rows.len(),
        }
    }
    pub fn Process(&mut self, Message: Request, Token: &JobToken, mut Publish: impl FnMut(ResponseUi)) {
        // A just-confirmed key edit or cache deletion must survive an immediate
        // close. Queued lookups and cache reads are discarded on shutdown.
        if !Token.Current() && !matches!(Message, Request::Set(_) | Request::Remove | Request::Clear) {
            return;
        }
        match Message {
            Request::Set(Secret) => {
                let Saved = Secret.Save(&self.Root).is_ok();
                if Saved {
                    self.State = KeyState::Stored;
                    self.Secret = Some(Secret);
                }
                Publish(ResponseUi::Key(Saved));
            }
            Request::Remove => {
                let Deleted = Key::Remove(&self.Root).is_ok();
                if Deleted {
                    self.State = KeyState::Missing;
                    self.Secret = None;
                }
                Publish(ResponseUi::Key(Deleted));
            }
            Request::Clear => {
                let Removed = match fs::remove_file(self.Root.join("Stats.dpapi")) {
                    Ok(()) => true,
                    Err(E) => E.kind() == std::io::ErrorKind::NotFound,
                };
                if Removed {
                    self.Cache.Rows.clear();
                }
                Publish(ResponseUi::Cleared(Removed));
            }
            Request::Health => {}
            Request::Cached(Who) => {
                let P = self.Query(&Who, false, Now(), |_, _| {
                    unreachable!("Cached lookups cannot use the network")
                });
                Publish(ResponseUi::Profile(Who, P));
            }
            Request::Lookup(Who) => {
                let P = self.Query(&Who, true, Now(), |Id, K| Network::Lookup(Id, K, Token));
                if Token.Current() {
                    Publish(ResponseUi::Profile(Who, P));
                }
            }
        }
        Publish(ResponseUi::Health(self.Health(Now())));
        if std::mem::take(&mut self.WriteFailed) {
            Publish(ResponseUi::CacheError);
        }
    }

    fn Query(
        &mut self,
        Who: &Identity,
        User: bool,
        Time: u64,
        Get: impl FnOnce(&str, &Key) -> Result<Response, ()>,
    ) -> Profile {
        if !PublicId(&Who.Id) || !Username(&Who.Name) {
            return Profile::Unavailable;
        }
        if self.Cache.Prune(Time) && !self.Cache.Save(&self.Root.join("Stats.dpapi")) {
            self.WriteFailed = true;
        }
        if let Some(P) = self.Cache.Find(Who) {
            return P;
        }
        if !User {
            return Profile::Manual;
        }
        if self.State == KeyState::Rejected {
            return Profile::Rejected;
        }
        let Some(K) = &self.Secret else {
            return Profile::Missing;
        };
        if let Err(At) = self.Limit.Reserve(Time) {
            return Profile::Limited(At);
        }
        let File = self.Root.join("Usage.json");
        // Persist each attempt before sending so restarts cannot reset the rolling cap.
        if !self.Limit.Save(&File) {
            self.Limit.Undo();
            return Profile::Storage;
        }
        let Start = Instant::now();
        let Ok(Reply) = Get(&Who.Id, K) else {
            return Profile::Offline;
        };
        self.Limit
            .Observe(&Reply, Time.saturating_add(Start.elapsed().as_secs()));
        if self.Limit.Until > 0 && !self.Limit.Save(&File) {
            self.WriteFailed = true;
        }
        let Data = match Reply.Status {
            401 | 403 => {
                self.State = KeyState::Rejected;
                return Profile::Rejected;
            }
            429 => return Profile::Limited(self.Limit.AvailableAt()),
            404 => return Profile::Unavailable,
            400 | 422 => return Profile::Error,
            200 => {
                let Ok(V) = serde_json::from_slice::<Value>(&Reply.Body) else {
                    return Profile::Error;
                };
                let Parsed = Stats::Parse(&V, &Who.Id, &Who.Name);
                if !matches!(Parsed, Err(ProfileIssue::Malformed)) {
                    self.State = KeyState::Accepted;
                }
                match Parsed {
                    Ok(Data) => Arc::new(Data),
                    Err(ProfileIssue::NoMatch) => return Profile::Unavailable,
                    Err(ProfileIssue::NoStats) => return Profile::NoStats,
                    Err(ProfileIssue::Malformed) => return Profile::Error,
                }
            }
            _ => return Profile::Offline,
        };
        self.Cache.Put(Entry {
            Who: Who.clone(),
            At: Time,
            Data: Data.clone(),
        });
        if !self.Cache.Save(&self.Root.join("Stats.dpapi")) {
            self.WriteFailed = true;
        }
        Profile::Ready(Data, Time)
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use qck_native_app::Work::Cancellation;
    fn Reply(Status: u32) -> Response {
        Response {
            Status,
            Remaining: None,
            Reset: None,
            Retry: None,
            Body: Vec::new(),
        }
    }
    fn TestData(Suffix: &str) -> PathBuf {
        std::env::temp_dir().join(format!("Bedboard-{}-{Suffix}", std::process::id()))
    }
    fn Fixture(Suffix: &str) -> (Service, Identity) {
        let mut S = Service::Load(TestData(Suffix));
        S.Secret = Key::Read(vec![b's'; 32]);
        S.State = KeyState::Stored;
        (
            S,
            Identity {
                Name: "Fixture".into(),
                Id: "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa".into(),
            },
        )
    }
    fn Cleanup(S: &Service) {
        for F in ["Usage.json", "Stats.dpapi", "Key.dpapi"] {
            let _ = fs::remove_file(S.Root.join(F));
        }
        let _ = fs::remove_dir(&S.Root);
    }
    #[test]
    fn LocalTrafficIsAggregateAndCountsOnlyAttempts() {
        let (mut S, W) = Fixture("Counts");
        let Day = Now() / DAY * DAY;
        let T = Day + 100;
        assert_eq!(S.Query(&W, false, T, |_, _| panic!()), Profile::Manual);
        assert_eq!(S.Health(T).Today, 0);
        assert_eq!(S.Query(&W, true, T, |_, _| Ok(Reply(422))), Profile::Error);
        assert_eq!(S.Query(&W, false, T + 1, |_, _| panic!()), Profile::Manual);
        let File = S.Root.join("Usage.json");
        let Stored = fs::read_to_string(&File).unwrap();
        assert!(!Stored.contains(&W.Name) && !Stored.contains(&W.Id) && !Stored.contains("synthetic"));
        S.Limit = Budget::Read(&File, T + 1);
        assert_eq!(S.Health(T + 1).Today, 1);
        assert_eq!(S.Health(T + DAY).Today, 0);
        assert_eq!(S.Health(T + DAY).Month, 1);
        S.Limit.Reserve(T + DAY).unwrap();
        S.Limit.Reserve(T + DAY).unwrap();
        S.Limit.Undo();
        assert_eq!(S.Health(T + DAY).Today, 1);
        assert_eq!(S.Health(T + 29 * DAY).Month, 2);
        assert_eq!(S.Health(T + 30 * DAY).Month, 1);
        assert_eq!(S.Health(T + 31 * DAY).Month, 0);
        Cleanup(&S);
    }
    #[test]
    fn RollingWindowPersistsAcrossRestarts() {
        let F = TestData("Limit").join("Usage.json");
        let mut L = Budget::default();
        for I in 0..300 {
            assert_eq!(L.Reserve(1000 + I / 2), Ok(()));
        }
        assert_eq!(L.Reserve(1299), Err(1300));
        assert!(L.Save(&F));
        let mut L = Budget::Read(&F, 1299);
        assert_eq!(L.Reserve(1299), Err(1300));
        assert_eq!(L.Reserve(1300), Ok(()));
        assert_eq!(L.Reserve(1300), Ok(()));
        assert_eq!(L.Reserve(1300), Err(1301));
        fs::remove_file(&F).unwrap();
        fs::remove_dir(F.parent().unwrap()).unwrap();
    }
    #[test]
    fn HeaderBackoffAndRejectedKeyStopRequests() {
        let (mut S, W) = Fixture("Header");
        let T = Now();
        assert_eq!(
            S.Query(&W, true, T, |_, _| Ok(Response {
                Retry: Some(45),
                Reset: Some(72),
                ..Reply(429)
            })),
            Profile::Limited(T + 72)
        );
        assert_eq!(S.Query(&W, true, T + 71, |_, _| panic!()), Profile::Limited(T + 72));
        assert_eq!(S.Query(&W, true, T + 72, |_, _| Ok(Reply(403))), Profile::Rejected);
        assert_eq!(S.State, KeyState::Rejected);
        assert_eq!(S.Query(&W, true, T + 80, |_, _| panic!()), Profile::Rejected);
        let mut L = Budget::default();
        L.Observe(
            &Response {
                Remaining: Some(0),
                Reset: Some(33),
                ..Reply(200)
            },
            T,
        );
        assert_eq!(L.Reserve(T + 32), Err(T + 33));
        assert_eq!(L.Reserve(T + 33), Ok(()));
        Cleanup(&S);
    }
    #[test]
    fn CacheOnlyNeverConnectsAndExpiredDataWaitsForUser() {
        let (mut S, W) = Fixture("Cache");
        let T = Now();
        assert_eq!(S.Query(&W, false, T, |_, _| panic!()), Profile::Manual);
        let Body=json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id,"stats":{"Bedwars":{"wins_bedwars":21}}}}).to_string().into_bytes();
        let Ready = S.Query(&W, true, T, |_, _| Ok(Response { Body, ..Reply(200) }));
        assert!(matches!(Ready, Profile::Ready(..)));
        assert_eq!(S.Query(&W, false, T + 1, |_, _| panic!()), Ready);
        assert_eq!(S.Query(&W, true, T + TTL - 1, |_, _| panic!()), Ready);
        let mut Reopened = Service::Load(S.Root.clone());
        assert_eq!(Reopened.Query(&W, true, T + 3, |_, _| panic!()), Ready);
        let Alias = Identity {
            Name: "Another".into(),
            ..W.clone()
        };
        assert_eq!(S.Query(&Alias, false, T + 4, |_, _| panic!()), Profile::Manual);
        let Body=json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id,"stats":{"Bedwars":{"wins_bedwars":21}}}}).to_string().into_bytes();
        assert_eq!(
            S.Query(&Alias, true, T + 5, |_, _| Ok(Response { Body, ..Reply(200) })),
            Profile::Unavailable
        );
        assert_eq!(S.Query(&W, true, T + 6, |_, _| panic!()), Ready);
        assert_eq!(S.Query(&W, false, T + TTL, |_, _| panic!()), Profile::Manual);
        assert_eq!(S.Query(&W, true, T + TTL, |_, _| Err(())), Profile::Offline);
        assert_eq!(S.Limit.Times.len(), 1);
        Cleanup(&S);
    }
    #[test]
    fn FailedProfilesCanRecoverImmediatelyAndKeysAreReplaceable() {
        let (mut S, W) = Fixture("Empty");
        let T = Now();
        let Token = Cancellation::default();
        let Body = br#"{"success":true,"player":null}"#.to_vec();
        assert_eq!(
            S.Query(&W, true, T, |_, _| Ok(Response { Body, ..Reply(200) })),
            Profile::Unavailable
        );
        assert_eq!(S.Query(&W, false, T + 1, |_, _| panic!()), Profile::Manual);
        assert_eq!(S.Query(&W, true, T + 1, |_, _| Ok(Reply(404))), Profile::Unavailable);
        assert_eq!(S.Health(T + 1).Cached, 0);
        let Body=json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id,"stats":{"Bedwars":{"wins_bedwars":2}}}}).to_string().into_bytes();
        let Ready = S.Query(&W, true, T + 2, |_, _| Ok(Response { Body, ..Reply(200) }));
        assert!(matches!(Ready, Profile::Ready(..)));
        assert_eq!(S.Query(&W, true, T + 2, |_, _| panic!()), Ready);
        assert_eq!(S.Health(T + 2).Cached, 1);
        assert_eq!(S.Health(T + 2).Used, 3);
        S.Process(Request::Set(Key::Read(vec![b'q'; 36]).unwrap()), &Token.Token(), |_| {});
        assert!(Key::Load(&S.Root).unwrap().is_some());
        S.Process(Request::Clear, &Token.Token(), |_| {});
        S.Process(Request::Remove, &Token.Token(), |_| {});
        assert_eq!(S.Query(&W, true, T + 2, |_, _| panic!()), Profile::Missing);
        assert!(Key::Load(&S.Root).unwrap().is_none());
        Cleanup(&S);
    }
    #[test]
    fn UpgradeSkipsOldMissesAndKeepsGoodStats() {
        let (S, W) = Fixture("OldCache");
        let T = Now();
        let Other = Identity {
            Name: "OldCache".into(),
            Id: "bbbbbbbbbbbb4bbb8bbbbbbbbbbbbbbb".into(),
        };
        let Good = Stats::Example(1);
        let Rows = json!([
            {"Name":W.Name,"Id":W.Id,"At":T,"Data":null},
            {"Name":Other.Name,"Id":Other.Id,"At":T,"Data":Good.Encode()}
        ]);
        let Bytes = Protect(Rows.to_string().as_bytes(), true).unwrap();
        Storage::AtomicWrite(&S.Root.join("Stats.dpapi"), &Bytes).unwrap();
        let mut Reopened = Service::Load(S.Root.clone());
        assert_eq!(Reopened.Health(T).Cached, 1);
        assert_eq!(Reopened.Query(&W, false, T, |_, _| panic!()), Profile::Manual);
        assert_eq!(
            Reopened.Query(&Other, false, T, |_, _| panic!()),
            Profile::Ready(Arc::new(Good), T)
        );
        Cleanup(&S);
    }
    #[test]
    fn IncompleteRepliesAndMissingStatsAreNotIdentityMisses() {
        let (mut S, W) = Fixture("ProfileFailures");
        let T = Now();
        for (V, Expected) in [
            (
                json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id,"achievements":{"bedwars_level":200}}}),
                Profile::NoStats,
            ),
            (json!({"success":false,"player":null}), Profile::Error),
            (json!({"success":true}), Profile::Error),
            (json!({"success":true,"player":{}}), Profile::Error),
            (
                json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id}}),
                Profile::NoStats,
            ),
            (
                json!({"success":true,"player":{"displayname":W.Name,"uuid":W.Id,"stats":{"Bedwars":{}}}}),
                Profile::NoStats,
            ),
        ] {
            let Body = V.to_string().into_bytes();
            assert_eq!(
                S.Query(&W, true, T, |_, _| Ok(Response { Body, ..Reply(200) })),
                Expected
            );
        }
        assert_eq!(S.Health(T).Cached, 0);
        assert_eq!(S.Health(T).Used, 6);
        Cleanup(&S);
    }
}
