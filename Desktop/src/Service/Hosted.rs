//! One worker owns both grants and the desktop verifier. No credential or profile
//! from a paired session is written to the dashboard's data directory.
use super::*;
use crate::Bridge::{
    Pairing::{Exchange, Reply},
    Peer,
};
use crate::Saved::Saved;
use bedboard_shared::Library::{Library, MAX_LIBRARY_BYTES};
use bedboard_shared::Sessions::{
    CanonicalId, Client, Code, Credentials, DigestOf, Host, Pair, PlayerStats, Random, PAIR_SECONDS,
};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};
use zeroize::Zeroizing;

enum Call<'a> {
    Pair(&'a Pair),
    Refresh(&'a str),
    Logout(&'a str),
    Player(&'a str, &'a Identity),
    Library(&'a str, Transfer, Option<&'a Library>),
}

trait Transport {
    fn Send(&self, Call: Call<'_>) -> Result<Response, ()>;
}

struct Https<'a>(&'a JobToken);

impl Transport for Https<'_> {
    fn Send(&self, Call: Call<'_>) -> Result<Response, ()> {
        let Hostname = crate::SERVICE_HOST;
        if !Host(Hostname) {
            return Err(());
        }
        let mut Headers = Vec::with_capacity(256);
        Headers.extend("Accept: application/json\r\nCache-Control: no-store\r\n".encode_utf16());
        let mut Body = Zeroizing::new(Vec::new());
        let (Method, Path, Token) = match Call {
            Call::Pair(Pair) => {
                Headers.extend("Content-Type: application/json\r\n".encode_utf16());
                serde_json::to_writer(&mut *Body, Pair).map_err(|_| ())?;
                ("POST", "/v1/auth/pair".into(), None)
            }
            Call::Refresh(Token) => ("POST", "/v1/auth/refresh".into(), Some(Token)),
            Call::Logout(Token) => ("POST", "/v1/auth/logout".into(), Some(Token)),
            Call::Library(Token, Op, Data) => {
                let Method = match Op {
                    Transfer::Upload => {
                        Headers.extend("Content-Type: application/json\r\n".encode_utf16());
                        serde_json::to_writer(&mut *Body, Data.ok_or(())?).map_err(|_| ())?;
                        if Body.len() > MAX_LIBRARY_BYTES {
                            return Err(());
                        }
                        "POST"
                    }
                    Transfer::Merge => "GET",
                    Transfer::Delete => "DELETE",
                };
                (Method, "/v1/library".into(), Some(Token))
            }
            Call::Player(Token, Who) if Username(&Who.Name) && CanonicalId(&Who.Id) => {
                Headers.extend(format!("X-Bedboard-Player: {}\r\n", Who.Name).encode_utf16());
                ("GET", format!("/v1/player/{}", Who.Id), Some(Token))
            }
            _ => return Err(()),
        };
        if let Some(Token) = Token {
            if !Code(Token) {
                return Err(());
            }
            Headers.extend("Authorization: Bearer ".encode_utf16());
            Headers.extend(Token.encode_utf16());
            Headers.extend("\r\n".encode_utf16());
        }
        Headers.push(0);
        Network::Send(Hostname, Method, &Path, Headers, &Body, MAX_LIBRARY_BYTES, self.0)
    }
}

struct Session {
    Grant: Credentials,
    RefreshAt: Instant,
    End: Instant,
}

fn Decode(Reply: Response, Id: &str, Start: Instant) -> Result<Session, ()> {
    let Body = Zeroizing::new(Reply.Body);
    if Reply.Status != 200 {
        return Err(());
    }
    let Grant: Credentials = serde_json::from_slice(&Body).map_err(|_| ())?;
    if !Grant.Valid(Client::Desktop, Id) {
        return Err(());
    }
    let End = Start + Duration::from_secs(Grant.SessionRemaining);
    let RefreshAt = if Grant.ExpiresIn >= Grant.SessionRemaining {
        End
    } else {
        Start + Duration::from_secs(Grant.ExpiresIn.saturating_sub(45))
    };
    Ok(Session { Grant, RefreshAt, End })
}

#[derive(Default)]
struct AccountWorker {
    Pending: Option<(Zeroizing<String>, Instant)>,
    Current: Option<Session>,
    Status: Health,
    Cache: Store,
}

impl AccountWorker {
    fn End(&mut self, Portal: &Exchange, Status: Account) {
        Portal.Clear();
        *self = Self::default();
        self.Status.Account = Status;
    }

    fn Begin(&mut self, Portal: &Exchange) {
        if self.Current.is_some() || self.Pending.is_some() {
            return;
        }
        let Some(Verifier) = Random() else {
            self.Status.Account = Account::Failed;
            return;
        };
        Portal.Begin(DigestOf(&Verifier));
        self.Pending = Some((
            Zeroizing::new(Verifier),
            Instant::now() + Duration::from_secs(PAIR_SECONDS),
        ));
        self.Status.Account = Account::Waiting;
        self.Status.Expires = Now() + PAIR_SECONDS;
    }

    fn Set(&mut self, Session: Session) {
        self.Status.Library = Session.Grant.LibraryEnabled;
        self.Status.Owner = Session.Grant.Account.as_bytes().try_into().ok();
        self.Status.Account = if Session.Grant.StatsEnabled {
            Account::Connected
        } else {
            Account::Paused
        };
        self.Status.Expires = Now() + Session.End.saturating_duration_since(Instant::now()).as_secs();
        self.Current = Some(Session);
    }

    fn SignOut(&mut self, Portal: &Exchange, Http: &impl Transport) {
        let Session = self.Current.take();
        self.End(Portal, Account::SignedOut);
        if let Some(Session) = Session {
            if !matches!(
                Http.Send(Call::Logout(&Session.Grant.Refresh)),
                Ok(Response { Status: 204 | 401, .. })
            ) {
                self.Status.Account = Account::Unconfirmed;
            }
        }
    }

    fn Check(&mut self, Portal: &Exchange, Http: &impl Transport) {
        let Start = Instant::now();
        if self.Pending.as_ref().is_some_and(|(_, Deadline)| Start >= *Deadline)
            || self.Current.as_ref().is_some_and(|S| Start >= S.End)
        {
            self.End(Portal, Account::Expired);
            return;
        }
        match Portal.Take() {
            None => {}
            Some(Reply::Lost | Reply::Failed) => {
                let State = if self.Current.is_some() {
                    Account::Expired
                } else {
                    Account::Failed
                };
                self.End(Portal, State);
            }
            Some(Reply::Ticket(Id, mut Ticket)) => {
                let Some((mut Verifier, _)) = self.Pending.take() else {
                    return;
                };
                let Pair = Pair {
                    Ticket: std::mem::take(&mut *Ticket),
                    Verifier: std::mem::take(&mut *Verifier),
                };
                match Http.Send(Call::Pair(&Pair)).and_then(|R| Decode(R, &Id, Start)) {
                    Ok(New) => self.Set(New),
                    Err(()) => self.End(Portal, Account::Failed),
                }
            }
        }
    }

    fn Access(&mut self, Portal: &Exchange, Http: &impl Transport) -> Result<(), Profile> {
        let Some(Session) = self.Current.as_ref() else {
            return Err(Profile::Missing);
        };
        let Start = Instant::now();
        if Start >= Session.RefreshAt {
            // A lost refresh reply is ambiguous. Never reuse a submitted refresh token.
            let Next = Http
                .Send(Call::Refresh(&Session.Grant.Refresh))
                .and_then(|R| Decode(R, &Session.Grant.Account, Start));
            match Next {
                Ok(New)
                    if New.Grant.Refresh != Session.Grant.Refresh && New.Grant.Access != Session.Grant.Access =>
                {
                    self.Set(New)
                }
                _ => {
                    self.End(Portal, Account::Expired);
                    return Err(Profile::Rejected);
                }
            }
        }
        Ok(())
    }

    fn Transfer(
        &mut self,
        Op: Transfer,
        Owner: [u8; 32],
        Copy: Option<Box<Saved>>,
        Portal: &Exchange,
        Http: &impl Transport,
    ) -> Archive {
        if self.Status.Owner != Some(Owner) || !self.Status.Library {
            return Archive::Failed;
        }
        // A rotation may change the optional service permissions.
        if self.Access(Portal, Http).is_err() || !self.Status.Library {
            return Archive::Failed;
        }
        let Some(Session) = self.Current.as_ref() else {
            return Archive::Failed;
        };
        let Data = Copy.and_then(|C| C.Export());
        if Op == Transfer::Upload && Data.is_none() {
            return Archive::Failed;
        }
        let Ok(Reply) = Http.Send(Call::Library(&Session.Grant.Access, Op, Data.as_ref())) else {
            return Archive::Failed;
        };
        match (Reply.Status, Op) {
            (204, Transfer::Upload) => Archive::Uploaded,
            (204, Transfer::Delete) => Archive::Deleted,
            (404, Transfer::Merge) => Archive::Empty,
            (200, Transfer::Merge) => serde_json::from_slice(&Reply.Body)
                .ok()
                .and_then(Saved::Import)
                .map(|Data| Archive::Data(Box::new(Data)))
                .unwrap_or(Archive::Failed),
            (401, _) => {
                self.End(Portal, Account::Expired);
                Archive::Failed
            }
            _ => Archive::Failed,
        }
    }

    fn Query(&mut self, Who: &Identity, Manual: bool, Portal: &Exchange, Http: &impl Transport) -> Profile {
        let Time = Now();
        if !CanonicalId(&Who.Id) || !Username(&Who.Name) {
            return Profile::Unavailable;
        }
        self.Cache.Prune(Time);
        if let Some(Row) = self.Cache.Find(Who) {
            return Row;
        }
        if !Manual {
            return Profile::Manual;
        }
        if self.Status.Until > Time {
            return Profile::Limited(self.Status.Until);
        }
        if let Err(Status) = self.Access(Portal, Http) {
            return Status;
        }
        let Some(Session) = &self.Current else {
            return Profile::Missing;
        };
        if !Session.Grant.StatsEnabled {
            return Profile::Missing;
        }
        let Ok(Response) = Http.Send(Call::Player(&Session.Grant.Access, Who)) else {
            return Profile::Offline;
        };
        match Response.Status {
            200 => {
                let Ok(Record) = serde_json::from_slice::<PlayerStats>(&Response.Body) else {
                    return Profile::Error;
                };
                if Record.Account != Who.Id || Record.Age >= TTL {
                    return Profile::Error;
                }
                let Some(Stats) = Stats::Decode(&Record.Stats) else {
                    return Profile::Error;
                };
                let At = Time.saturating_sub(Record.Age);
                let Data = Arc::new(Stats);
                self.Cache.Put(Entry {
                    Who: Who.clone(),
                    At,
                    Data: Data.clone(),
                });
                Profile::Ready(Data, At)
            }
            401 | 403 => {
                self.End(Portal, Account::Expired);
                Profile::Rejected
            }
            429 => {
                let Until = Now() + u64::from(Response.Retry.unwrap_or(60).max(1));
                self.Status.Until = Until;
                Profile::Limited(Until)
            }
            404 => Profile::Unavailable,
            400 | 422 => Profile::Error,
            _ => Profile::Offline,
        }
    }
}

pub fn Run(Queue: Receiver<Request>, Cancel: &JobToken, Peer: &Peer, mut Publish: impl FnMut(ResponseUi)) {
    let Http = Https(Cancel);
    let Portal = &Peer.Portal;
    let mut State = AccountWorker::default();
    let mut Last = None;
    while Cancel.Current() {
        State.Check(Portal, &Http);
        if Last != Some(State.Status) {
            Publish(ResponseUi::Health(State.Status));
            Last = Some(State.Status);
        }
        match Queue.recv_timeout(Duration::from_millis(200)) {
            Ok(Request::Pair) => State.Begin(Portal),
            Ok(Request::SignOut) => State.SignOut(Portal, &Http),
            Ok(Request::Health) => Last = None,
            Ok(Request::Transfer(Op, Owner, Copy)) => {
                let Result = State.Transfer(Op, Owner, Copy, Portal, &Http);
                State.Check(Portal, &Http);
                Publish(ResponseUi::Archive(
                    Owner,
                    if State.Status.Owner == Some(Owner) {
                        Result
                    } else {
                        Archive::Failed
                    },
                ));
            }
            Ok(Request::Lookup(Who)) => {
                let Result = State.Query(&Who, true, Portal, &Http);
                State.Check(Portal, &Http);
                if State.Status.Account.SignedIn() || !matches!(Result, Profile::Ready(..)) {
                    Publish(ResponseUi::Profile(Who, Result));
                }
            }
            Ok(Request::Cached(Who)) => {
                Publish(ResponseUi::Profile(
                    Who.clone(),
                    State.Query(&Who, false, Portal, &Http),
                ));
            }
            Ok(Request::Clear) => {
                State.Cache = Store::default();
                Publish(ResponseUi::Cleared(true));
            }
            Ok(Request::Set(K)) => drop(K),
            Ok(Request::Remove) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Portal.Clear();
}

#[cfg(test)]
mod Tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const ID: &str = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";

    struct Stub {
        Responses: RefCell<VecDeque<Response>>,
        Lookups: Cell<usize>,
        Refreshes: Cell<usize>,
    }

    impl Stub {
        fn New() -> Self {
            Self {
                Responses: RefCell::default(),
                Lookups: Cell::new(0),
                Refreshes: Cell::new(0),
            }
        }
        fn Reply(&self, Status: u32, Body: Vec<u8>) {
            self.Responses.borrow_mut().push_back(Response {
                Status,
                Remaining: None,
                Reset: None,
                Retry: Some(32),
                Body,
            });
        }
        fn Grant(&self, Client: Client) {
            let Data = Credentials {
                Account: ID.into(),
                Client,
                Access: Random().unwrap(),
                Refresh: Random().unwrap(),
                ExpiresIn: 900,
                SessionRemaining: 3600,
                StatsEnabled: true,
                LibraryEnabled: true,
            };
            self.Reply(200, serde_json::to_vec(&Data).unwrap());
        }
        fn Stats(&self, Id: &str, Age: u64) {
            self.Reply(
                200,
                serde_json::to_vec(&PlayerStats {
                    Account: Id.to_owned(),
                    Age,
                    Stats: Stats::Example(1).Encode(),
                })
                .unwrap(),
            );
        }
    }

    impl Transport for Stub {
        fn Send(&self, Call: Call<'_>) -> Result<Response, ()> {
            match Call {
                Call::Pair(P) => assert!(Code(&P.Ticket) && Code(&P.Verifier)),
                Call::Refresh(_) => self.Refreshes.set(self.Refreshes.get() + 1),
                Call::Player(_, _) => self.Lookups.set(self.Lookups.get() + 1),
                Call::Library(..) | Call::Logout(_) => {}
            }
            self.Responses.borrow_mut().pop_front().ok_or(())
        }
    }

    fn Fixture(Role: Client) -> (AccountWorker, Exchange, Stub, Identity) {
        let Portal = Exchange::default();
        let mut State = AccountWorker::default();
        let Http = Stub::New();
        State.Begin(&Portal);
        assert_eq!(State.Status.Account, Account::Waiting);
        let Binding = DigestOf(&State.Pending.as_ref().unwrap().0);
        Http.Grant(Role);
        Portal
            .Receive(format!("!{Binding} {ID} {}", Random().unwrap()).as_bytes())
            .unwrap();
        State.Check(&Portal, &Http);
        (
            State,
            Portal,
            Http,
            Identity {
                Id: ID.into(),
                Name: "Juniper".into(),
            },
        )
    }

    #[test]
    fn HostedSessionsAreIsolatedAndRequestsAreManual() {
        let (mut State, Portal, Http, Who) = Fixture(Client::Desktop);
        assert_eq!(State.Status.Account, Account::Connected);
        assert_eq!(State.Query(&Who, false, &Portal, &Http), Profile::Manual);
        assert_eq!(Http.Lookups.get(), 0);
        Http.Stats(ID, 60);
        let Ready = State.Query(&Who, true, &Portal, &Http);
        assert!(matches!(Ready, Profile::Ready(..)));
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Ready);
        assert_eq!(State.Query(&Who, false, &Portal, &Http), Ready);
        assert_eq!(Http.Lookups.get(), 1);
        Http.Reply(204, Vec::new());
        State.SignOut(&Portal, &Http);
        assert_eq!(State.Status.Account, Account::SignedOut);
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Missing);
        assert!(State.Cache.Rows.is_empty() && State.Current.is_none() && State.Pending.is_none());
        assert!(Http.Responses.borrow().is_empty());
    }

    #[test]
    fn WrongRoleAndExpiredOffersDoNotCreateSessions() {
        let (mut State, Portal, Http, _) = Fixture(Client::Link);
        assert!(State.Current.is_none());
        assert_eq!(State.Status.Account, Account::Failed);
        State.Begin(&Portal);
        State.Pending.as_mut().unwrap().1 = Instant::now();
        State.Check(&Portal, &Http);
        assert_eq!(State.Status.Account, Account::Expired);
        assert!(State.Pending.is_none());
    }

    #[test]
    fn DesktopRotatesOnceAndDoesNotReplayLostReplies() {
        let (mut State, Portal, Http, Who) = Fixture(Client::Desktop);
        State.Current.as_mut().unwrap().RefreshAt = Instant::now();
        Http.Grant(Client::Desktop);
        Http.Stats(ID, TTL);
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Error);
        assert_eq!(Http.Refreshes.get(), 1);
        Http.Stats(&"1".repeat(32), 1);
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Error);
        assert!(State.Cache.Rows.is_empty());
        State.Current.as_mut().unwrap().RefreshAt = Instant::now();
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Rejected);
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Missing);
        assert_eq!(Http.Refreshes.get(), 2);
        assert_eq!(State.Status.Account, Account::Expired);
    }

    #[test]
    fn CooldownOfflineAndLocalSignOut() {
        let (mut State, Portal, Http, Who) = Fixture(Client::Desktop);
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Profile::Offline);
        Http.Reply(429, Vec::new());
        let Delay = State.Query(&Who, true, &Portal, &Http);
        assert!(matches!(Delay, Profile::Limited(_)));
        assert_eq!(State.Query(&Who, true, &Portal, &Http), Delay);
        assert_eq!(Http.Lookups.get(), 2);
        State.SignOut(&Portal, &Http);
        assert_eq!(State.Status.Account, Account::Unconfirmed);
        assert!(State.Current.is_none());
    }
}

