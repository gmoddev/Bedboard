//! Control messages for a version-two loopback peer. Only a digest, a one-time
//! ticket and the public account UUID cross this channel.
use bedboard_shared::Sessions::{CanonicalId, Code};
use std::{
    io::{self, Write},
    sync::Mutex,
};
use zeroize::Zeroizing;

pub enum Reply {
    Ticket(String, Zeroizing<String>),
    Failed,
    Lost,
}

#[derive(Default)]
struct Slot {
    Binding: Option<String>,
    Received: bool,
    Reply: Option<Reply>,
}

#[derive(Default)]
pub struct Exchange(Mutex<Slot>);

impl Exchange {
    pub fn Begin(&self, Binding: String) {
        *self.0.lock().unwrap_or_else(|E| E.into_inner()) = Slot {
            Binding: Some(Binding),
            ..Slot::default()
        };
    }
    pub fn Clear(&self) {
        *self.0.lock().unwrap_or_else(|E| E.into_inner()) = Slot::default();
    }
    pub fn Take(&self) -> Option<Reply> {
        self.0.lock().unwrap_or_else(|E| E.into_inner()).Reply.take()
    }
    pub(super) fn Disconnect(&self) {
        let mut Slot = self.0.lock().unwrap_or_else(|E| E.into_inner());
        if Slot.Binding.take().is_some() {
            Slot.Reply = Some(Reply::Lost);
        }
    }
    pub(super) fn Ack(&self, Out: &mut impl Write) -> io::Result<()> {
        let Data = {
            let Slot = self.0.lock().unwrap_or_else(|E| E.into_inner());
            match &Slot.Binding {
                None => "X".to_owned(),
                Some(_) if Slot.Received => "1".to_owned(),
                Some(Binding) => format!("P{Binding}"),
            }
        };
        Out.write_all(Data.as_bytes())
    }
    pub(crate) fn Receive(&self, Bytes: &[u8]) -> io::Result<()> {
        let Text = std::str::from_utf8(Bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        let mut Fields = Text.split(' ');
        let Some(Binding) = Fields.next().and_then(|V| V.strip_prefix('!')).filter(|V| Code(V)) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let mut State = self.0.lock().unwrap_or_else(|E| E.into_inner());
        if State.Binding.as_deref() != Some(Binding) {
            return Ok(());
        }
        let Reply = match (Fields.next(), Fields.next(), Fields.next()) {
            (Some("-"), None, None) => Reply::Failed,
            (Some(Account), Some(Ticket), None) if !State.Received && CanonicalId(Account) && Code(Ticket) => {
                Reply::Ticket(Account.into(), Zeroizing::new(Ticket.to_owned()))
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        State.Received = true;
        State.Reply = Some(Reply);
        Ok(())
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use crate::Bridge::{Listen, Peer};
    use qck_native_app::Work::Cancellation;
    use std::{fs, os::windows::process::CommandExt, sync::Arc, thread, time::Duration};

    #[test]
    fn IgnoresStaleOffersAndRejectsDuplicateTickets() {
        let State = Exchange::default();
        let Binding = "a".repeat(64);
        State.Begin(Binding.clone());
        let Ticket = format!("!{Binding} {} {}", "1".repeat(32), "2".repeat(64));
        State.Receive(format!("!{} -", "f".repeat(64)).as_bytes()).unwrap();
        assert!(State.Take().is_none());
        State.Receive(Ticket.as_bytes()).unwrap();
        assert!(matches!(State.Take(), Some(Reply::Ticket(..))));
        assert!(State.Receive(Ticket.as_bytes()).is_err());
        State.Clear();
        let mut Out = Vec::new();
        State.Ack(&mut Out).unwrap();
        assert_eq!(Out, b"X");
    }

    #[test]
    fn PackagedLinkHandsOneTicketToTheDesktop() {
        let Some(Cp) = std::env::var_os("BEDBOARD_PROBE_CP") else {
            return;
        };
        let Dir = std::env::temp_dir().join(format!("Bedboard-PairProbe-{}", std::process::id()));
        let Cancel = Cancellation::default();
        let Token = Cancel.Token();
        let Peer = Arc::new(Peer::default());
        Peer.Portal.Begin("a".repeat(64));
        let Server = Peer.clone();
        let D = Dir.clone();
        let Thread = thread::spawn(move || Listen(&D, &Token, &Server, |_| true));
        let mut Process = std::process::Command::new("java")
            .args([
                "-XX:ActiveProcessorCount=1",
                "-Djava.awt.headless=true",
                "-Xmx96m",
                "-cp",
            ])
            .arg(Cp)
            .arg("com.qck.bedboard.PairProbe")
            .arg(&Dir)
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        let mut Got = false;
        for _ in 0..350 {
            if let Some(Reply::Ticket(Account, Ticket)) = Peer.Portal.Take() {
                Got = Account == "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa" && *Ticket == "5".repeat(64);
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        fs::write(Dir.join("Done"), []).unwrap();
        let Status = Process.wait().unwrap();
        Cancel.Cancel();
        Peer.Interrupt();
        Thread.join().unwrap().unwrap();
        fs::remove_file(Dir.join("Done")).unwrap();
        fs::remove_dir(Dir).unwrap();
        assert!(Got && Status.success());
    }
}
