use crate::{
    Bridge,
    Config::Config,
    Protocol::{Frame, Phase},
    Saved::Saved,
    Service::{Request, ResponseUi},
};
use qck_native_app::{
    Windows::Wide,
    Work::{Cancellation, JobToken, Latest},
};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender, TrySendError},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 2;

pub enum Notice {
    Game(Frame),
    Api(ResponseUi),
    Saved(bool),
    Stored(bool),
    Copied(bool, String),
}

#[derive(Clone)]
struct Mailbox {
    Sender: SyncSender<Notice>,
    Window: usize,
    Cancel: JobToken,
}
impl Mailbox {
    fn Send(&self, Message: Notice) -> bool {
        if !self.Cancel.Current() {
            return false;
        }
        if self.Sender.send(Message).is_err() {
            return false;
        }
        unsafe { PostMessageW(self.Window as HWND, UPDATE, 0, 0) != 0 }
    }
}

pub struct Workers {
    Cancel: Cancellation,
    pub Mail: Receiver<Notice>,
    Server: SyncSender<Request>,
    Copies: SyncSender<(String, String)>,
    Preferences: Arc<Latest<Config>>,
    Library: Arc<Latest<Saved>>,
    Save: SyncSender<()>,
    Writer: JoinHandle<()>,
    Stats: Option<JoinHandle<()>>,
    Clipboard: JoinHandle<()>,
    Connection: Arc<Bridge::Peer>,
    Listener: JoinHandle<()>,
    Owner: Bridge::Owner,
}
impl Workers {
    pub fn Start(Owner: Bridge::Owner, Root: PathBuf, Window: HWND) -> Result<Self, String> {
        let Address = Window as usize;
        let (Notify, Mail) = sync_channel(96);
        let Cancel = Cancellation::default();
        let Box = Mailbox {
            Sender: Notify,
            Window: Address,
            Cancel: Cancel.Token(),
        };
        let Api = Box.clone();
        let Connection = Arc::new(Bridge::Peer::default());
        let (Server, Queue) = sync_channel(32);
        // Hosted builds use a memory-only session and never open development files.
        let Stats = if crate::STATS {
            #[cfg(not(feature = "hosted"))]
            let Dir = Root.clone();
            #[cfg(feature = "hosted")]
            let Peer = Connection.clone();
            Some(
                thread::Builder::new()
                    .name("Bedboard-Stats".into())
                    .spawn(move || {
                        #[cfg(feature = "hosted")]
                        crate::Service::Hosted::Run(Queue, &Api.Cancel, &Peer, |Answer| {
                            Api.Send(Notice::Api(Answer));
                        });
                        #[cfg(not(feature = "hosted"))]
                        {
                            let mut Service = crate::Service::Service::Load(Dir);
                            Api.Send(Notice::Api(ResponseUi::Health(Service.Health(crate::Service::Now()))));
                            while let Ok(Message) = Queue.recv() {
                                Service.Process(Message, &Api.Cancel, |Answer| {
                                    Api.Send(Notice::Api(Answer));
                                });
                            }
                        }
                    })
                    .map_err(|_| "Could not start the stats worker.")?,
            )
        } else {
            None
        };
        let (Copies, Clipboard) = sync_channel::<(String, String)>(12);
        let Sender = Box.clone();
        let Clipboard = thread::Builder::new()
            .name("Bedboard-Clipboard".into())
            .spawn(move || {
                while let Ok((Text, Label)) = Clipboard.recv() {
                    if !Sender.Cancel.Current() {
                        break;
                    }
                    let Success = Copy(Address as HWND, &Text, &Sender.Cancel);
                    Sender.Send(Notice::Copied(Success, Label));
                }
            })
            .map_err(|_| "Could not start the clipboard worker.")?;
        let Dir = Root.clone();
        let Link = Box.clone();
        let Active = Connection.clone();
        let Listener = thread::Builder::new()
            .name("Bedboard-Link".into())
            .spawn(move || {
                if Bridge::Listen(&Dir, &Link.Cancel, &Active, |F| Link.Send(Notice::Game(F))).is_err() {
                    Link.Send(Notice::Game(Frame::State(Phase::Unavailable)));
                }
            })
            .map_err(|_| "Could not start the companion link.")?;
        let Preferences = Arc::new(Latest::<Config>::default());
        let Settings = Preferences.clone();
        let Library = Arc::new(Latest::<Saved>::default());
        let Archives = Library.clone();
        let (Save, Pending) = sync_channel(1);
        let Writer = thread::Builder::new()
            .name("Bedboard-Preferences".into())
            .spawn(move || {
                while Pending.recv().is_ok() {
                    if let Some(C) = Settings.Take() {
                        Box.Send(Notice::Saved(C.Save(&Root).is_ok()));
                    }
                    if let Some(Data) = Archives.Take() {
                        Box.Send(Notice::Stored(Data.Save(&Root).is_ok()));
                    }
                }
            })
            .map_err(|_| "Could not start the settings worker.")?;
        Ok(Self {
            Cancel,
            Mail,
            Server,
            Copies,
            Preferences,
            Library,
            Save,
            Writer,
            Stats,
            Clipboard,
            Connection,
            Listener,
            Owner,
        })
    }
    pub fn Api(&self, R: Request) -> Result<(), Request> {
        self.Server.try_send(R).map_err(|E| match E {
            TrySendError::Full(V) | TrySendError::Disconnected(V) => V,
        })
    }
    pub fn Copy(&self, Text: String, Label: String) -> bool {
        self.Copies.try_send((Text, Label)).is_ok()
    }
    pub fn Save(&self, C: Config) -> bool {
        self.Preferences.Publish(C);
        !matches!(self.Save.try_send(()), Err(TrySendError::Disconnected(_)))
    }
    pub fn Store(&self, Data: Saved) -> bool {
        self.Library.Publish(Data);
        !matches!(self.Save.try_send(()), Err(TrySendError::Disconnected(_)))
    }
    pub fn Finish(self) {
        // After the message loop. Stop accepting work before joining. Keep the
        // file lock until local settings and key changes are durable.
        self.Cancel.Cancel();
        drop(self.Mail);
        drop(self.Save);
        drop(self.Copies);
        drop(self.Server);
        self.Connection.Interrupt();
        let _ = self.Listener.join();
        let _ = self.Writer.join();
        let _ = self.Clipboard.join();
        if let Some(Stats) = self.Stats {
            let _ = Stats.join();
        }
        drop(self.Owner);
    }
}