#[cfg(test)]
#[test]
#[ignore = "Run by the gateway contract suite through Build.py --test-service"]
fn PairedExchange() {
    use crate::Bridge;
    use qck_native_app::Work::Cancellation;
    use std::{fs, os::windows::process::CommandExt, path::PathBuf, thread};
    assert_eq!(crate::SERVICE_HOST, "stats.example.invalid");
    let Port = std::env::var("BEDBOARD_TEST_PORT").unwrap().parse::<u16>().unwrap();
    let Dir = PathBuf::from(std::env::var_os("BEDBOARD_TEST_DIR").unwrap());
    let Classpath = std::env::var_os("BEDBOARD_PROBE_CP").unwrap();
    let Cancel = Cancellation::default();
    let Token = Cancel.Token();
    let Stop = Token.clone();
    let Peer = Arc::new(Peer::default());
    let Server = Peer.clone();
    let Folder = Dir.clone();
    let Listener = thread::spawn(move || Bridge::Listen(&Folder, &Stop, &Server, |_| true));
    let mut Child = std::process::Command::new("java")
        .args([
            "-XX:ActiveProcessorCount=1",
            "-Djava.awt.headless=true",
            "-Xmx96m",
            "-cp",
        ])
        .arg(Classpath)
        .arg("com.qck.bedboard.ServiceProbe")
        .arg(&Dir)
        .arg(Port.to_string())
        .creation_flags(0x08000000)
        .spawn()
        .unwrap();
    let Http = Https(&Token);
    let mut State = AccountWorker::default();
    let Portal = &Peer.Portal;
    let Test = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        State.Begin(Portal);
        for _ in 0..500 {
            State.Check(Portal, &Http);
            if State.Status.Account != Account::Waiting {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(State.Status.Account, Account::Connected);
        let Owner = State.Status.Owner.unwrap();
        let Who = Identity {
            Name: "Coral".into(),
            Id: "bbbbbbbbbbbb4bbb8bbbbbbbbbbbbbbb".into(),
        };
        assert_eq!(State.Query(&Who, false, Portal, &Http), Profile::Manual);
        State.Current.as_mut().unwrap().RefreshAt = Instant::now();
        let Profile = State.Query(&Who, true, Portal, &Http);
        assert!(matches!(&Profile,Profile::Ready(Stats,_) if Stats.Metrics(0)[5].as_deref()==Some("25")));
        assert_eq!(State.Query(&Who, true, Portal, &Http), Profile);
        let Library = Saved::Example();
        let Count = Library.Games.len();
        assert!(matches!(
            State.Transfer(Transfer::Upload, Owner, Some(Box::new(Library)), Portal, &Http),
            Archive::Uploaded
        ));
        assert!(
            matches!(State.Transfer(Transfer::Merge,Owner,None,Portal,&Http),Archive::Data(Data) if Data.Games.len()==Count)
        );
        assert!(matches!(
            State.Transfer(Transfer::Delete, Owner, None, Portal, &Http),
            Archive::Deleted
        ));
        State.SignOut(Portal, &Http);
        assert_eq!(State.Status.Account, Account::SignedOut);
    }));
    fs::write(Dir.join("Done"), []).unwrap();
    let Result = Child.wait().unwrap();
    Cancel.Cancel();
    Peer.Interrupt();
    Listener.join().unwrap().unwrap();
    fs::remove_file(Dir.join("Done")).unwrap();
    if let Err(E) = Test {
        std::panic::resume_unwind(E);
    }
    assert!(Result.success());
}
