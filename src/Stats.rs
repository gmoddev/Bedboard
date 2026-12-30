use serde_json::{json, Value};
pub mod Flags;

pub const MODES: [&str; 6] = ["Overall", "Solo", "Doubles", "3v3v3v3", "4v4v4v4", "4v4"];
const PREFIXES: [&str; 6] = ["", "eight_one_", "eight_two_", "four_three_", "four_four_", "two_four_"];
const FIELDS: [&str; 11] = [
    "wins",
    "losses",
    "final_kills",
    "final_deaths",
    "beds_broken",
    "beds_lost",
    "kills",
    "deaths",
    "games_played",
    "resources_collected",
    "items_purchased",
];
pub const LABELS: [&str; 16] = [
    "Final K/D",
    "Win / loss",
    "Beds ratio",
    "Win rate",
    "Final kills",
    "Wins",
    "Beds broken",
    "Games played",
    "Final deaths",
    "Losses",
    "Beds lost",
    "K/D",
    "Kills",
    "Deaths",
    "Resources",
    "Items bought",
];

pub const TTL: u64 = 4 * 60 * 60;
const MAX_COUNT: u64 = 999_999_999_999;
type Counts = [Option<u64>; 11];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIssue {
    NoMatch,
    NoStats,
    Malformed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stats {
    pub Level: Option<u64>,
    pub Coins: Option<u64>,
    Modes: [Counts; 6],
}

fn Level(Xp: u64) -> u64 {
    let Prestige = Xp / 487000 * 100;
    let Remainder = Xp % 487000;
    Prestige
        + match Remainder {
            0..500 => 0,
            500..1500 => 1,
            1500..3500 => 2,
            3500..7000 => 3,
            _ => 4 + (Remainder - 7000) / 5000,
        }
}

fn Count(V: &Value) -> Option<u64> {
    V.as_u64().filter(|N| *N <= MAX_COUNT)
}

pub fn Number(N: u64) -> String {
    let Text = N.to_string();
    let mut Result = String::new();
    for (I, C) in Text.chars().enumerate() {
        if I != 0 && (Text.len() - I).is_multiple_of(3) {
            Result.push(',');
        }
        Result.push(C);
    }
    Result
}

fn Ratio(A: Option<u64>, B: Option<u64>) -> Option<String> {
    // The conventional Bed Wars ratio with no deaths is the numerator.
    // Absent counts are unknown and must not be treated as zero.
    Some(format!("{:.2}", A? as f64 / B?.max(1) as f64))
}

impl Stats {
    fn Games(&self, Mode: usize) -> Option<u64> {
        let Row = self.Modes[Mode];
        Row[8].or_else(|| Row[0]?.checked_add(Row[1]?))
    }

    pub fn Parse(Reply: &Value, Id: &str, Name: &str) -> Result<Self, ProfileIssue> {
        use ProfileIssue::*;
        if Reply["success"] != true {
            return Err(Malformed);
        }
        let P = Reply.get("player").ok_or(Malformed)?;
        if P.is_null() {
            return Err(NoMatch);
        }
        let Display = P["displayname"]
            .as_str()
            .filter(|S| crate::Protocol::Username(S))
            .ok_or(Malformed)?;
        let PublicId = P["uuid"].as_str().ok_or(Malformed)?.replace('-', "");
        if !PublicId.eq_ignore_ascii_case(Id) {
            return Err(Malformed);
        }
        // Never substitute another name or pass it back to the dashboard.
        if !Display.eq_ignore_ascii_case(Name) {
            return Err(NoMatch);
        }
        let Raw = &P["stats"]["Bedwars"];
        if Raw.is_null() {
            // A general achievement alone must not turn an incomplete profile
            // into a four-hour cached result with no Bed Wars data.
            return Err(NoStats);
        }
        if !Raw.is_object() {
            return Err(Malformed);
        }
        let Modes = std::array::from_fn(|I| {
            std::array::from_fn(|J| Count(&Raw[format!("{}{}_bedwars", PREFIXES[I], FIELDS[J])]))
        });
        let Level = Count(&P["achievements"]["bedwars_level"]).or_else(|| Count(&Raw["Experience"]).map(Level));
        let Coins = Count(&Raw["coins"]);
        if Level.is_none() && Coins.is_none() && Modes.iter().flatten().all(Option::is_none) {
            return Err(NoStats);
        }
        Ok(Self { Level, Coins, Modes })
    }

    pub fn Encode(&self) -> Value {
        json!({"Level":self.Level, "Coins":self.Coins, "Modes":self.Modes})
    }

    pub fn Decode(V: &Value) -> Option<Self> {
        let Modes = serde_json::from_value::<[Counts; 6]>(V.get("Modes")?.clone()).ok()?;
        if Modes.iter().flatten().flatten().any(|N| *N > MAX_COUNT) {
            return None;
        }
        Some(Self {
            Level: Count(&V["Level"]),
            Coins: Count(&V["Coins"]),
            Modes,
        })
    }

    pub fn Favorite(&self) -> Option<&'static str> {
        (1..MODES.len())
            .filter(|I| self.Modes[*I][8].is_some_and(|G| G > 0))
            .max_by_key(|I| self.Modes[*I][8])
            .map(|I| MODES[I])
    }

    pub fn Metrics(&self, Mode: usize) -> [Option<String>; 16] {
        let [Wins, Losses, Finals, FinalDeaths, Beds, BedsLost, Kills, Deaths, _, Resources, Items] =
            self.Modes[Mode];
        let Games = self.Games(Mode);
        let Rate = Wins
            .zip(Games)
            .filter(|(W, G)| *G != 0 && W <= G)
            .map(|(W, G)| format!("{:.1}%", 100.0 * W as f64 / G as f64));
        [
            Ratio(Finals, FinalDeaths),
            Ratio(Wins, Losses),
            Ratio(Beds, BedsLost),
            Rate,
            Finals.map(Number),
            Wins.map(Number),
            Beds.map(Number),
            Games.map(Number),
            FinalDeaths.map(Number),
            Losses.map(Number),
            BedsLost.map(Number),
            Ratio(Kills, Deaths),
            Kills.map(Number),
            Deaths.map(Number),
            Resources.map(Number),
            Items.map(Number),
        ]
    }

    pub fn Copy(&self, Name: &str, Mode: usize, Format: usize) -> String {
        let Values = self.Metrics(Mode);
        let Stars = self.Level.map(|N| format!(" [{}★]", Number(N))).unwrap_or_default();
        let Header = format!("{Name}{Stars} · {}", MODES[Mode]);
        let Available = |I: usize| Values[I].as_ref().map(|V| format!("{} {V}", LABELS[I]));
        match Format {
            2 => {
                let mut Fields = vec![
                    Name.to_owned(),
                    MODES[Mode].to_owned(),
                    self.Level.map(|N| N.to_string()).unwrap_or_default(),
                ];
                Fields.extend(Values.iter().map(|V| V.as_deref().unwrap_or_default().replace(',', "")));
                Fields.push(self.Coins.map(|N| N.to_string()).unwrap_or_default());
                format!("Player,Mode,Level,{},Coins\r\n{}", LABELS.join(","), Fields.join(","))
            }
            1 => {
                let mut Output = vec![Header];
                Output.extend((0..16).filter_map(Available));
                if let Some(N) = self.Coins {
                    Output.push(format!("Coins {}", Number(N)));
                }
                Output.join("\r\n")
            }
            _ => {
                let mut Output = vec![Header];
                Output.extend([0, 5, 1, 6, 2, 3].into_iter().filter_map(Available));
                Output.join(" · ")
            }
        }
    }

    pub fn Example(I: usize) -> Self {
        let Seed = (I as u64 * 139 + 327) % 1013;
        let mut Modes = [[None; 11]; 6];
        for (M, Row) in Modes.iter_mut().enumerate().skip(1) {
            let N = Seed * (M as u64 + 2) / 3 + 23;
            // Include a standout, a short history, and a range of everyday profiles.
            let (W, L, Finals, Beds, Kills) = match I {
                0 => (4 * N, N - 17, N * 11, N * 4, N * 7),
                1 => (6, 1, 19, 6, 21),
                3 => (2 * N, N, N * 6, N * 2, N * 5),
                _ => (N, N * (2 + I as u64 % 5), N * 2, N, N * (2 + I as u64 % 3)),
            };
            *Row = [
                W,
                L,
                Finals,
                L,
                Beds,
                if I == 1 { 1 } else { L + N / 2 },
                Kills,
                if I == 1 { 6 } else { N * 3 + 43 },
                W + L,
                (W + L) * 300,
                (W + L) * 53,
            ]
            .map(Some);
        }
        Modes[0] = std::array::from_fn(|J| Some(Modes[1..].iter().filter_map(|A| A[J]).sum()));
        Self {
            Level: Some(if I == 1 { 4 } else { Seed }),
            Coins: Some(Seed * 1793),
            Modes,
        }
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    const ID: &str = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";
    fn Response() -> Value {
        json!({
        "success":true,"player":{"displayname":"Juniper", "uuid":ID, "stats":{"Bedwars":{
            "Experience":487500, "wins_bedwars":1200,"losses_bedwars":300,
            "final_kills_bedwars":110, "final_deaths_bedwars":9,"beds_broken_bedwars":4,"beds_lost_bedwars":0,
            "eight_two_wins_bedwars":0, "eight_two_games_played_bedwars":42,"four_four_kills_bedwars":35,
            "two_four_kills_bedwars":4,"resources_collected_bedwars":9999999
        }}}})
    }
    #[test]
    fn VerifyIdentityAndNoUnexpectedFields() {
        let V = Response();
        assert_eq!(Stats::Parse(&V, ID, "Other"), Err(ProfileIssue::NoMatch));
        assert_eq!(Stats::Parse(&V, "other", "Juniper"), Err(ProfileIssue::Malformed));
        let S = Stats::Parse(&V, ID, "JUNIPER").unwrap();
        assert_eq!(Some(S.clone()), Stats::Decode(&S.Encode()));
        assert_eq!(S.Level, Some(101));
        assert_eq!(S.Favorite(), Some("Doubles"));
        let M = S.Metrics(0);
        for (K, V) in [
            (0, "12.22"),
            (1, "4.00"),
            (2, "4.00"),
            (3, "80.0%"),
            (5, "1,200"),
            (7, "1,500"),
            (14, "9,999,999"),
        ] {
            assert_eq!(M[K].as_deref(), Some(V));
        }
        assert!(M[11].is_none());
        assert_eq!(S.Metrics(2)[5].as_deref(), Some("0"));
        assert_eq!(S.Metrics(2)[3].as_deref(), Some("0.0%"));
        assert_eq!(S.Metrics(4)[12].as_deref(), Some("35"));
        assert_eq!(S.Metrics(5)[12].as_deref(), Some("4"));
        assert!(S.Metrics(1).iter().all(Option::is_none));
    }
    #[test]
    fn PrestigeAndLevelBoundaries() {
        for (Xp, N) in [
            (0, 0),
            (499, 0),
            (500, 1),
            (1499, 1),
            (1500, 2),
            (3500, 3),
            (6999, 3),
            (7000, 4),
            (11999, 4),
            (12000, 5),
            (486999, 99),
            (487000, 100),
            (974500, 201),
        ] {
            assert_eq!(Level(Xp), N);
        }
        let mut V = Response();
        V["player"]["achievements"] = json!({"bedwars_level":847});
        assert_eq!(Stats::Parse(&V, ID, "Juniper").unwrap().Level, Some(847));
    }
    #[test]
    fn ClipboardFormatsRespectModeAndMissingValues() {
        let S = Stats::Parse(&Response(), ID, "Juniper").unwrap();
        assert!(S.Copy("Juniper", 0, 0).contains("Wins 1,200"));
        assert!(S.Copy("Juniper", 2, 1).contains("Doubles\r\nWin rate 0.0%"));
        assert!(!S.Copy("Juniper", 2, 1).contains("Final kills"));
        let Csv = S.Copy("Juniper", 0, 2);
        let Rows: Vec<_> = Csv.lines().collect();
        assert_eq!(Rows.len(), 2);
        assert_eq!(Rows[0].split(',').count(), Rows[1].split(',').count());
        assert!(Rows[1].contains(",1200,"));
    }
}
