use qck_native_app::{Storage, ThemeMode};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Theme,
    Density,
    Columns,
    Order,
    ShowSelf,
    ShowDeparted,
    FinalsLast,
    Flags,
    GridFlags,
    MinGames,
    Needed,
    BedLimit,
    Topmost,
    Remember,
    AutoLaunch,
    OnDeath,
    OnKill,
    FinalOnly,
    Popup,
    CloseTabs,
    GameCache,
    OpenMatch,
    CopyKiller,
    CopyVictim,
    RightClick,
    Format,
    ValueOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoTab {
    #[default]
    Off,
    Background,
    Selected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub Theme: ThemeMode,
    pub Compact: bool,
    pub Columns: usize,
    pub Order: usize,
    pub ShowSelf: bool,
    pub ShowDeparted: bool,
    pub FinalsLast: bool,
    pub Flags: bool,
    pub GridFlags: bool,
    pub MinGames: u64,
    pub Needed: usize,
    pub BedLimit: u32,
    pub Topmost: bool,
    pub Remember: bool,
    pub AutoLaunch: bool,
    pub OnDeath: AutoTab,
    pub OnKill: AutoTab,
    pub FinalOnly: bool,
    pub Popup: bool,
    pub CloseTabs: bool,
    pub GameCache: usize,
    pub OpenMatch: bool,
    pub CopyKiller: bool,
    pub CopyVictim: bool,
    pub RightClick: bool,
    pub Format: usize,
    pub ValueOnly: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            Theme: ThemeMode::Dark,
            Compact: false,
            Columns: 0,
            Order: 0,
            ShowSelf: true,
            ShowDeparted: true,
            FinalsLast: true,
            Flags: true,
            GridFlags: true,
            MinGames: 100,
            Needed: 2,
            BedLimit: 0,
            Topmost: false,
            Remember: true,
            AutoLaunch: true,
            OnDeath: AutoTab::Off,
            OnKill: AutoTab::Off,
            FinalOnly: false,
            Popup: false,
            CloseTabs: true,
            GameCache: 0,
            OpenMatch: true,
            CopyKiller: false,
            CopyVictim: false,
            RightClick: true,
            Format: 0,
            ValueOnly: false,
        }
    }
}

impl Choice {
    pub const ALL: [Choice; 27] = [
        Self::Theme,
        Self::Density,
        Self::Columns,
        Self::Order,
        Self::ShowSelf,
        Self::ShowDeparted,
        Self::FinalsLast,
        Self::Flags,
        Self::GridFlags,
        Self::MinGames,
        Self::Needed,
        Self::BedLimit,
        Self::Topmost,
        Self::Remember,
        Self::AutoLaunch,
        Self::OnDeath,
        Self::OnKill,
        Self::FinalOnly,
        Self::Popup,
        Self::CloseTabs,
        Self::GameCache,
        Self::OpenMatch,
        Self::CopyKiller,
        Self::CopyVictim,
        Self::RightClick,
        Self::Format,
        Self::ValueOnly,
    ];

    pub fn Options(self) -> &'static [&'static str] {
        match self {
            Self::Theme => &["Dark", "Light", "System"],
            Self::Density => &["Standard", "Compact"],
            Self::Columns => &["Auto", "3", "4", "5", "6", "8"],
            Self::Order => &["Team", "Name", "Arrival"],
            Self::GameCache => &["Off", "5", "10", "25", "50"],
            Self::MinGames => &["50", "100", "250", "500"],
            Self::Needed => &["2 of 4", "3 of 4", "4 of 4"],
            Self::BedLimit => &["By mode", "4.00", "6.00"],
            Self::OnDeath | Self::OnKill => &["Off", "New tab", "Show tab"],
            Self::Format => &["Short", "Detailed", "CSV"],
            _ => &[],
        }
    }

    pub fn Enabled(self, C: Config) -> bool {
        let Tabs = C.OnDeath != AutoTab::Off || C.OnKill != AutoTab::Off;
        match self {
            Self::FinalOnly => Tabs || C.CopyKiller || C.CopyVictim,
            Self::Popup => Tabs,
            Self::MinGames | Self::Needed | Self::GridFlags | Self::BedLimit => C.Flags,
            _ => true,
        }
    }
}

