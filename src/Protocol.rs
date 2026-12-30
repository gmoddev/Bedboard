use serde_json::Value;
use std::collections::HashSet;

pub const TEAMS: [&str; 9] = ["Red", "Blue", "Green", "Yellow", "Aqua", "White", "Pink", "Gray", ""];
pub const LIMIT: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Offline,
    Idle,
    Waiting,
    Playing,
    Ended,
    Unavailable,
    Demo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub Name: String,
    pub Id: String,
    pub Team: usize,
    pub Head: Option<[u32; 64]>,
    pub Present: bool,
    pub Eliminated: bool,
    pub You: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub Name: String,
    pub Id: String,
}

impl Player {
    pub fn Identity(&self) -> Identity {
        Identity {
            Name: self.Name.clone(),
            Id: self.Id.clone(),
        }
    }
    pub fn Side(&self) -> &'static str {
        TEAMS[self.Team]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combat {
    pub Death: bool,
    pub Final: bool,
    pub Name: String,
    pub Seq: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchInfo {
    pub MapName: String,
    pub Mode: String,
    pub Kills: Option<u32>,
    pub Finals: Option<u32>,
    pub Beds: Option<u32>,
}

pub fn GameLabel(Label: &str) -> bool {
    Label.len() <= 32
        && Label
            .bytes()
            .all(|C| C.is_ascii_alphanumeric() || b" '._()&-".contains(&C))
}

impl MatchInfo {
    fn Read(Info: &Value) -> Self {
        let Label = |Key: &str| {
            Info[Key]
                .as_str()
                .filter(|S| GameLabel(S))
                .unwrap_or_default()
                .to_owned()
        };
        let Count = |Key: &str| Info[Key].as_u64().filter(|N| *N <= 99_999).map(|N| N as u32);
        Self {
            MapName: Label("MapName"),
            Mode: Label("Mode"),
            Kills: Count("Kills"),
            Finals: Count("Finals"),
            Beds: Count("Beds"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub State: Phase,
    pub Number: u64,
    pub Players: Vec<Player>,
    pub Event: Option<Combat>,
    pub Info: MatchInfo,
}

pub fn Username(S: &str) -> bool {
    (1..=16).contains(&S.len()) && S.bytes().all(|C| C.is_ascii_alphanumeric() || C == b'_')
}
pub fn PublicId(S: &str) -> bool {
    S.len() == 32 && S.bytes().all(|C| C.is_ascii_hexdigit())
}

impl Frame {
    pub fn State(State: Phase) -> Self {
        Self {
            State,
            ..Self::default()
        }
    }
    pub fn Parse(Bytes: &[u8]) -> Option<Self> {
        if Bytes.len() > 65535 {
            return None;
        }
        let Json: Value = serde_json::from_slice(Bytes).ok()?;
        let State = match Json["State"].as_str()? {
            "Idle" => Phase::Idle,
            "Waiting" => Phase::Waiting,
            "Playing" => Phase::Playing,
            "Ended" => Phase::Ended,
            _ => return None,
        };
        let Number = Json["Match"].as_u64()?;
        let Rows = Json["Players"].as_array()?;
        if Rows.len() > LIMIT
            || (State != Phase::Playing && !Rows.is_empty())
            || (State == Phase::Playing && Number == 0)
        {
            return None;
        }
        let mut Players = Vec::with_capacity(Rows.len());
        let mut Names = HashSet::new();
        let mut Local = false;
        for P in Rows {
            let Name = P["Name"].as_str()?;
            let Id = P["Id"].as_str()?;
            let Team = P["Team"].as_str()?;
            let You = P["You"].as_bool()?;
            if !Username(Name)
                || !Names.insert(Name.to_ascii_lowercase())
                || (!Id.is_empty() && !PublicId(Id))
                || (You && Local)
            {
                return None;
            }
            Local |= You;
            let Pixels = P["Head"].as_str()?;
            let Head = if Pixels.is_empty() {
                None
            } else {
                if Pixels.len() != 384 || !Pixels.is_ascii() {
                    return None;
                }
                let mut Colors = [0; 64];
                for (I, Color) in Colors.iter_mut().enumerate() {
                    *Color = u32::from_str_radix(&Pixels[I * 6..I * 6 + 6], 16).ok()?;
                }
                Some(Colors)
            };
            Players.push(Player {
                Name: Name.into(),
                Id: Id.to_ascii_lowercase(),
                Team: TEAMS.iter().position(|T| *T == Team)?,
                Head,
                You,
                Present: P["Present"].as_bool()?,
                Eliminated: match P.get("Eliminated") {
                    Some(Value) => Value.as_bool()?,
                    None => false, // 1.1 and earlier companions.
                },
            });
        }
        let E = &Json["Event"];
        let Event = if E.is_null() {
            None
        } else {
            let Death = match E["Kind"].as_str()? {
                "Kill" => false,
                "Death" => true,
                _ => return None,
            };
            let Name = E["Name"].as_str()?;
            let Seq = E["Seq"].as_u64()?;
            if Seq == 0 || !Players.iter().any(|P| P.Name == Name && !P.You) {
                return None;
            }
            Some(Combat {
                Death,
                Name: Name.to_owned(),
                Final: E["Final"].as_bool()?,
                Seq,
            })
        };
        Some(Self {
            State,
            Number,
            Players,
            Event,
            Info: if State == Phase::Playing {
                MatchInfo::Read(&Json["Info"])
            } else {
                MatchInfo::default()
            },
        })
    }

    pub fn Demo() -> Self {
        const NAMES: [&str; 16] = [
            "CinderFox",
            "EchoStack",
            "CloudJune",
            "FrostTea",
            "Mossbyte",
            "PogoBean",
            "HoneyOrbit",
            "Crumbly",
            "AquaRune",
            "SkyCircuit",
            "PolarPuff",
            "GhostKite",
            "PetalJam",
            "Inkblot",
            "SlatePear",
            "NightOwl_8",
        ];
        let Players = NAMES
            .iter()
            .enumerate()
            .map(|(I, S)| Player {
                Name: (*S).to_owned(),
                Id: String::new(),
                Team: I / 2,
                Present: true,
                Eliminated: false,
                You: I == 2,
                Head: None,
            })
            .collect();
        Self {
            State: Phase::Demo,
            Number: 0,
            Players,
            Event: None,
            Info: MatchInfo::default(),
        }
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use serde_json::json;
    fn Valid() -> Value {
        json!({"State":"Playing","Match":1,"Players":[{"Name":"Row","Id":"","Team":"Red","Head":"77aa22".repeat(64),"You":false,"Present":true}],
               "Event":{"Kind":"Death","Name":"Row","Final":true,"Seq":1}})
    }
    #[test]
    fn IdentityAndCombatStayInsideTheRoster() {
        let Parse = |V: &Value| Frame::Parse(V.to_string().as_bytes());
        assert_eq!(Parse(&Valid()).unwrap().Players[0].Head.unwrap()[23], 0x77aa22);
        assert!(!Parse(&Valid()).unwrap().Players[0].Eliminated);
        let mut Final = Valid();
        Final["Players"][0]["Eliminated"] = json!(true);
        assert!(Parse(&Final).unwrap().Players[0].Eliminated);
        Final["Players"][0]["Eliminated"] = json!("true");
        assert!(Parse(&Final).is_none());
        for (K, S) in [
            ("Id", "../../stats"),
            ("Team", "?"),
            ("Name", ".."),
            ("Name", "c\n"),
            ("Name", "§kHidden"),
            ("Name", "01234567890123456"),
            ("Head", "wrong"),
        ] {
            let mut V = Valid();
            V["Players"][0][K] = json!(S);
            assert!(Parse(&V).is_none());
        }
        let mut V = Valid();
        V["State"] = json!("Waiting");
        assert!(Parse(&V).is_none());
        let mut V = Valid();
        V["Event"]["Name"] = json!("Outside");
        assert!(Parse(&V).is_none());
        let mut V = Valid();
        V["Players"][0]["You"] = json!(true);
        assert!(Parse(&V).is_none());
        let mut V = Valid();
        V["Players"] = json!([V["Players"][0], V["Players"][0]]);
        assert!(Parse(&V).is_none());
        assert!(Frame::Parse(&[0; 65536]).is_none());
    }
    #[test]
    fn JavaPackagedFrameDecodes() {
        if let Some(File) = std::env::var_os("BEDBOARD_FRAME") {
            let F = Frame::Parse(&std::fs::read(File).unwrap()).unwrap();
            assert_eq!(F.State, Phase::Playing);
            assert_eq!(F.Players.len(), 2);
            assert!(F.Players[0].You && F.Players[0].Eliminated && !F.Players[1].Eliminated);
            assert_eq!(
                F.Event.unwrap(),
                Combat {
                    Name: "Inkblot".into(),
                    Final: true,
                    Death: true,
                    Seq: 1
                }
            );
        }
    }
}
