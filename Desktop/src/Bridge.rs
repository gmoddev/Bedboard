//! One machine-local TCP peer. A per-launch pairing value excludes unrelated local
//! clients (including browser requests). No stats, keys or chat text go to the mod.
#[cfg(feature = "hosted")]
pub mod Pairing;
use crate::Protocol::{Frame, Phase};
use qck_native_app::{Storage, Work::JobToken};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

pub struct Owner {
    _Lock: File,
}
impl Owner {
    pub fn Claim(Data: &Path) -> Result<Self, String> {
        fs::create_dir_all(Data).map_err(|_| "Could not open data folder.")?;
        let Lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(Data.join("Running.lock"))
            .map_err(|_| "Could not open app lock.")?;
        Lock.try_lock().map_err(|_| "Bedboard is already open.")?;
        Ok(Self { _Lock: Lock })
    }
}

struct Discovery {
    File: PathBuf,
    Value: String,
}
impl Drop for Discovery {
    fn drop(&mut self) {
        if Storage::ReadBounded(&self.File, 64).ok().flatten().as_deref() == Some(self.Value.as_bytes()) {
            let _ = fs::remove_file(&self.File);
        }
    }
}

fn Line(Input: &mut BufReader<TcpStream>, Max: u64) -> io::Result<Vec<u8>> {
    let mut Bytes = Vec::with_capacity(512);
    Input.take(Max + 1).read_until(b'\n', &mut Bytes)?;
    if Bytes.pop() != Some(b'\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Bytes)
}

fn Session(
    Socket: TcpStream,
    _Peer: &Peer,
    Pair: &str,
    Token: &JobToken,
    Publish: &mut impl FnMut(Frame) -> bool,
) -> io::Result<()> {
    Socket.set_read_timeout(Some(Duration::from_millis(1300)))?;
    Socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    Socket.set_nodelay(true)?;
    let mut Input = BufReader::new(Socket);
    let Header = Line(&mut Input, 64)?;
    let Hosted = crate::HOSTED && Header == format!("Bedboard/2 {Pair}").as_bytes();
    if !Hosted && Header != format!("Bedboard/1 {Pair}").as_bytes() {
        return Ok(());
    }
    Input.get_mut().write_all(b"1")?;
    Input.get_ref().set_read_timeout(Some(Duration::from_secs(7)))?;
    let mut Paired = false;
    let Result = (|| -> io::Result<()> {
        while Token.Current() {
            let Bytes = Line(&mut Input, 65535)?;
            #[cfg(feature = "hosted")]
            if Hosted && Bytes.first() == Some(&b'!') {
                let Bytes = zeroize::Zeroizing::new(Bytes);
                _Peer.Portal.Receive(&Bytes)?;
                _Peer.Portal.Ack(Input.get_mut())?;
                continue;
            }
            if Bytes != b"." {
                let Frame = Frame::Parse(&Bytes).ok_or(io::ErrorKind::InvalidData)?;
                if !Token.Current() || !Publish(Frame) {
                    return Ok(());
                }
                Paired = true;
            }
            #[cfg(feature = "hosted")]
            if Hosted {
                _Peer.Portal.Ack(Input.get_mut())?;
                continue;
            }
            Input.get_mut().write_all(b"1")?;
        }
        Ok(())
    })();
    #[cfg(feature = "hosted")]
    if Hosted {
        _Peer.Portal.Disconnect();
    }
    if Paired && Token.Current() {
        Publish(Frame::State(Phase::Offline));
    }
    Result
}

#[derive(Default)]
pub struct Peer {
    Socket: Mutex<Option<TcpStream>>,
    #[cfg(feature = "hosted")]
    pub Portal: Pairing::Exchange,
}
impl Peer {
    pub fn Interrupt(&self) {
        if let Some(S) = self.Socket.lock().unwrap_or_else(|E| E.into_inner()).take() {
            let _ = S.shutdown(std::net::Shutdown::Both);
        }
    }
}

pub fn Listen(
    Data: &Path,
    Token: &JobToken,
    Current: &Peer,
    mut Publish: impl FnMut(Frame) -> bool,
) -> Result<(), ()> {
    let Listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| ())?;
    Listener.set_nonblocking(true).map_err(|_| ())?;
    let mut Bytes = [0u8; 16];
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            Bytes.as_mut_ptr(),
            Bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } != 0
    {
        return Err(());
    }
    let Pair = format!("{:032x}", u128::from_be_bytes(Bytes));
    let Port = Listener.local_addr().map_err(|_| ())?.port();
    let Discovery = Discovery {
        File: Data.join("Link.txt"),
        Value: format!("{Port} {Pair}"),
    };
    Storage::AtomicWrite(&Discovery.File, Discovery.Value.as_bytes()).map_err(|_| ())?;
    while Token.Current() {
        match Listener.accept() {
            Ok((Stream, Addr)) if Addr.ip().is_loopback() => {
                // Winsock can inherit the non-blocking flag from a listening socket.
                if Stream.set_nonblocking(false).is_ok() {
                    *Current.Socket.lock().map_err(|_| ())? = Some(Stream.try_clone().map_err(|_| ())?);
                    if Token.Current() {
                        let _ = Session(Stream, Current, &Pair, Token, &mut Publish);
                    }
                    Current.Interrupt();
                }
            }
            Ok(_) => continue,
            Err(E) if E.kind() == io::ErrorKind::WouldBlock => {
                Token.Wait(Duration::from_millis(200));
            }
            Err(_) => return Err(()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod Tests {
    use super::*;
    use qck_native_app::Work::Cancellation;
    use std::{sync::mpsc, thread};
    #[test]
    fn PackagedForgeLinkToNativeDashboard() {
        use crate::{
            Board::{Board, Effect},
            Config::{AutoTab, Config},
            Service::Request,
        };
        use std::os::windows::process::CommandExt;
        let Some(Cp) = std::env::var_os("BEDBOARD_PROBE_CP") else {
            return;
        };
        let Temp = std::env::temp_dir().join(format!("Bedboard-Jvm-{}", std::process::id()));
        let Cancel = Cancellation::default();
        let Token = Cancel.Token();
        let D = Temp.clone();
        let (Tx, Rx) = mpsc::channel();
        let Server = thread::spawn(move || Listen(&D, &Token, &Peer::default(), |Frame| Tx.send(Frame).is_ok()));
        let mut Process = std::process::Command::new("java")
            .args([
                "-XX:ActiveProcessorCount=1",
                "-Djava.awt.headless=true",
                "-Xmx96m",
                "-cp",
            ])
            .arg(Cp)
            .arg("com.qck.bedboard.BridgeProbe")
            .arg(&Temp)
            .creation_flags(0x08000000)
            .spawn()
            .expect("Worker JDK");
        let mut B = Board::New(Config {
            OnDeath: AutoTab::Selected,
            OnKill: AutoTab::Background,
            CopyKiller: true,
            GameCache: 5,
            ..Config::default()
        });
        let mut Copied = Vec::new();
        let Mutations = [
            (Phase::Waiting, 0, 0, 0),
            (Phase::Playing, 2, 0, 0),
            (Phase::Playing, 3, 1, 0),
            (Phase::Playing, 3, 2, 1),
            (Phase::Playing, 3, 2, 2),
            (Phase::Ended, 0, 0, 0),
        ];
        for (State, Players, Tabs, Out) in Mutations {
            let F = Rx.recv_timeout(Duration::from_secs(10)).unwrap();
            let Effects = B.Input(F);
            if Out == 2 {
                assert!(Effects.is_empty());
            }
            for E in Effects {
                match E {
                    Effect::Api(Request::Cached(_)) | Effect::ResetSearch => {}
                    Effect::Store(S) if State == Phase::Ended => assert_eq!(S.Games.len(), 1),
                    Effect::Copy(Value, _) => Copied.push(Value),
                    _ => panic!("Unexpected automatic effect"),
                }
            }
            assert_eq!(
                (B.Match.State, B.Match.Players.len(), B.Tabs.len()),
                (State, Players, Tabs)
            );
            let Grid = B.Visible();
            assert!(Grid[..Players - Out].iter().all(|P| !P.Eliminated));
            assert!(Grid[Players - Out..].iter().all(|P| P.Eliminated));
            if Out == 2 {
                assert_eq!(
                    Grid.iter().map(|P| P.Name.as_str()).collect::<Vec<_>>(),
                    ["Pebble", "Coral", "North"]
                );
            }
            if Tabs == 1 {
                assert!(B.Active.is_none());
            }
            if Tabs == 2 {
                let Open = B.ActiveTab().unwrap();
                assert_eq!(Open.Row.Name, "North");
                assert_eq!(Open.Row.Eliminated, Out == 2);
                assert!(!Open.Row.Present && Open.Event.as_ref().unwrap().Final);
            }
        }
        assert_eq!(Copied, ["North"]);
        assert!(B.Saved.Players.is_empty());
        assert_eq!(B.Saved.Games.len(), 1);
        let Game = &B.Saved.Games[0];
        assert_eq!((Game.MapName.as_str(), Game.Mode.as_str()), ("Airshow", "Solo"));
        assert_eq!(
            (
                Game.Total(),
                Game.Eliminations(),
                Game.Kills,
                Game.Finals,
                Game.Deaths,
                Game.Beds
            ),
            (3, 2, 1, 0, 1, Some(2))
        );
        assert!(Game.Out && !Game.Copy().contains("North") && !Game.Copy().contains("Pebble"));
        fs::write(Temp.join("Done"), b"").unwrap();
        assert!(Process.wait().unwrap().success());
        Cancel.Cancel();
        Server.join().unwrap().unwrap();
        fs::remove_file(Temp.join("Done")).unwrap();
        fs::remove_dir(Temp).unwrap();
    }

    #[test]
    fn LocalPairingAndDisconnect() {
        let Data = std::env::temp_dir().join(format!("Bedboard-Socket-{}", std::process::id()));
        let Owner1 = Owner::Claim(&Data).unwrap();
        assert!(Owner::Claim(&Data).is_err());
        let Cancel = Cancellation::default();
        let Token = Cancel.Token();
        let D = Data.clone();
        let (Tx, Rx) = mpsc::channel();
        let Thread = thread::spawn(move || Listen(&D, &Token, &Peer::default(), |F| Tx.send(F).is_ok()));
        let File = Data.join("Link.txt");
        for _ in 0..200 {
            if File.is_file() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let Record = fs::read_to_string(&File).unwrap();
        let (P, Pair) = Record.split_once(' ').unwrap();
        let Address = (Ipv4Addr::LOCALHOST, P.parse::<u16>().unwrap());
        let mut Invalid = TcpStream::connect(Address).unwrap();
        Invalid.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        drop(Invalid);
        let mut Socket = TcpStream::connect(Address).unwrap();
        Socket.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        writeln!(Socket, "Bedboard/1 {Pair}").unwrap();
        let mut Reply = [0u8; 1];
        Socket.read_exact(&mut Reply).unwrap();
        assert_eq!(Reply, [b'1']);
        Socket
            .write_all(b"{\"State\":\"Waiting\",\"Match\":0,\"Players\":[]}\n.\n")
            .unwrap();
        let mut Acks = [0; 2];
        Socket.read_exact(&mut Acks).unwrap();
        assert_eq!(&Acks, b"11");
        assert_eq!(Rx.recv_timeout(Duration::from_secs(3)).unwrap().State, Phase::Waiting);
        drop(Socket);
        assert_eq!(Rx.recv_timeout(Duration::from_secs(3)).unwrap().State, Phase::Offline);
        Cancel.Cancel();
        Thread.join().unwrap().unwrap();
        assert!(!File.exists());
        drop(Owner1);
        fs::remove_file(Data.join("Running.lock")).unwrap();
        fs::remove_dir(Data).unwrap();
    }
}