impl Config {
    pub fn Selected(self, Key: Choice) -> usize {
        use Choice::*;
        match Key {
            Theme => match self.Theme {
                ThemeMode::Dark => 0,
                ThemeMode::Light => 1,
                ThemeMode::System => 2,
            },
            Density => self.Compact as usize,
            Columns => [0, 3, 4, 5, 6, 8].iter().position(|V| *V == self.Columns).unwrap_or(0),
            Order => self.Order,
            ShowSelf => self.ShowSelf as usize,
            ShowDeparted => self.ShowDeparted as usize,
            FinalsLast => self.FinalsLast as usize,
            Flags => self.Flags as usize,
            GridFlags => self.GridFlags as usize,
            MinGames => [50, 100, 250, 500]
                .iter()
                .position(|V| *V == self.MinGames)
                .unwrap_or(1),
            Needed => self.Needed.saturating_sub(2),
            BedLimit => [0, 400, 600].iter().position(|V| *V == self.BedLimit).unwrap_or(0),
            Topmost => self.Topmost as usize,
            Remember => self.Remember as usize,
            AutoLaunch => self.AutoLaunch as usize,
            OnDeath => self.OnDeath as usize,
            OnKill => self.OnKill as usize,
            FinalOnly => self.FinalOnly as usize,
            Popup => self.Popup as usize,
            CloseTabs => self.CloseTabs as usize,
            GameCache => GAME_LIMITS.iter().position(|N| *N == self.GameCache).unwrap_or(0),
            OpenMatch => self.OpenMatch as usize,
            CopyKiller => self.CopyKiller as usize,
            CopyVictim => self.CopyVictim as usize,
            RightClick => self.RightClick as usize,
            Format => self.Format,
            ValueOnly => self.ValueOnly as usize,
        }
    }

    pub fn Set(&mut self, Key: Choice, Index: usize) -> bool {
        use Choice::*;
        if Index >= Key.Options().len().max(2) {
            return false;
        }
        let Flag = Index == 1;
        let Tab = || [AutoTab::Off, AutoTab::Background, AutoTab::Selected][Index];
        match Key {
            Theme => self.Theme = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System][Index],
            Density => self.Compact = Flag,
            Columns => self.Columns = [0, 3, 4, 5, 6, 8][Index],
            Order => self.Order = Index,
            ShowSelf => self.ShowSelf = Flag,
            ShowDeparted => self.ShowDeparted = Flag,
            FinalsLast => self.FinalsLast = Flag,
            Flags => self.Flags = Flag,
            GridFlags => self.GridFlags = Flag,
            MinGames => self.MinGames = [50, 100, 250, 500][Index],
            Needed => self.Needed = Index + 2,
            BedLimit => self.BedLimit = [0, 400, 600][Index],
            Topmost => self.Topmost = Flag,
            Remember => self.Remember = Flag,
            AutoLaunch => self.AutoLaunch = Flag,
            OnDeath => self.OnDeath = Tab(),
            OnKill => self.OnKill = Tab(),
            FinalOnly => self.FinalOnly = Flag,
            Popup => self.Popup = Flag,
            CloseTabs => self.CloseTabs = Flag,
            GameCache => self.GameCache = GAME_LIMITS[Index],
            OpenMatch => self.OpenMatch = Flag,
            CopyKiller => self.CopyKiller = Flag,
            CopyVictim => self.CopyVictim = Flag,
            RightClick => self.RightClick = Flag,
            Format => self.Format = Index,
            ValueOnly => self.ValueOnly = Flag,
        }
        true
    }

    pub fn Encode(self) -> Vec<u8> {
        let mut Object = json!({"Version":1});
        for Key in Choice::ALL {
            Object[format!("{Key:?}")] = self.Selected(Key).into();
        }
        Object.to_string().into_bytes()
    }

    fn Decode(Bytes: &[u8]) -> Option<Self> {
        let Object: Value = serde_json::from_slice(Bytes).ok()?;
        if Object["Version"] != 1 {
            return None;
        }
        let mut Out = Self::default();
        for Key in Choice::ALL {
            if let Some(Choice) = Object.get(format!("{Key:?}")) {
                if !Out.Set(Key, Choice.as_u64()?.try_into().ok()?) {
                    return None;
                }
            }
        }
        Some(Out)
    }

    pub fn Load(Directory: &Path) -> Result<Self, String> {
        let File = Directory.join("Settings.json");
        let Some(Bytes) = Storage::ReadBounded(&File, 8192)? else {
            return Ok(Self::default());
        };
        Self::Decode(&Bytes).ok_or_else(|| "Settings could not be read.".into())
    }

    pub fn Save(self, Directory: &Path) -> Result<(), String> {
        let File = Directory.join("Settings.json");
        if let Some(Bytes) = Storage::ReadBounded(&File, 8192)? {
            if Self::Decode(&Bytes).is_none() {
                Storage::AtomicWrite(&Directory.join("Settings.unreadable.json"), &Bytes)?;
            }
        }
        Storage::AtomicWrite(&File, &self.Encode())
    }
}

