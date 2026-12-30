//! The match cache is made solely of totals. Player bookmarks are a separate,
//! manually edited list with no game references, times, or profile statistics.
use crate::{
    Protocol::{Combat, Frame, GameLabel, Identity, Phase, Player, PublicId, Username, LIMIT, TEAMS},
    Vault::{Protect, Wipe},
};
use qck_native_app::Storage;
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path, ptr::null};
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
};

#[cfg(feature = "hosted")]
mod AccountCopy;

const SIZE: usize = 512 * 1024;
pub const BOOKMARK_LIMIT: usize = 256;
const MAX_GAMES: usize = 50;
const FILE: &str = "Saved.dpapi";

pub fn Amount(N: u32, Label: &str) -> String {
    format!("{N} {Label}{}", if N == 1 { "" } else { "s" })
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Section {
    #[default]
    Games,
    Players,
    Detail(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub Who: Identity,
    pub Head: Option<[u32; 64]>,
}
impl Bookmark {
    pub fn FromPlayer(P: &Player) -> Self {
        Self {
            Who: P.Identity(),
            Head: P.Head,
        }
    }
    pub fn Player(&self) -> Player {
        Player {
            Name: self.Who.Name.clone(),
            Id: self.Who.Id.clone(),
            Head: self.Head,
            Team: 8,
            Present: true,
            You: false,
            Eliminated: false,
        }
    }
    fn Encode(&self) -> Value {
        json!({"Name": self.Who.Name,"Id":self.Who.Id,"Head":self.Head.as_ref().map(|H|H.as_slice())})
    }
    fn Decode(V: &Value) -> Option<Self> {
        let Name = V["Name"].as_str()?;
        let Id = V["Id"].as_str()?;
        if !Username(Name) || (!Id.is_empty() && !PublicId(Id)) {
            return None;
        }
        let Head = if V["Head"].is_null() {
            None
        } else {
            let Head: [u32; 64] = serde_json::from_value::<Vec<u32>>(V["Head"].clone())
                .ok()?
                .try_into()
                .ok()?;
            if Head.iter().any(|Color| *Color > 0xffffff) {
                return None;
            }
            Some(Head)
        };
        Some(Self {
            Who: Identity {
                Name: Name.into(),
                Id: Id.to_ascii_lowercase(),
            },
            Head,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Team {
    pub Size: u8,
    pub Out: u8,
    pub Left: u8,
}
impl Team {
    pub fn Active(self) -> u8 {
        self.Size - self.Out - self.Left
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Finished,
    Left,
    Interrupted,
}
impl End {
    pub fn Label(self) -> &'static str {
        match self {
            Self::Finished => "Finished",
            Self::Left => "Left game",
            Self::Interrupted => "Partial",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub Id: u64,
    pub Start: u64,
    pub Seconds: u64,
    pub MapName: String,
    pub Mode: String,
    pub End: End,
    pub Kills: u32,
    pub Finals: u32,
    pub Deaths: u32,
    pub Beds: Option<u32>,
    pub Teams: [Team; 9],
    pub Local: Option<usize>,
    pub Out: bool,
}

impl Game {
    pub fn Label(&self) -> String {
        match (self.MapName.is_empty(), self.Mode.is_empty()) {
            (false, false) => format!("{} · {}", self.MapName, self.Mode),
            (false, true) => self.MapName.clone(),
            (true, false) => format!("Bed Wars · {}", self.Mode),
            _ => "Bed Wars".into(),
        }
    }
    pub fn Date(&self) -> String {
        let Ticks = (self.Start + 11_644_473_600) * 10_000_000;
        let File = FILETIME {
            dwLowDateTime: Ticks as u32,
            dwHighDateTime: (Ticks >> 32) as u32,
        };
        let mut Utc = SYSTEMTIME::default();
        let mut Local = SYSTEMTIME::default();
        if unsafe {
            FileTimeToSystemTime(&File, &mut Utc) == 0
                || SystemTimeToTzSpecificLocalTime(null(), &Utc, &mut Local) == 0
        } {
            return "Time unavailable".into();
        }
        format!(
            "{:04}-{:02}-{:02}  {:02}:{:02}",
            Local.wYear, Local.wMonth, Local.wDay, Local.wHour, Local.wMinute
        )
    }
    pub fn Duration(&self) -> String {
        format!("{}:{:02}", self.Seconds / 60, self.Seconds % 60)
    }
    pub fn Total(&self) -> u32 {
        self.Teams.iter().map(|T| T.Size as u32).sum()
    }
    pub fn Eliminations(&self) -> u32 {
        self.Teams.iter().map(|T| T.Out as u32).sum()
    }
    pub fn BedText(&self) -> String {
        self.Beds.map(|N| N.to_string()).unwrap_or_else(|| "—".into())
    }
    pub fn BedsLabel(&self) -> String {
        self.Beds
            .map(|N| format!("{} broken", Amount(N, "bed")))
            .unwrap_or_else(|| "Beds unavailable".into())
    }
    pub fn Copy(&self) -> String {
        format!(
            "{} · {} · {} · {} · {} · {} · {} · {} · {}",
            self.Label(),
            self.Date(),
            self.End.Label(),
            self.Duration(),
            Amount(self.Total(), "player"),
            Amount(self.Kills, "kill"),
            Amount(self.Finals, "final kill"),
            Amount(self.Deaths, "credited death"),
            self.BedsLabel()
        )
    }
    fn Encode(&self) -> Value {
        json!({"Id":self.Id,"Start":self.Start,"Seconds":self.Seconds,"Map":self.MapName,"Mode":self.Mode,"End":self.End.Label(),
            "Kills":self.Kills,"Finals":self.Finals,"Deaths":self.Deaths,"Beds":self.Beds,
            "Teams":self.Teams.map(|T|[T.Size,T.Out,T.Left]),"Local":self.Local,"Out":self.Out})
    }
    fn Decode(V: &Value) -> Option<Self> {
        let Id = V["Id"].as_u64()?;
        let Start = V["Start"].as_u64()?;
        let Seconds = V["Seconds"].as_u64()?;
        let MapName = V["Map"].as_str()?;
        let Mode = V["Mode"].as_str()?;
        let End = match V["End"].as_str()? {
            "Finished" => End::Finished,
            "Left game" => End::Left,
            "Partial" => End::Interrupted,
            _ => return None,
        };
        let Counts = serde_json::from_value::<[[u8; 3]; 9]>(V["Teams"].clone()).ok()?;
        let Teams = Counts.map(|[Size, Out, Left]| Team { Size, Out, Left });
        let Local = serde_json::from_value::<Option<usize>>(V.get("Local")?.clone()).ok()?;
        let Out = V["Out"].as_bool()?;
        if Id == 0
            || Id >= u64::MAX - 1
            || Start > 253402300799
            || Seconds > 86400
            || !GameLabel(MapName)
            || !GameLabel(Mode)
            || Local.is_some_and(|I| I >= TEAMS.len() || Teams[I].Size == 0 || (Out && Teams[I].Out == 0))
            || (Out && Local.is_none())
            || Teams.iter().any(|T| T.Out as u16 + T.Left as u16 > T.Size as u16)
        {
            return None;
        }
        let Count = |Key: &str| V[Key].as_u64().filter(|N| *N <= 99_999).map(|N| N as u32);
        let G = Self {
            Id,
            Start,
            Seconds,
            MapName: MapName.into(),
            Mode: Mode.into(),
            End,
            Kills: Count("Kills")?,
            Finals: Count("Finals")?,
            Deaths: Count("Deaths")?,
            Beds: if V["Beds"].is_null() {
                None
            } else {
                Some(Count("Beds")?)
            },
            Teams,
            Local,
            Out,
        };
        (1..=LIMIT as u32).contains(&G.Total()).then_some(G)
    }
}

#[derive(Default, Clone)]
pub struct Current {
    Start: u64,
    Kills: u32,
    Finals: u32,
    Deaths: u32,
}
impl Current {
    pub fn Begin(Start: u64) -> Self {
        Self {
            Start,
            ..Self::default()
        }
    }
    pub fn Record(&mut self, E: &Combat) {
        let Count = if E.Death {
            &mut self.Deaths
        } else if E.Final {
            &mut self.Finals
        } else {
            &mut self.Kills
        };
        *Count = (*Count + 1).min(99_999);
    }
    pub fn Totals(&self, F: &Frame) -> (u32, u32, u32, Option<u32>) {
        (
            self.Kills.max(F.Info.Kills.unwrap_or(0)),
            self.Finals.max(F.Info.Finals.unwrap_or(0)),
            self.Deaths,
            F.Info.Beds,
        )
    }
    fn Summary(&self, Match: &Frame, End: End, Id: u64, At: u64) -> Game {
        let mut Teams = [Team::default(); 9];
        let mut Local = None;
        let mut Out = false;
        for P in &Match.Players {
            let T = &mut Teams[P.Team];
            T.Size += 1;
            T.Out += u8::from(P.Eliminated);
            T.Left += u8::from(!P.Eliminated && !P.Present);
            if P.You {
                Local = Some(P.Team);
                Out = P.Eliminated;
            }
        }
        let Info = &Match.Info;
        let (Kills, Finals, Deaths, Beds) = self.Totals(Match);
        Game {
            Id,
            Start: self.Start,
            Seconds: At.saturating_sub(self.Start).min(86400),
            MapName: Info.MapName.clone(),
            Mode: Info.Mode.clone(),
            End,
            Kills,
            Finals,
            Deaths,
            Beds,
            Teams,
            Local,
            Out,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub Games: Vec<Game>,
    pub Players: Vec<Bookmark>,
    pub Me: Option<Bookmark>,
}
impl Saved {
    pub fn Has(&self, Id: &Identity) -> bool {
        self.Players.iter().any(|P| P.Who == *Id)
    }
    pub fn Game(&self, Id: u64) -> Option<&Game> {
        self.Games.iter().find(|G| G.Id == Id)
    }
    pub fn Finish(&mut self, C: &Current, F: &Frame, Next: Phase, At: u64, Keep: usize) -> bool {
        if Keep == 0 || F.State != Phase::Playing || F.Players.is_empty() {
            return false;
        }
        let End = match Next {
            Phase::Ended => End::Finished,
            Phase::Offline | Phase::Unavailable => End::Interrupted,
            _ => End::Left,
        };
        let Id = (At * 1000).max(self.Games.first().map_or(1, |G| G.Id + 1));
        self.Games.insert(0, C.Summary(F, End, Id, At));
        self.Games.truncate(Keep.min(MAX_GAMES));
        true
    }
    pub fn Example() -> Self {
        let mut S = Self::default();
        let mut F = Frame::Demo();
        F.State = Phase::Playing;
        for (I, (Map, Mode, Seconds)) in [
            ("Airshow", "Solo", 312),
            ("Dreamgrove", "4v4v4v4", 163),
            ("Lighthouse", "Doubles", 526),
        ]
        .into_iter()
        .enumerate()
        {
            let Start = 1_790_000_000 + I as u64 * 840;
            F.Info.MapName = Map.into();
            F.Info.Mode = Mode.into();
            F.Info.Beds = Some(I as u32);
            F.Players = Frame::Demo().Players;
            if I == 0 {
                F.Players.truncate(8);
            }
            for (N, P) in F.Players.iter_mut().enumerate() {
                P.Team = match I {
                    0 => N,
                    1 => N / 4,
                    _ => N / 2,
                };
                P.Eliminated = N % 4 != 2 || (I == 1 && P.You);
                P.Present = !P.Eliminated;
            }
            let C = Current {
                Start,
                Kills: 2 + I as u32 * 2,
                Finals: I as u32 + 1,
                Deaths: 3,
            };
            S.Finish(
                &C,
                &F,
                if I == 1 { Phase::Waiting } else { Phase::Ended },
                Start + Seconds,
                10,
            );
        }
        S
    }
    fn Encode(&self) -> Vec<u8> {
        serde_json::to_vec(
            &json!({"Version":1,"Games":self.Games.iter().map(Game::Encode).collect::<Vec<_>>(),
            "Players":self.Players.iter().map(Bookmark::Encode).collect::<Vec<_>>(),
            "Me":self.Me.as_ref().map(Bookmark::Encode)}),
        )
        .unwrap_or_default()
    }
    fn Decode(Data: &[u8]) -> Option<Self> {
        let V: Value = serde_json::from_slice(Data).ok()?;
        let Games = V["Games"].as_array()?;
        let Players = V["Players"].as_array()?;
        if V["Version"] != 1 || Games.len() > MAX_GAMES || Players.len() > BOOKMARK_LIMIT {
            return None;
        }
        let Games = Games.iter().map(Game::Decode).collect::<Option<Vec<_>>>()?;
        let Players = Players.iter().map(Bookmark::Decode).collect::<Option<Vec<_>>>()?;
        let mut Unique = HashSet::new();
        if Games.windows(2).any(|Pair| Pair[0].Id <= Pair[1].Id)
            || Players.iter().any(|P| !Unique.insert(P.Who.clone()))
        {
            return None;
        }
        // Older libraries do not have a remembered account.
        let Me = if V["Me"].is_null() {
            None
        } else {
            Some(Bookmark::Decode(&V["Me"])?)
        };
        Some(Self { Games, Players, Me })
    }
    pub fn Load(Dir: &Path) -> Result<Self, ()> {
        let Some(Bytes) = Storage::ReadBounded(&Dir.join(FILE), SIZE).map_err(|_| ())? else {
            return Ok(Self::default());
        };
        let mut Plain = Protect(&Bytes, false)?;
        let Result = Self::Decode(&Plain).ok_or(());
        Wipe(&mut Plain);
        Result
    }
    pub fn Save(&self, Dir: &Path) -> Result<(), ()> {
        let mut Data = self.Encode();
        let Result = Protect(&Data, true);
        Wipe(&mut Data);
        let Bytes = Result?;
        if Bytes.len() > SIZE {
            return Err(());
        }
        Storage::AtomicWrite(&Dir.join(FILE), &Bytes).map_err(|_| ())
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use std::fs;

    #[test]
    fn AggregateCacheHasNoIdentitiesOrPlayerSnapshots() {
        let Mut = Saved::Example();
        let Encoded = Mut.Encode();
        let Json: Value = serde_json::from_slice(&Encoded).unwrap();
        assert_eq!(Json["Players"], json!([]));
        for Row in Frame::Demo().Players {
            assert!(!String::from_utf8_lossy(&Encoded).contains(&Row.Name));
        }
        for Game in Json["Games"].as_array().unwrap() {
            for K in ["Name", "Who", "Head", "Stats", "Players", "UUID", "KillsBy"] {
                assert!(Game.get(K).is_none());
            }
        }
        assert_eq!(Saved::Decode(&Encoded), Some(Mut.clone()));
        let mut Unsafe = Json.clone();
        Unsafe["Games"][0]["Teams"][0] = json!([1, 1, 1]);
        assert!(Saved::Decode(&serde_json::to_vec(&Unsafe).unwrap()).is_none());
        let mut Unsafe = Json.clone();
        Unsafe["Games"][0]["Map"] = json!("Map\nchat");
        assert!(Saved::Decode(&serde_json::to_vec(&Unsafe).unwrap()).is_none());
        let mut Unsafe = Json;
        Unsafe["Players"] = json!([{"Name":"first\nsecond","Id":""}]);
        assert!(Saved::Decode(&serde_json::to_vec(&Unsafe).unwrap()).is_none());
    }

    #[test]
    fn EarlierLibrariesAndOptionalSelfStaySeparate() {
        let Old = br#"{"Version":1,"Games":[],"Players":[{"Name":"Sample","Id":"","Head":null}]}"#;
        let mut S = Saved::Decode(Old).unwrap();
        assert!(S.Me.is_none() && S.Players.len() == 1);
        S.Me = Some(Bookmark::FromPlayer(&Frame::Demo().Players[2]));
        assert_eq!(Saved::Decode(&S.Encode()), Some(S));
        let Invalid =
            br#"{"Version":1,"Games":[],"Players":[],"Me":{"Name":"Someone","Id":"not valid","Head":null}}"#;
        assert!(Saved::Decode(Invalid).is_none());
    }
    #[test]
    fn LargeLibraryRoundTripsProtectedAndRejectsUnreadableData() {
        let Dir = std::env::temp_dir().join(format!("Bedboard-Collection-{}", std::process::id()));
        let mut Data = Saved::default();
        let mut F = Frame::Demo();
        F.State = Phase::Playing;
        let C = Current::Begin(1_790_000_000);
        for I in 0..75 {
            assert!(Data.Finish(&C, &F, Phase::Ended, 1_790_000_010 + I, 50));
        }
        for I in 0..BOOKMARK_LIMIT {
            Data.Players.push(Bookmark {
                Who: Identity {
                    Name: format!("Example_{I}"),
                    Id: format!("{:032x}", I + 1),
                },
                Head: Some([0xffffff; 64]),
            });
        }
        assert_eq!(Data.Games.len(), 50);
        Data.Me = Some(Data.Players[0].clone());
        assert!(Data.Games[0].Id > Data.Games[49].Id);
        Data.Save(&Dir).unwrap();
        let Cipher = fs::read(Dir.join(FILE)).unwrap();
        assert!(!Cipher.windows(8).any(|S| S == b"Example_"));
        assert_eq!(Saved::Load(&Dir).unwrap(), Data);
        fs::write(Dir.join(FILE), b"bad input").unwrap();
        assert!(Saved::Load(&Dir).is_err());
        assert_eq!(fs::read(Dir.join(FILE)).unwrap(), b"bad input");
        fs::remove_file(Dir.join(FILE)).unwrap();
        fs::remove_dir(Dir).unwrap();
    }
}
