//! Account copies omit the remembered account, head textures and unavailable identities.
use super::*;
use bedboard_shared::{
    Library::{Bookmark as PublicBookmark, Library},
    Sessions::CanonicalId,
};

impl Saved {
    pub fn Export(&self) -> Option<Library> {
        let mut Seen = HashSet::new();
        let Players = self
            .Players
            .iter()
            .filter(|P| CanonicalId(&P.Who.Id) && Seen.insert(&P.Who.Id))
            .map(|P| PublicBookmark {
                Name: P.Who.Name.clone(),
                Id: P.Who.Id.clone(),
            })
            .collect();
        let Games = self
            .Games
            .iter()
            .map(|G| serde_json::from_value(G.Encode()).ok())
            .collect::<Option<_>>()?;
        let Data = Library {
            Version: 1,
            Players,
            Games,
        };
        Data.Valid().then_some(Data)
    }
    pub fn Import(Data: Library) -> Option<Self> {
        if !Data.Valid() {
            return None;
        }
        Saved::Decode(&serde_json::to_vec(&Data).ok()?)
    }
    pub fn Merge(&mut self, Data: Self, Keep: usize) -> (usize, usize) {
        let Before = self.Players.len();
        for P in Data.Players {
            if self.Players.len() >= BOOKMARK_LIMIT {
                break;
            }
            if !self.Players.iter().any(|B| B.Who.Id == P.Who.Id) {
                self.Players.push(P);
            }
        }
        let Mutated = self.Players.len() - Before;
        let Games = self.Games.len();
        // Preserve every local record. Only use free slots for imported games.
        for G in Data.Games {
            if self.Games.len() >= Keep.min(MAX_GAMES) {
                break;
            }
            if self.Game(G.Id).is_none() {
                self.Games.push(G);
            }
        }
        self.Games.sort_by_key(|G| std::cmp::Reverse(G.Id));
        (Mutated, self.Games.len() - Games)
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn ExcludesPrivateFieldsAndNeverOverwritesLocalItems() {
        let mut Library = Saved::Example();
        let Bookmark = Bookmark {
            Who: Identity {
                Id: "1".repeat(32),
                Name: "Juniper".into(),
            },
            Head: Some([1234; 64]),
        };
        Library.Players.push(Bookmark.clone());
        Library.Me = Some(Bookmark);
        Library.Players.push(Bookmark {
            Who: Identity {
                Id: String::new(),
                Name: "LocalOnly".into(),
            },
            Head: None,
        });
        let Upload = Library.Export().unwrap();
        let Text = serde_json::to_string(&Upload).unwrap();
        for Field in ["\"Me\"", "Head", "LocalOnly"] {
            assert!(!Text.contains(Field));
        }
        let Data = Saved::Import(Upload).unwrap();
        assert!(Data.Me.is_none() && Data.Players[0].Head.is_none());
        let mut Empty = Saved::default();
        assert_eq!(Empty.Merge(Data.clone(), 0), (1, 0));
        assert_eq!(Empty.Merge(Data.clone(), 2), (0, 2));
        assert_eq!(Empty.Merge(Data.clone(), 2), (0, 0));
        assert_eq!(Library.Merge(Data, 50), (0, 0));
        assert!(Library.Players[0].Head.is_some());
    }
}