pub const GAME_LIMITS: [usize; 5] = [0, 5, 10, 25, 50];

#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn OlderSettingsDefaultToLaunchAndKeepOtherChoices() {
        let mut C = Config::Decode(br#"{"Version":1,"OnDeath":2,"ShowSelf":0}"#).unwrap();
        assert!(C.AutoLaunch && !C.ShowSelf && C.OnDeath == AutoTab::Selected);
        assert_eq!(C.GameCache, 0);
        assert!(C.FinalsLast && C.Flags && C.GridFlags && C.MinGames == 100 && C.Needed == 2);
        assert!(C.Set(Choice::AutoLaunch, 0));
        let Saved = Config::Decode(&C.Encode()).unwrap();
        assert!(!Saved.AutoLaunch && !Saved.ShowSelf && Saved.OnDeath == AutoTab::Selected);
        assert!(Config::Decode(br#"{"Version":1,"AutoLaunch":2}"#).is_none());
    }
    #[test]
    fn AllSettingsRoundTripIndependently() {
        let mut C = Config::default();
        for Key in Choice::ALL {
            for I in 0..Key.Options().len().max(2) {
                assert!(C.Set(Key, I));
                assert_eq!(C.Selected(Key), I);
                assert_eq!(Config::Decode(&C.Encode()), Some(C));
            }
            assert!(!C.Set(Key, usize::MAX));
        }
        assert!(!C.Encode().windows(3).any(|K| K == b"Key"));
    }
    #[test]
    fn CorruptPreferencesAreNeverSilentlyOverwritten() {
        assert!(Config::Decode(br#"{"Version":1,"Format":9}"#).is_none());
        assert!(Config::Decode(br#"{"Version":1,"ShowSelf":"no"}"#).is_none());
        let Root = std::env::temp_dir().join(format!("Bedboard-Config-{}", std::process::id()));
        Storage::AtomicWrite(&Root.join("Settings.json"), b"bad data").unwrap();
        assert!(Config::Load(&Root).is_err());
        Config::default().Save(&Root).unwrap();
        assert_eq!(
            std::fs::read(Root.join("Settings.unreadable.json")).unwrap(),
            b"bad data"
        );
        for Name in ["Settings.json", "Settings.unreadable.json"] {
            std::fs::remove_file(Root.join(Name)).unwrap();
        }
        std::fs::remove_dir(Root).unwrap();
    }
    #[test]
    fn DisabledActionsKeepTheirValues() {
        let mut C = Config {
            Popup: true,
            FinalOnly: true,
            ..Config::default()
        };
        assert!(!Choice::Popup.Enabled(C) && !Choice::FinalOnly.Enabled(C));
        C.CopyKiller = true;
        assert!(!Choice::Popup.Enabled(C) && Choice::FinalOnly.Enabled(C));
        C.OnDeath = AutoTab::Selected;
        assert!(Choice::Popup.Enabled(C) && C.Popup && C.FinalOnly);
        C.Flags = false;
        assert!(!Choice::GridFlags.Enabled(C) && !Choice::Needed.Enabled(C) && !Choice::MinGames.Enabled(C));
    }
}
