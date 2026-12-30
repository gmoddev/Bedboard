//! An explicit account copy can contain bookmarks and local match summaries only.
use crate::{Sessions::CanonicalId, Username};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_LIBRARY_BYTES: usize = 64 * 1024;
pub const MAX_GAMES: usize = 50;
pub const MAX_PLAYERS: usize = 256;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub Version: u8,
    pub Players: Vec<Bookmark>,
    pub Games: Vec<Game>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    pub Name: String,
    pub Id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub Id: u64,
    pub Start: u64,
    pub Seconds: u64,
    pub Map: String,
    pub Mode: String,
    pub End: String,
    pub Kills: u32,
    pub Finals: u32,
    pub Deaths: u32,
    pub Beds: Option<u32>,
    pub Teams: [[u8; 3]; 9],
    pub Local: Option<usize>,
    pub Out: bool,
}

fn Label(Value: &str) -> bool {
    Value.len() <= 32
        && Value
            .bytes()
            .all(|C| C.is_ascii_alphanumeric() || b" '._()&-".contains(&C))
}

impl Game {
    fn Valid(&self) -> bool {
        (1..u64::MAX - 1).contains(&self.Id)
            && self.Start <= 253402300799
            && self.Seconds <= 86400
            && Label(&self.Map)
            && Label(&self.Mode)
            && matches!(self.End.as_str(), "Finished" | "Left game" | "Partial")
            && [self.Kills, self.Finals, self.Deaths, self.Beds.unwrap_or(0)]
                .iter()
                .all(|N| *N <= 99_999)
            && self
                .Teams
                .iter()
                .all(|[Size, Out, Left]| u16::from(*Out) + u16::from(*Left) <= u16::from(*Size))
            && (1..=100).contains(&self.Teams.iter().map(|Team| u16::from(Team[0])).sum::<u16>())
            && self.Local.map_or(!self.Out, |I| {
                self.Teams.get(I).is_some_and(|T| T[0] > 0 && (!self.Out || T[1] > 0))
            })
    }
}

impl Library {
    pub fn Valid(&self) -> bool {
        let mut Unique = HashSet::new();
        self.Version == 1
            && self.Players.len() <= MAX_PLAYERS
            && self.Games.len() <= MAX_GAMES
            && self
                .Players
                .iter()
                .all(|B| Username(&B.Name) && CanonicalId(&B.Id) && Unique.insert(&B.Id))
            && self.Games.iter().all(Game::Valid)
            && self.Games.windows(2).all(|Pair| Pair[0].Id > Pair[1].Id)
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn RefusesExtraneousProfileFieldsAndDuplicateBookmarks() {
        let mut Body =
            serde_json::json!({"Version":1,"Players":[{"Name":"Juniper","Id":"1".repeat(32)}],"Games":[]});
        assert!(serde_json::from_value::<Library>(Body.clone()).unwrap().Valid());
        let Player = Body["Players"][0].clone();
        Body["Players"].as_array_mut().unwrap().push(Player);
        assert!(!serde_json::from_value::<Library>(Body.clone()).unwrap().Valid());
        Body["Players"][0]["Head"] = serde_json::json!([]);
        assert!(serde_json::from_value::<Library>(Body).is_err());
    }
}
