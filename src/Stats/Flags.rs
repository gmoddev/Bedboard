//! Local comparisons against published community benchmarks and documented app defaults.
//! This deliberately has no access to player identity, other profiles, or the network.
use super::Stats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Band {
    Unknown,
    LowCount,
    Typical,
    High,
    Unusual,
}

impl Band {
    pub fn Label(self) -> &'static str {
        match self {
            Self::Unknown => "—",
            Self::LowCount => "Too few",
            Self::Typical => "Typical",
            Self::High => "High",
            Self::Unusual => "Unusual",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Comparison {
    pub Metric: usize,
    pub Band: Band,
    // Both cutoffs are in hundredths of a ratio, including win odds for the percentage row.
    pub High: u32,
    pub Unusual: u32,
}

impl Comparison {
    pub fn Label(self, Cutoff: u32) -> String {
        if self.Metric == 3 {
            format!("{:.1}%", 100.0 * Cutoff as f64 / (100 + Cutoff) as f64)
        } else {
            format!("{:.2}", Cutoff as f64 / 100.0)
        }
    }
}

pub struct Review {
    pub Rows: [Comparison; 5],
    pub Games: Option<u64>,
    pub Minimum: u64,
    pub Required: usize,
    pub Count: usize,
    pub Available: usize,
}

impl Review {
    pub fn Enough(&self) -> bool {
        self.Games.is_some_and(|G| G >= self.Minimum)
    }
    pub fn Flagged(&self) -> bool {
        self.Enough() && self.Count >= self.Required
    }
    pub fn Label(&self) -> &'static str {
        if self.Games.is_none() {
            "Missing data"
        } else if !self.Enough() {
            "Small sample"
        } else if self.Flagged() {
            "Unusual stats"
        } else if self.Available < self.Required {
            "Limited data"
        } else {
            "Compare stats"
        }
    }
}

// Compare raw counts before formatting. A rounded 9.996 must not clear a 10.00 cutoff.
fn Compare(Metric: usize, A: Option<u64>, B: Option<u64>, Minimum: u64, (High, Unusual): (u32, u32)) -> Comparison {
    let Band = match A.zip(B) {
        None => Band::Unknown,
        Some((Top, Bottom)) if Top.saturating_add(Bottom) < Minimum => Band::LowCount,
        Some((Top, Bottom)) => {
            // A known zero denominator uses the same convention as Metrics. For
            // win percentage, B is games minus wins, and 100% is exact.
            let Denominator = if Metric == 3 { Bottom } else { Bottom.max(1) };
            let Meets = |Point: u32| (Top as u128) * 100 >= (Point as u128) * (Denominator as u128);
            if Meets(Unusual) {
                Band::Unusual
            } else if Meets(High) {
                Band::High
            } else {
                Band::Typical
            }
        }
    };
    Comparison {
        Metric,
        Band,
        High,
        Unusual,
    }
}

impl Stats {
    pub fn Review(&self, Mode: usize, Minimum: u64, Required: usize, BedLimit: u32) -> Review {
        let [Wins, Losses, Finals, FinalDeaths, Beds, Lost, Kills, Deaths, _, _, _] = self.Modes[Mode];
        let Games = self.Games(Mode);
        let mut BedLimits = match Mode {
            1 => (200, 400),
            3..=5 => (100, 200),
            _ => (150, 300),
        };
        if BedLimit > 0 {
            BedLimits.1 = BedLimit;
        }
        let WinLimits = match Mode {
            1 | 2 => (75, 200),
            5 => (400, 900),
            _ => (210, 400),
        };
        let ValidWins = Wins.filter(|W| Games.is_some_and(|G| G > 0 && *W <= G && Losses.is_none_or(|L| L <= G)));
        let NonWins = Games.zip(ValidWins).map(|(G, W)| G - W);
        let Rows = [
            Compare(0, Finals, FinalDeaths, 50, (450, 1000)),
            Compare(11, Kills, Deaths, 100, (135, 200)),
            Compare(2, Beds, Lost, 30, BedLimits),
            Compare(1, ValidWins, Losses, 1, WinLimits),
            Compare(3, ValidWins, NonWins, 1, WinLimits),
        ];
        // Win rate and W/L express the same outcomes. If reported games differ
        // from wins + losses use the less extreme reading, or rate alone if needed.
        let WinsBand = if Losses.is_some() {
            Rows[3].Band.min(Rows[4].Band)
        } else {
            Rows[4].Band
        };
        let Groups = [Rows[0].Band, Rows[1].Band, Rows[2].Band, WinsBand];
        Review {
            Rows,
            Games,
            Minimum,
            Required,
            Count: Groups.iter().filter(|B| **B == Band::Unusual).count(),
            Available: Groups.iter().filter(|B| **B >= Band::Typical).count(),
        }
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    use crate::Stats::{Counts, MAX_COUNT, MODES};
    fn Sample(Row: Counts) -> Stats {
        Stats {
            Level: None,
            Coins: None,
            Modes: [Row; 6],
        }
    }

    #[test]
    fn AWinRateAndWinLossTogetherOnlyGiveOneVote() {
        let S = Sample([80, 20, 49, 20, 20, 20, 80, 100, 100, 0, 0].map(Some));
        let R = S.Review(0, 100, 2, 0);
        assert_eq!(R.Rows[3].Band, Band::Unusual);
        assert_eq!(R.Rows[4].Band, Band::Unusual);
        assert_eq!(R.Rows[4].Label(R.Rows[4].Unusual), "80.0%");
        assert_eq!(R.Count, 1);
        assert!(!R.Flagged());
        let mut Counts = S.Modes[0];
        Counts[8] = Some(200);
        assert_eq!(Sample(Counts).Review(0, 100, 2, 0).Count, 0);
        Counts[8] = Some(60);
        assert_eq!(Sample(Counts).Review(0, 50, 2, 0).Available, 3);
        Counts[8] = None;
        assert_eq!(Sample(Counts).Review(0, 100, 2, 0).Games, Some(100));
        Counts[1] = None;
        Counts[8] = Some(100);
        assert_eq!(Sample(Counts).Review(0, 100, 2, 0).Count, 1);
    }

    #[test]
    fn SampleSizeSparseDataAndSensitivityGateFlags() {
        let Mut = [80, 20, 200, 20, 20, 20, 140, 100, 100, 0, 0].map(Some);
        let S = Sample(Mut);
        let R = S.Review(0, 100, 2, 0);
        assert_eq!(R.Count, 2);
        assert_eq!(R.Rows[1].Band, Band::High);
        assert!(R.Flagged());
        assert!(!S.Review(0, 100, 3, 0).Flagged());
        assert!(!S.Review(0, 250, 2, 0).Flagged());
        let Few = Sample([95, 5, 10, 0, 10, 0, 90, 0, 100, 0, 0].map(Some));
        let R = Few.Review(0, 100, 2, 0);
        assert_eq!(R.Count, 1);
        assert_eq!(R.Available, 1);
        assert!(!R.Flagged());
        assert!(R.Rows[..3].iter().all(|R| R.Band == Band::LowCount));
        let Unknown = Sample([None; 11]).Review(0, 100, 2, 0);
        assert_eq!(Unknown.Games, None);
        assert!(!Unknown.Flagged() && Unknown.Available == 0);
        assert!(!Stats::Example(1).Review(0, 100, 2, 0).Flagged());
        assert!(Stats::Example(0).Review(0, 100, 2, 0).Flagged());
    }

    #[test]
    fn ModeThresholdsAndExactRounding() {
        let S = Sample([70, 30, 2499, 250, 40, 20, 135, 100, 100, 0, 0].map(Some));
        assert_eq!(S.Metrics(0)[0].as_deref(), Some("10.00"));
        for (Mode, Expected) in [0, 1, 1, 1, 1, 1].into_iter().enumerate() {
            let R = S.Review(Mode, 100, 2, 0);
            assert_eq!(R.Count, Expected, "{}", MODES[Mode]);
            assert_eq!(R.Rows[0].Band, Band::High);
            assert_eq!(R.Rows[1].Band, Band::High);
            assert!(!R.Flagged());
        }
        assert_eq!(S.Review(1, 100, 2, 0).Rows[4].Label(200), "66.7%");
        assert_eq!(S.Review(3, 100, 2, 400).Count, 0);
        assert_eq!(S.Review(3, 100, 2, 600).Rows[2].Unusual, 600);
        assert_eq!(S.Review(5, 100, 2, 0).Rows[4].Label(900), "90.0%");
        let mut OnlyOverall = Stats::Example(0);
        OnlyOverall.Modes[1] = [None; 11];
        assert!(!OnlyOverall.Review(1, 100, 2, 0).Flagged());
        let Large = Sample([Some(MAX_COUNT); 11]);
        assert_eq!(Large.Review(0, 100, 2, 0).Count, 0);
    }
}