fn Copy(Window: HWND, Text: &str, Cancel: &JobToken) -> bool {
    if Text.is_empty() || Text.len() > 8192 || Text.contains('\0') {
        return false;
    }
    let Data = Wide(Text);
    for I in 0..9 {
        if !Cancel.Current() {
            return false;
        }
        if I > 0 && !Cancel.Wait(Duration::from_millis(25)) {
            return false;
        }
        unsafe {
            if OpenClipboard(Window) == 0 {
                continue;
            }
            let Memory = GlobalAlloc(GMEM_MOVEABLE, Data.len() * 2);
            if Memory.is_null() {
                CloseClipboard();
                return false;
            }
            let Target = GlobalLock(Memory);
            if Target.is_null() {
                GlobalFree(Memory);
                CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(Data.as_ptr(), Target.cast::<u16>(), Data.len());
            GlobalUnlock(Memory);
            let Succeeded = Cancel.Current()
                && EmptyClipboard() != 0
                && !SetClipboardData(CF_UNICODETEXT as u32, Memory).is_null();
            if !Succeeded {
                GlobalFree(Memory);
            }
            CloseClipboard();
            return Succeeded;
        }
    }
    false
}

#[cfg(test)]
mod Tests {
    use super::*;
    #[cfg(feature = "development-api")]
    use crate::Vault::Key;
    use std::{fs, ptr::null_mut};

    #[test]
    fn ImmediateExitFlushesLatestLibraryAndPreferences() {
        let Dir = std::env::temp_dir().join(format!("Bedboard-Rapid-{}", std::process::id()));
        let Lock = Bridge::Owner::Claim(&Dir).unwrap();
        let W = Workers::Start(Lock, Dir.clone(), null_mut()).unwrap();
        let mut C = Config::default();
        let mut Data = Saved::Example();
        for I in 0..75 {
            C.GameCache = if I % 2 == 0 { 50 } else { 5 };
            Data.Games[0].Kills = I;
            assert!(W.Save(C));
            assert!(W.Store(Data.clone()));
        }
        W.Finish();
        assert_eq!(Config::Load(&Dir).unwrap(), C);
        assert_eq!(Saved::Load(&Dir).unwrap(), Data);
        assert!(!Dir.join("Usage.json").exists());
        for F in ["Running.lock", "Settings.json", "Saved.dpapi"] {
            fs::remove_file(Dir.join(F)).unwrap();
        }
        fs::remove_dir(Dir).unwrap();
    }
    #[cfg(not(any(feature = "development-api", feature = "hosted")))]
    #[test]
    fn PublicBuildDoesNotStartAStatsWorkerOrChangeDeveloperFiles() {
        let Dir = std::env::temp_dir().join(format!("Bedboard-Local-{}", std::process::id()));
        let Lock = Bridge::Owner::Claim(&Dir).unwrap();
        let Files = ["Key.dpapi", "Stats.dpapi", "Usage.json"];
        for File in Files {
            fs::write(Dir.join(File), [0; 8]).unwrap();
        }
        let W = Workers::Start(Lock, Dir.clone(), null_mut()).unwrap();
        assert!(W.Stats.is_none() && W.Api(Request::Remove).is_err());
        W.Finish();
        for File in Files {
            assert_eq!(fs::read(Dir.join(File)).unwrap(), [0; 8]);
            fs::remove_file(Dir.join(File)).unwrap();
        }
        fs::remove_file(Dir.join("Running.lock")).unwrap();
        fs::remove_dir(Dir).unwrap();
    }
    #[cfg(feature = "development-api")]
    #[test]
    fn ImmediateExitFlushesLocalPreferencesAndKeyChanges() {
        let Dir = std::env::temp_dir().join(format!("Bedboard-Settings-{}", std::process::id()));
        for Replace in [true, false] {
            let Lock = Bridge::Owner::Claim(&Dir).unwrap();
            let W = Workers::Start(Lock, Dir.clone(), null_mut()).unwrap();
            let mut C = Config::default();
            for I in 0..35 {
                C.CopyKiller = I % 2 == 0;
                assert!(W.Save(C));
            }
            let Edit = if Replace {
                Request::Set(Key::Read(vec![b'r'; 32]).unwrap())
            } else {
                Request::Remove
            };
            assert!(W.Api(Edit).is_ok());
            W.Finish();
            assert!(!Dir.join("Link.txt").exists());
            assert_eq!(Config::Load(&Dir).unwrap(), C);
            assert_eq!(Key::Load(&Dir).unwrap().is_some(), Replace);
            assert!(!Dir.join("Usage.json").exists());
        }
        for F in ["Running.lock", "Settings.json"] {
            fs::remove_file(Dir.join(F)).unwrap();
        }
        fs::remove_dir(Dir).unwrap();
    }
}
