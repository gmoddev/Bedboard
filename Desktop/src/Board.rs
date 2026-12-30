#[cfg(feature = "hosted")]
use crate::Service::{Archive, Transfer};
use crate::{
    Config::{AutoTab, Choice, Config},
    Protocol::{Combat, Frame, Identity, Phase, Player},
    Saved::{Bookmark, Current, Saved, Section, BOOKMARK_LIMIT},
    Service::{Health, KeyState, Now, Profile, Request, ResponseUi},
    Stats::{Flags::Review, Stats, LABELS, TTL},
};
use std::sync::Arc;
mod Personal;
mod Team;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pinned {
    Match,
    Me,
    Team,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Layout,
    Events,
    Clipboard,
    Flags,
    Api,
    Library,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    #[cfg(feature = "hosted")]
    Transfer(Transfer),
    Home,
    Me,
    Team,
    TeamStats(Identity),
    TeamValue(Identity, usize),
    CopyTeam,
    Remember(Identity),
    Settings(Menu),
    Back,
    Choice(Choice, usize),
    Open(Identity),
    Select(Identity),
    Close(Identity),
    CloseAll,
    ShiftTabs(i32),
    CopyName(Identity),
    SavePlayer(Identity),
    SavedPlayer(Identity),
    Shelf(Section),
    CopyGame(u64),
    Delete(Confirm),
    CopyStats,
    CopyValue(usize),
    Mode(usize),
    Compare,
    Load,
    Retry(Identity),
    Preview,
    Simulate(bool),
    ClearSearch,
    ClearBookmarks,
    Page(i32),
    Pair,
    SignOut,
    SaveKey,
    Forget,
    ClearCache,
    Cancel,
    Confirm,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirm {
    #[cfg(feature = "hosted")]
    Transfer(Transfer, [u8; 32]),
    Forget,
    Clear,
    Games,
    Game(u64),
    Player(Identity),
    Reduce(usize),
}

pub enum Effect {
    Api(Request),
    Save(Config),
    Store(Saved),
    Copy(String, String),
    Popup(Player, bool, bool),
    ReadKey,
    ResetSearch,
    ResetBookmarks,
}

#[derive(Clone)]
pub struct Tab {
    pub Row: Player,
    pub Data: Profile,
    pub Mode: usize,
    pub Compare: bool,
    pub Viewed: bool,
    pub Event: Option<Combat>,
    pub Demo: bool,
}

impl Tab {
    pub fn Highlight(&self, C: Config) -> bool {
        self.Viewed && self.Review(C).is_some_and(|R| R.Flagged())
    }
    pub fn Review(&self, C: Config) -> Option<Review> {
        if !C.Flags {
            return None;
        }
        match &self.Data {
            Profile::Ready(Data, At) if self.Demo || Now().saturating_sub(*At) < TTL => {
                Some(Data.Review(self.Mode, C.MinGames, C.Needed, C.BedLimit))
            }
            _ => None,
        }
    }
}

pub struct Board {
    pub Settings: Config,
    pub Health: Health,
    pub Match: Frame,
    pub Tabs: Vec<Tab>,
    pub Active: Option<Identity>,
    pub Pin: Pinned,
    pub Personal: Option<Tab>,
    BeforePreview: Option<Tab>,
    pub FirstTab: usize,
    pub Menu: Option<Menu>,
    pub Filter: String,
    pub PlayerFilter: String,
    pub Scroll: i32,
    pub Notice: Option<String>,
    pub Confirmation: Option<Confirm>,
    pub SavingKey: bool,
    #[cfg(feature = "hosted")]
    pub Transferring: bool,
    pub SettingsError: bool,
    pub Shelf: Section,
    pub Saved: Saved,
    pub SavedError: bool,
    pub SavedUnreadable: bool,
    Examples: Saved,
    Current: Current,
    GameScroll: i32,
    SavedPhase: Phase,
    SavedTabs: Vec<Tab>,
    LastEvent: u64,
}

impl Board {
    pub fn New(Settings: Config) -> Self {
        Self {
            Settings,
            Health: Health::default(),
            Match: Frame::default(),
            Tabs: vec![],
            Active: None,
            Pin: Pinned::Match,
            Personal: None,
            BeforePreview: None,
            FirstTab: 0,
            Menu: None,
            Filter: String::new(),
            PlayerFilter: String::new(),
            Scroll: 0,
            Notice: None,
            Confirmation: None,
            SavingKey: false,
            #[cfg(feature = "hosted")]
            Transferring: false,
            SettingsError: false,
            Shelf: Section::Games,
            Saved: Saved::default(),
            SavedError: false,
            SavedUnreadable: false,
            Examples: Saved::default(),
            Current: Current::default(),
            GameScroll: 0,
            SavedPhase: Phase::Offline,
            SavedTabs: vec![],
            LastEvent: 0,
        }
    }
    pub fn Demo(&self) -> bool {
        self.Match.State == Phase::Demo
    }
    pub fn OnMe(&self) -> bool {
        self.Pin == Pinned::Me && self.Active.is_none()
    }
    pub fn OnTeam(&self) -> bool {
        self.Pin == Pinned::Team && self.Active.is_none()
    }
    pub fn Library(&self) -> &Saved {
        if self.Demo() {
            &self.Examples
        } else {
            &self.Saved
        }
    }
    fn LibraryMut(&mut self) -> &mut Saved {
        if self.Demo() {
            &mut self.Examples
        } else {
            &mut self.Saved
        }
    }
    pub fn Bookmarks(&self) -> Vec<&Bookmark> {
        let Query = self.PlayerFilter.trim().to_ascii_lowercase();
        self.Library()
            .Players
            .iter()
            .filter(|P| Query.is_empty() || P.Who.Name.to_ascii_lowercase().contains(&Query))
            .collect()
    }
    fn ClearBookmarks(&mut self, Out: &mut Vec<Effect>) {
        if !self.PlayerFilter.is_empty() {
            self.PlayerFilter.clear();
            Out.push(Effect::ResetBookmarks);
        }
    }
    fn Store(&mut self, Out: &mut Vec<Effect>) {
        if self.Demo() {
            return;
        }
        if self.SavedUnreadable {
            self.Notice = Some("Saved data unreadable. Changes are temporary.".into());
        } else {
            Out.push(Effect::Store(self.Saved.clone()));
        }
    }
    fn CheckShelf(&mut self) {
        if let Section::Detail(Id) = self.Shelf {
            if self.Library().Game(Id).is_none() {
                self.Shelf = Section::Games;
                self.GameScroll = 0;
                if self.Menu == Some(Menu::Library) {
                    self.Scroll = 0;
                }
                self.Confirmation = None;
            }
        }
    }
    fn SaveGame(&mut self, Next: Phase, Out: &mut Vec<Effect>) {
        if self
            .Saved
            .Finish(&self.Current, &self.Match, Next, Now(), self.Settings.GameCache)
        {
            self.CheckShelf();
            self.Store(Out);
        }
    }
    pub fn BeforeClose(&mut self) -> Vec<Effect> {
        if self.Match.State == Phase::Playing {
            self.Input(Frame::State(Phase::Offline))
        } else {
            vec![]
        }
    }
    pub fn ActiveTab(&self) -> Option<&Tab> {
        if self.OnMe() {
            return self.Personal.as_ref();
        }
        let Id = self.Active.as_ref()?;
        self.Tabs.iter().find(|T| T.Row.Identity() == *Id)
    }
    fn ActiveTabMut(&mut self) -> Option<&mut Tab> {
        if self.OnMe() {
            return self.Personal.as_mut();
        }
        let Id = self.Active.as_ref()?;
        self.Tabs.iter_mut().find(|T| T.Row.Identity() == *Id)
    }
    fn Profiles(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.Tabs
            .iter_mut()
            .chain(&mut self.SavedTabs)
            .chain(&mut self.Personal)
            .chain(&mut self.BeforePreview)
    }
    pub fn Comparing(&self) -> bool {
        self.ActiveTab()
            .is_some_and(|T| T.Compare && T.Review(self.Settings).is_some())
    }
    pub fn NextExpiry(&self, At: u64) -> Option<u64> {
        self.Tabs
            .iter()
            .chain(&self.Personal)
            .filter_map(|T| match T.Data {
                Profile::Ready(_, Stamp) if !T.Demo => Some(Stamp.saturating_add(TTL)),
                _ => None,
            })
            .filter(|Expiry| *Expiry > At)
            .min()
    }
    pub fn FlagMode(&self, Row: &Player) -> Option<&'static str> {
        if !self.Settings.Flags || !self.Settings.GridFlags {
            return None;
        }
        let T = self.ViewedProfile(Row)?;
        T.Highlight(self.Settings).then_some(crate::Stats::MODES[T.Mode])
    }
    pub fn ViewedProfile(&self, Row: &Player) -> Option<&Tab> {
        self.Tabs
            .iter()
            .find(|T| T.Viewed && T.Row.Id == Row.Id && T.Row.Name == Row.Name)
    }
    pub fn Visible(&self) -> Vec<&Player> {
        self.Rows(false)
    }
    fn Rows(&self, TeamOnly: bool) -> Vec<&Player> {
        let C = self.Settings;
        let Side = if TeamOnly {
            let Some(Side) = self.MyTeam() else { return vec![] };
            Some(Side)
        } else {
            None
        };
        let Query = self.Filter.trim().to_ascii_lowercase();
        let mut Rows = self
            .Match
            .Players
            .iter()
            .filter(|P| {
                if let Some(Team) = Side {
                    return !P.You && P.Team == Team && (C.ShowDeparted || P.Present || P.Eliminated);
                }
                (C.ShowSelf || !P.You)
                    && (C.ShowDeparted || P.Present || P.Eliminated)
                    && (Query.is_empty()
                        || P.Name.to_ascii_lowercase().contains(&Query)
                        || P.Side().to_ascii_lowercase().starts_with(&Query))
            })
            .collect::<Vec<_>>();
        match C.Order {
            0 => Rows.sort_by_key(|P| (P.Team, !P.You)),
            1 => Rows.sort_by_cached_key(|P| P.Name.to_ascii_lowercase()),
            _ => {}
        }
        if C.FinalsLast {
            // Stable partition preserves team, name or arrival order in both groups.
            Rows.sort_by_key(|P| P.Eliminated);
        }
        Rows
    }
    fn Close(&mut self, Id: &Identity) {
        let Some(I) = self.Tabs.iter().position(|T| T.Row.Identity() == *Id) else {
            return;
        };
        self.Tabs.remove(I);
        if self.Active.as_ref() == Some(Id) {
            self.Active = self
                .Tabs
                .get(I.min(self.Tabs.len().saturating_sub(1)))
                .map(|T| T.Row.Identity());
            self.Scroll = 0;
        }
        self.FirstTab = self.FirstTab.min(self.Tabs.len().saturating_sub(1));
    }
    fn CloseAll(&mut self) {
        self.Tabs.clear();
        self.Active = None;
        self.FirstTab = 0;
        self.Scroll = 0;
    }
    fn ExitPreview(&mut self) {
        self.Tabs = std::mem::take(&mut self.SavedTabs);
        self.Personal = self.BeforePreview.take();
        self.Pin = Pinned::Match;
        self.FirstTab = 0;
        self.Active = None;
        self.Match = Frame::State(self.SavedPhase);
        self.Examples = Saved::default();
        self.Confirmation = None;
        self.CheckShelf();
        self.Scroll = 0;
        self.LastEvent = 0;
        self.Filter.clear();
        self.Notice = None;
    }
    fn Show(&mut self, Id: Identity, Manual: bool, Select: bool, Event: Option<Combat>, Out: &mut Vec<Effect>) {
        let Existing = self.Tabs.iter().position(|T| T.Row.Identity() == Id);
        let mut Created = false;
        let Index = if let Some(I) = Existing {
            I
        } else {
            let Row = self
                .Match
                .Players
                .iter()
                .enumerate()
                .find(|(_, P)| P.Identity() == Id)
                .map(|(I, P)| (I, P.clone()));
            let Some((I, Row)) = Row.or_else(|| {
                if !Manual {
                    return None;
                }
                self.Library()
                    .Players
                    .iter()
                    .find(|P| P.Who == Id)
                    .map(|P| (0, P.Player()))
            }) else {
                return;
            };
            let Demo = self.Demo();
            let Data = if Demo {
                Profile::Ready(Arc::new(Stats::Example(I)), 0)
            } else {
                Profile::Manual
            };
            if self.Tabs.len() >= 100 {
                let Remove = usize::from(self.Active.as_ref() == Some(&self.Tabs[0].Row.Identity()));
                self.Tabs.remove(Remove);
            }
            self.Tabs.push(Tab {
                Row,
                Data,
                Mode: 0,
                Compare: false,
                Viewed: Manual,
                Event: None,
                Demo,
            });
            Created = true;
            self.Tabs.len() - 1
        };
        let T = &mut self.Tabs[Index];
        T.Viewed |= Manual;
        if Event.is_some() {
            T.Event = Event;
        }
        if Select {
            self.Active = Some(Id.clone());
            if self.Pin != Pinned::Team {
                self.Pin = Pinned::Match;
            }
            self.Scroll = 0;
            if Index < self.FirstTab {
                self.FirstTab = Index;
            }
        }
        if Manual || Created {
            if let Some(Mine) = self.Personal.as_ref().filter(|P| P.Row.Identity() == Id) {
                T.Share(Mine);
            }
            T.Load(Manual, Out);
        }
    }
    pub fn Input(&mut self, mut Frame: Frame) -> Vec<Effect> {
        let SettingsScroll = self.Menu.map(|_| self.Scroll);
        let mut Out = Vec::new();
        if self.Demo() {
            if Frame.State != Phase::Playing {
                self.SavedPhase = Frame.State;
                return Out;
            }
            self.ExitPreview();
            self.ClearBookmarks(&mut Out);
        }
        let Playing = self.Match.State == Phase::Playing;
        let New = Frame.State == Phase::Playing && (!Playing || Frame.Number != self.Match.Number);
        if Playing && (New || Frame.State != Phase::Playing) {
            self.SaveGame(Frame.State, &mut Out);
            if self.Settings.CloseTabs {
                self.CloseAll();
            }
            self.LastEvent = 0;
            self.Filter.clear();
            if !New {
                Out.push(Effect::ResetSearch);
            }
        }
        if New {
            self.Current = Current::Begin(Now());
            self.Scroll = 0;
            self.Notice = None;
            self.LastEvent = 0;
            self.Filter.clear();
            Out.push(Effect::ResetSearch);
            if self.Settings.OpenMatch {
                self.Active = None;
                self.Pin = Pinned::Match;
                self.FirstTab = 0;
            }
        }
        let Event = Frame.Event.take();
        self.Match = Frame;
        self.UpdateMe(New);
        if New {
            for T in self.Tabs.iter_mut().chain(&mut self.Personal) {
                if T.Data.CanRetry() {
                    T.Data = Profile::Manual;
                }
            }
        }
        for T in &mut self.Tabs {
            if New {
                T.Viewed = false;
                T.Compare = false;
                T.Event = None;
            }
            if let Some(P) = self
                .Match
                .Players
                .iter()
                .find(|P| P.Id == T.Row.Id && P.Name == T.Row.Name)
            {
                T.Row = P.clone();
            }
        }
        if let Some(E) = Event {
            self.Combat(E, &mut Out);
        }
        if let Some(Scroll) = SettingsScroll {
            self.Scroll = Scroll;
        }
        Out
    }

    fn Combat(&mut self, E: Combat, Out: &mut Vec<Effect>) {
        if E.Seq <= self.LastEvent {
            return;
        }
        self.LastEvent = E.Seq;
        if !self.Demo() {
            self.Current.Record(&E);
        }
        let C = self.Settings;
        if C.FinalOnly && !E.Final {
            return;
        }
        let Some(P) = self.Match.Players.iter().find(|P| !P.You && P.Name == E.Name).cloned() else {
            return;
        };
        let Open = if E.Death { C.OnDeath } else { C.OnKill };
        let Copy = if E.Death { C.CopyKiller } else { C.CopyVictim };
        let Demo = self.Demo();
        if Copy && !Demo {
            Out.push(Effect::Copy(P.Name.clone(), format!("Copied {}", P.Name)));
        }
        if Open != AutoTab::Off {
            if C.Popup && !Demo {
                Out.push(Effect::Popup(P.clone(), E.Death, E.Final));
            }
            self.Show(P.Identity(), false, Open == AutoTab::Selected, Some(E.clone()), Out);
        }
        if Open != AutoTab::Off || Copy || Demo {
            let Event = if E.Death { "Killed by" } else { "You killed" };
            let Tail = if Demo && Copy {
                " · Copy simulated"
            } else if E.Final {
                " · Final kill"
            } else {
                ""
            };
            self.Notice = Some(format!("{Event} {}{Tail}", P.Name));
        }
    }

    pub fn Cycle(&mut self, Back: bool) -> Vec<Effect> {
        if self.Menu.is_some() || self.Tabs.is_empty() {
            return vec![];
        }
        let N = self.Tabs.len() + 1;
        let Here = self
            .Tabs
            .iter()
            .position(|T| Some(T.Row.Identity()) == self.Active)
            .map_or(0, |I| I + 1);
        let Next = (Here + if Back { N - 1 } else { 1 }) % N;
        if Next == 0 {
            self.Act(Action::Home)
        } else {
            self.Act(Action::Select(self.Tabs[Next - 1].Row.Identity()))
        }
    }

    pub fn Act(&mut self, Command: Action) -> Vec<Effect> {
        let mut Out = vec![];
        self.Notice = None;
        if !matches!(Command, Action::Confirm | Action::Page(_)) {
            self.Confirmation = None;
        }
        match Command {
            Action::Home => {
                self.Active = None;
                self.Pin = Pinned::Match;
                self.Menu = None;
                self.Scroll = 0;
                self.FirstTab = 0;
            }
            Action::Me => self.OpenMe(&mut Out),
            Action::Team => {
                self.Active = None;
                self.Pin = Pinned::Team;
                self.Menu = None;
                self.Scroll = 0;
            }
            Action::TeamStats(Id) => {
                if self.TeamTarget(&Id) {
                    self.Show(Id, true, false, None, &mut Out);
                }
            }
            Action::CopyTeam => self.CopyTeam(&mut Out),
            Action::Remember(Id) => self.Remember(Id, &mut Out),
            Action::Settings(Page) => {
                self.Menu = Some(Page);
                self.Scroll = 0;
                if Page == Menu::Api && crate::STATS {
                    Out.push(Effect::Api(Request::Health));
                }
            }
            Action::Back => {
                if self.Menu == Some(Menu::Library) && matches!(self.Shelf, Section::Detail(_)) {
                    self.Shelf = Section::Games;
                    self.Scroll = self.GameScroll;
                } else {
                    self.Menu = None;
                    self.Scroll = 0;
                }
            }
            Action::Page(D) => self.Scroll = (self.Scroll + D).max(0),
            Action::Choice(K, I) => {
                if K == Choice::GameCache && self.Settings.Selected(K) != I {
                    if let Some(&Keep) = crate::Config::GAME_LIMITS.get(I) {
                        if Keep > 0 && self.Saved.Games.len() > Keep {
                            self.Confirmation = Some(Confirm::Reduce(I));
                            return Out;
                        }
                    }
                }
                if K.Enabled(self.Settings) && self.Settings.Selected(K) != I && self.Settings.Set(K, I) {
                    if K == Choice::Flags && !self.Settings.Flags {
                        for T in self.Profiles() {
                            T.Compare = false;
                        }
                    }
                    Out.push(Effect::Save(self.Settings));
                }
            }
            Action::Shelf(Next) => {
                if let Section::Detail(Id) = Next {
                    if self.Library().Game(Id).is_none() {
                        return Out;
                    }
                    self.GameScroll = self.Scroll;
                }
                self.Scroll = 0;
                self.Menu = Some(Menu::Library);
                self.Shelf = Next;
            }
            Action::CopyGame(Id) => {
                if let Some(G) = self.Library().Game(Id) {
                    Out.push(Effect::Copy(G.Copy(), "Copied game summary".into()));
                }
            }
            Action::SavePlayer(Id) => {
                if self.Menu.is_some() || (self.OnTeam() && !self.TeamTarget(&Id)) {
                    return Out;
                }
                let Row = match self.ActiveTab() {
                    Some(T) if T.Row.Identity() == Id => &T.Row,
                    Some(_) => return Out,
                    None => {
                        let Some(P) = self.Match.Players.iter().find(|P| P.Identity() == Id) else {
                            return Out;
                        };
                        // Quick save on the grid is additive. Only a labelled profile
                        // button or a confirmed deletion can remove a bookmark.
                        if self.Library().Has(&Id) {
                            self.Notice = Some(format!("{} is already saved", Id.Name));
                            return Out;
                        }
                        P
                    }
                };
                let Entry = Bookmark::FromPlayer(Row);
                let Saved = self.LibraryMut();
                if Saved.Has(&Id) {
                    Saved.Players.retain(|P| P.Who != Id);
                    self.Notice = Some(format!("Removed {} from saved players", Id.Name));
                } else {
                    if Saved.Players.len() >= BOOKMARK_LIMIT {
                        self.Notice = Some("Saved players full. Remove a player first.".into());
                        return Out;
                    }
                    Saved.Players.push(Entry);
                    Saved.Players.sort_by_cached_key(|P| P.Who.Name.to_ascii_lowercase());
                    self.ClearBookmarks(&mut Out);
                    self.Notice = Some(if self.Demo() {
                        format!("Saved {} in preview", Id.Name)
                    } else {
                        format!("Saved {}", Id.Name)
                    });
                    self.Shelf = Section::Players;
                }
                self.Store(&mut Out);
            }
            Action::SavedPlayer(Id) => {
                if self.Library().Has(&Id) {
                    self.Menu = None;
                    self.Show(Id, true, true, None, &mut Out);
                }
            }
            Action::Delete(Which) => {
                if self.Menu == Some(Menu::Library)
                    && matches!(Which, Confirm::Games | Confirm::Game(_) | Confirm::Player(_))
                {
                    self.Confirmation = Some(Which);
                }
            }
            Action::Open(Id) if self.OnTeam() && !self.TeamTarget(&Id) => {}
            Action::Open(Id) | Action::Select(Id) => {
                self.Show(Id, true, true, None, &mut Out);
            }
            Action::Load => {
                if self.OnMe() {
                    self.OpenMe(&mut Out);
                } else if let Some(Id) = self.Active.clone() {
                    self.Show(Id, true, true, None, &mut Out);
                }
            }
            Action::Retry(Id) => self.Retry(Id, &mut Out),
            Action::Close(Id) => self.Close(&Id),
            Action::CloseAll => self.CloseAll(),
            Action::ShiftTabs(D) => {
                self.FirstTab = self
                    .FirstTab
                    .saturating_add_signed(D as isize)
                    .min(self.Tabs.len().saturating_sub(1));
            }
            Action::CopyName(Id) => {
                if self.Match.Players.iter().any(|P| P.Identity() == Id)
                    || self.Tabs.iter().any(|T| T.Row.Identity() == Id)
                    || (self.OnMe() && self.Personal.as_ref().is_some_and(|T| T.Row.Identity() == Id))
                    || self.Library().Has(&Id)
                {
                    Out.push(Effect::Copy(Id.Name.clone(), format!("Copied {}", Id.Name)));
                }
            }
            Action::Mode(I) => {
                if let Some(T) = self.ActiveTabMut() {
                    if I < crate::Stats::MODES.len() {
                        T.Mode = I;
                    }
                }
            }
            Action::Compare => {
                let Settings = self.Settings;
                if let Some(T) = self.ActiveTabMut() {
                    if T.Review(Settings).is_some() {
                        T.Compare = !T.Compare;
                        T.Viewed = true;
                        self.Scroll = 0;
                    }
                }
            }
            Action::CopyStats | Action::CopyValue(_) | Action::TeamValue(..) => {
                let Target = if let Action::TeamValue(Id, _) = &Command {
                    if !self.TeamTarget(Id) {
                        return Out;
                    }
                    self.Tabs.iter().find(|T| {
                        T.Viewed
                            && T.Row.Identity() == *Id
                            && matches!(&T.Data, Profile::Ready(_, At) if T.Demo || Now().saturating_sub(*At)<TTL)
                    })
                } else {
                    self.ActiveTab()
                };
                let Some(T) = Target else { return Out };
                let Profile::Ready(Data, _) = &T.Data else { return Out };
                if let Action::CopyValue(I) | Action::TeamValue(_, I) = Command {
                    let Value = match I {
                        16 => Data.Level.map(crate::Stats::Number),
                        17 => Data.Coins.map(crate::Stats::Number),
                        _ => Data.Metrics(T.Mode).get(I).cloned().flatten(),
                    };
                    if let Some(V) = Value {
                        let Label = match I {
                            16 => "Level",
                            17 => "Coins",
                            _ => LABELS[I],
                        };
                        let Text = if self.Settings.ValueOnly {
                            V.replace(',', "")
                        } else {
                            format!("{} · {} · {Label} {V}", T.Row.Name, crate::Stats::MODES[T.Mode])
                        };
                        Out.push(Effect::Copy(Text, format!("Copied {Label}")));
                    }
                } else {
                    let Text = Data.Copy(&T.Row.Name, T.Mode, self.Settings.Format);
                    Out.push(Effect::Copy(Text, format!("Copied {}’s stats", T.Row.Name)));
                }
            }
            Action::Preview => {
                self.ClearBookmarks(&mut Out);
                if self.Demo() {
                    self.ExitPreview();
                } else if self.Match.State != Phase::Playing {
                    self.SavedPhase = self.Match.State;
                    self.SavedTabs = std::mem::take(&mut self.Tabs);
                    self.BeforePreview = self.Personal.take();
                    self.FirstTab = 0;
                    self.Match = Frame::Demo();
                    if self.OnTeam() {
                        for (I, P) in self.Match.Players.iter_mut().enumerate() {
                            P.Team = I / 4;
                        }
                    }
                    self.Examples = Saved::Example();
                    self.UpdateMe(true);
                    self.Shelf = Section::Games;
                    self.LastEvent = 0;
                    self.Filter.clear();
                    self.Active = None;
                    self.Scroll = 0;
                }
                Out.push(Effect::ResetSearch);
            }
            Action::Simulate(Death) if self.Demo() => {
                let Name = self.Match.Players[if Death { 0 } else { 5 }].Name.clone();
                let Victim = if Death { 2 } else { 5 };
                let Row = &mut self.Match.Players[Victim];
                Row.Eliminated = true;
                for T in self.Tabs.iter_mut().filter(|T| T.Row.Name == Row.Name) {
                    T.Row.Eliminated = true;
                }
                self.UpdateMe(false);
                self.Combat(
                    Combat {
                        Name,
                        Death,
                        Final: true,
                        Seq: self.LastEvent + 1,
                    },
                    &mut Out,
                );
            }
            Action::Simulate(_) => {}
            Action::ClearSearch => {
                self.Filter.clear();
                self.Scroll = 0;
                Out.push(Effect::ResetSearch);
            }
            Action::ClearBookmarks => {
                self.Scroll = 0;
                self.ClearBookmarks(&mut Out);
            }
            #[cfg(feature = "hosted")]
            Action::Transfer(Op) => {
                if let Some(Owner) = self.TransferOwner(Op) {
                    self.Confirmation = Some(Confirm::Transfer(Op, Owner));
                }
            }
            Action::Pair if crate::HOSTED && self.Menu == Some(Menu::Api) => {
                Out.push(Effect::Api(Request::Pair));
            }
            Action::SignOut if crate::HOSTED && self.Menu == Some(Menu::Api) => {
                Out.push(Effect::Api(Request::SignOut));
            }
            Action::Pair | Action::SignOut => {}
            Action::SaveKey if crate::DEVELOPMENT_API && self.Menu == Some(Menu::Api) && !self.SavingKey => {
                Out.push(Effect::ReadKey)
            }
            Action::SaveKey => {}
            Action::Forget => self.Confirmation = Some(Confirm::Forget),
            Action::ClearCache => self.Confirmation = Some(Confirm::Clear),
            Action::Cancel => self.Confirmation = None,
            Action::Confirm => {
                if let Some(Which) = self.Confirmation.take() {
                    match Which {
                        #[cfg(feature = "hosted")]
                        Confirm::Transfer(Op, Owner) => {
                            if self.TransferOwner(Op) == Some(Owner) {
                                self.Transferring = true;
                                let Data = (Op == Transfer::Upload).then(|| Box::new(self.Saved.clone()));
                                Out.push(Effect::Api(Request::Transfer(Op, Owner, Data)));
                            }
                        }
                        Confirm::Forget => {
                            self.SavingKey = true;
                            Out.push(Effect::Api(Request::Remove));
                        }
                        Confirm::Clear => Out.push(Effect::Api(Request::Clear)),
                        Confirm::Reduce(Index) => {
                            if self.Settings.Set(Choice::GameCache, Index) {
                                let Keep = self.Settings.GameCache;
                                self.LibraryMut().Games.truncate(Keep);
                                self.CheckShelf();
                                Out.push(Effect::Save(self.Settings));
                                self.Store(&mut Out);
                            }
                        }
                        Confirm::Games => {
                            self.LibraryMut().Games.clear();
                            self.Scroll = 0;
                            self.CheckShelf();
                            self.Store(&mut Out);
                        }
                        Confirm::Game(Id) => {
                            self.LibraryMut().Games.retain(|G| G.Id != Id);
                            self.CheckShelf();
                            self.Store(&mut Out);
                        }
                        Confirm::Player(Id) => {
                            self.LibraryMut().Players.retain(|P| P.Who != Id);
                            self.Store(&mut Out);
                        }
                    }
                }
            }
        }
        Out
    }

    #[cfg(feature = "hosted")]
    pub fn TransferOwner(&self, Op: Transfer) -> Option<[u8; 32]> {
        if self.Menu != Some(Menu::Api)
            || self.Transferring
            || self.Demo()
            || !self.Health.Library
            || !self.Health.Account.SignedIn()
            || (self.SavedUnreadable && Op != Transfer::Delete)
        {
            return None;
        }
        self.Health.Owner
    }

    pub fn Report(&mut self, R: ResponseUi) {
        match R {
            #[cfg(feature = "hosted")]
            ResponseUi::Archive(Owner, Reply) => {
                self.Transferring = false;
                if self.Health.Owner != Some(Owner) {
                    return;
                }
                self.Notice = Some(match Reply {
                    Archive::Deleted => "Online copy deleted.".into(),
                    Archive::Uploaded => "Account copy saved for 30 days.".into(),
                    Archive::Empty => "No account copy found.".into(),
                    Archive::Data(Data) if !self.SavedUnreadable && !self.Demo() => {
                        let (Players, Games) = self.Saved.Merge(*Data, self.Settings.GameCache);
                        format!("Added {Players} saved players and {Games} games.")
                    }
                    _ => "Could not update the account copy.".into(),
                });
            }
            ResponseUi::Health(H) => {
                #[cfg(feature = "hosted")]
                if self.Health.Owner != H.Owner {
                    self.Transferring = false;
                    self.Confirmation = None;
                }

                if crate::HOSTED && H.Account != self.Health.Account {
                    for T in self.Profiles().filter(|T| !T.Demo) {
                        T.Data = Profile::Manual;
                        T.Compare = false;
                    }
                }
                self.Health = H;
            }
            ResponseUi::Profile(Who, Data) => {
                for T in self.Profiles().filter(|T| T.Row.Identity() == Who && !T.Demo) {
                    if (matches!(Data, Profile::Manual) && !matches!(T.Data, Profile::Manual))
                        || (matches!(Data, Profile::Unavailable) && !matches!(T.Data, Profile::Loading))
                    {
                        continue;
                    }
                    T.Data = Data.clone();
                }
            }
            ResponseUi::Key(Succeeded) => {
                self.SavingKey = false;
                self.Notice = Some(
                    if Succeeded {
                        "API key settings updated."
                    } else {
                        "Could not update the saved key."
                    }
                    .into(),
                );
                if Succeeded {
                    for T in self.Profiles() {
                        if matches!(T.Data, Profile::Missing | Profile::Rejected) {
                            T.Data = Profile::Manual;
                            T.Compare = false;
                        }
                    }
                }
            }
            ResponseUi::Cleared(Succeeded) => {
                if Succeeded {
                    for T in self.Profiles() {
                        if !T.Demo {
                            T.Data = Profile::Manual;
                            T.Compare = false;
                        }
                    }
                }
                self.Notice = Some(
                    if Succeeded {
                        "Cached profiles cleared."
                    } else {
                        "Could not clear the cache."
                    }
                    .into(),
                );
            }
            ResponseUi::CacheError => self.Notice = Some("Could not save the local cache.".into()),
        }
    }
    pub fn NeedsKey(&self) -> bool {
        (crate::HOSTED && !self.Health.Account.SignedIn())
            || crate::DEVELOPMENT_API
                && matches!(
                    self.Health.State,
                    KeyState::Missing | KeyState::Rejected | KeyState::Unreadable
                )
    }
}

#[cfg(test)]
mod Tests {
    use super::*;
    fn Live() -> Frame {
        let mut F = Frame::Demo();
        F.State = Phase::Playing;
        F.Number = 7;
        for (I, P) in F.Players.iter_mut().enumerate() {
            P.Id = format!("{:032x}", I + 1);
        }
        F
    }
    fn Event(Death: bool, Final: bool) -> Frame {
        let mut F = Live();
        F.Event = Some(Combat {
            Death,
            Final,
            Name: "HoneyOrbit".into(),
            Seq: 1,
        });
        F
    }
    #[test]
    fn TeamOnlyUsesMyLiveTeamEvenWithHiddenSelfAndAFilledFilter() {
        let mut B = Board::New(Config {
            ShowSelf: false,
            OpenMatch: false,
            ..Config::default()
        });
        assert!(B.Act(Action::Team).is_empty() && B.OnTeam());
        assert!(B.Act(Action::CopyTeam).is_empty());
        let mut F = Live();
        let SelfId = F.Players[2].Identity();
        let Mate = F.Players[3].Identity();
        let Enemy = F.Players[0].Identity();
        B.Saved.Me = Some(Bookmark::FromPlayer(&F.Players[0]));
        B.RestoreMe();
        assert!(B.Teammates().is_empty());
        let mut Unknown = F.clone();
        Unknown.Players[2].Team = 8;
        Unknown.Players[3].Team = 8;
        B.Input(Unknown);
        assert!(B.Teammates().is_empty() && B.MyTeam().is_none());
        let mut NoSelf = F.clone();
        NoSelf.Players.retain(|P| !P.You);
        B.Input(NoSelf);
        assert!(B.Teammates().is_empty());
        F.Players.reverse();
        assert!(B.Input(F.clone()).is_empty());
        B.Filter = "red".into();
        assert!(B.Visible().iter().all(|P| P.Team == 0));
        assert_eq!(B.Teammates().len(), 1);
        assert_eq!(B.Teammates()[0].Identity(), Mate);
        assert!(B.OnTeam() && B.Tabs.is_empty());
        assert!(matches!(B.Act(Action::CopyTeam).as_slice(),[Effect::Copy(S,_)] if *S==Mate.Name));
        for Wrong in [Enemy, SelfId] {
            assert!(B.Act(Action::TeamStats(Wrong.clone())).is_empty());
            assert!(B.Act(Action::Open(Wrong.clone())).is_empty());
            assert!(B.Act(Action::SavePlayer(Wrong)).is_empty());
        }
        assert!(B.Saved.Players.is_empty() && B.Tabs.is_empty());
        assert!(
            matches!(B.Act(Action::TeamStats(Mate.clone())).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id==&Mate)
        );
        assert!(B.OnTeam() && B.Tabs.len() == 1 && B.Act(Action::TeamStats(Mate.clone())).is_empty());
        B.Report(ResponseUi::Profile(
            Mate.clone(),
            Profile::Ready(Arc::new(Stats::Example(0)), Now()),
        ));
        assert_eq!(B.FlagMode(B.Teammates()[0]), Some("Overall"));
        B.Settings.ValueOnly = false;
        assert!(
            matches!(B.Act(Action::TeamValue(Mate.clone(),0)).as_slice(),[Effect::Copy(S,_)] if S.contains(&Mate.Name) && S.ends_with("Final K/D 11.34") && !S.contains("Unusual"))
        );
        B.Settings.ValueOnly = true;
        assert!(matches!(B.Act(Action::TeamValue(Mate.clone(),16)).as_slice(),[Effect::Copy(S,_)] if S=="327"));
        assert!(B.Act(Action::Open(Mate.clone())).is_empty());
        assert!(!B.OnTeam() && B.ActiveTab().unwrap().Row.Identity() == Mate && B.Pin == Pinned::Team);
        assert!(B.Act(Action::Team).is_empty() && B.OnTeam());
        B.Input(Frame::State(Phase::Ended));
        assert!(B.Teammates().is_empty() && B.Tabs.is_empty());
        assert!(B.Act(Action::TeamStats(Mate.clone())).is_empty());
        assert!(B.Act(Action::TeamValue(Mate, 0)).is_empty());
        assert!(B.Saved.Players.is_empty() && B.Saved.Games.is_empty());
    }
    #[test]
    fn TeamFollowsFinalsReconnectsRosterChangesAndRequeues() {
        let mut B = Board::New(Config {
            CloseTabs: false,
            ShowDeparted: true,
            FinalsLast: true,
            OpenMatch: false,
            ..Config::default()
        });
        let mut F = Live();
        for (I, P) in F.Players.iter_mut().enumerate() {
            P.Team = I / 4;
        }
        B.Input(F.clone());
        B.Act(Action::Team);
        assert_eq!(B.Teammates().len(), 3);
        let Former = F.Players[0].Identity();
        F.Players[0].Eliminated = true;
        F.Players[0].Present = false;
        F.Players[1].Present = false;
        F.Players[2].Eliminated = true;
        assert!(B.Input(F.clone()).is_empty());
        assert!(B.Teammates().last().unwrap().Eliminated);
        B.Settings.ShowDeparted = false;
        assert_eq!(B.Teammates().len(), 2);
        F.Players[1].Present = true;
        F.Players[3].Team = 4;
        B.Input(F.clone());
        assert_eq!(
            B.Teammates().iter().map(|P| P.Name.as_str()).collect::<Vec<_>>(),
            ["EchoStack", "CinderFox"]
        );
        assert!(matches!(B.Act(Action::CopyTeam).as_slice(),[Effect::Copy(S,_)] if S=="EchoStack, CinderFox"));
        F.Number += 1;
        F.Players[2].Team = 3;
        assert!(B.Input(F).iter().all(|E| !matches!(E, Effect::Api(_))));
        assert!(B.OnTeam() && B.Teammates().iter().all(|P| P.Team == 3 && !P.You));
        assert!(B.Act(Action::TeamStats(Former)).is_empty());
        B.Input(Frame::State(Phase::Offline));
        assert!(B.Teammates().is_empty() && B.Act(Action::CopyTeam).is_empty());
    }
    #[test]
    fn MyPageUsesOnlyMyOwnRowAndNeverPolls() {
        let mut B = Board::New(Config {
            ShowSelf: false,
            OpenMatch: false,
            ..Config::default()
        });
        assert!(B.Act(Action::Me).is_empty() && B.OnMe() && B.ActiveTab().is_none());
        assert!(B.Input(Frame::State(Phase::Waiting)).is_empty());
        let F = Live();
        let Who = F.Players[2].Identity();
        assert!(B.Input(F).iter().all(|E| !matches!(E, Effect::Api(_))));
        assert!(B.OnMe() && B.Visible().iter().all(|P| !P.You));
        assert_eq!(B.ActiveTab().unwrap().Row.Identity(), Who);
        assert!(matches!(B.Act(Action::Load).as_slice(), [Effect::Api(Request::Lookup(Id))] if *Id==Who));
        assert!(B.Act(Action::Me).is_empty() && B.Tabs.is_empty());
        B.Report(ResponseUi::Profile(
            Who.clone(),
            Profile::Ready(Arc::new(Stats::Example(2)), Now()),
        ));
        B.Act(Action::Mode(2));
        assert!(
            matches!(B.Act(Action::CopyStats).as_slice(), [Effect::Copy(S,_)] if S.contains(&Who.Name) && S.contains("Doubles"))
        );
        assert!(matches!(B.Act(Action::CopyName(Who.clone())).as_slice(), [Effect::Copy(S,_)] if *S==Who.Name));
        assert!(matches!(B.Act(Action::CopyValue(5)).as_slice(), [Effect::Copy(..)]));
        B.Act(Action::Compare);
        assert!(B.Comparing());
        B.Act(Action::Compare);
        let mut F = Live();
        F.Players.reverse();
        F.Players.iter_mut().find(|P| P.You).unwrap().Eliminated = true;
        assert!(B.Input(F).is_empty());
        assert!(B.ActiveTab().unwrap().Row.Eliminated && B.Saved.Me.is_none());
        B.Input(Frame::State(Phase::Ended));
        assert!(B.OnMe() && !B.ActiveTab().unwrap().Row.Eliminated);
        assert_eq!(B.ActiveTab().unwrap().Row.Side(), "");
        assert!(B.Act(Action::Me).is_empty() && B.ActiveTab().unwrap().Mode == 2);
        B.Report(ResponseUi::Cleared(true));
        assert!(matches!(B.ActiveTab().unwrap().Data, Profile::Manual));
        B.Act(Action::Home);
        assert!(!B.OnMe() && B.ActiveTab().is_none());
    }
    #[test]
    fn OpeningMeAndMyOwnTileSharesAnInFlightLookup() {
        let mut B = Board::New(Config::default());
        B.Input(Live());
        let Who = B.Match.Players[2].Identity();
        assert!(matches!(
            B.Act(Action::Me).as_slice(),
            [Effect::Api(Request::Lookup(_))]
        ));
        assert!(B.Act(Action::Open(Who.clone())).is_empty());
        assert!(!B.OnMe() && matches!(B.ActiveTab().unwrap().Data, Profile::Loading));
        assert!(B.Act(Action::Me).is_empty());
        B.Report(ResponseUi::Profile(
            Who.clone(),
            Profile::Ready(Arc::new(Stats::Example(2)), Now()),
        ));
        assert!(B.Act(Action::Open(Who.clone())).is_empty());
        assert!(matches!(B.ActiveTab().unwrap().Data, Profile::Ready(..)));
        B.Report(ResponseUi::Cleared(true));
        assert!(matches!(
            B.Act(Action::Load).as_slice(),
            [Effect::Api(Request::Lookup(_))]
        ));
        assert!(B.Act(Action::Me).is_empty());
        B.Report(ResponseUi::Profile(
            Who,
            Profile::Ready(Arc::new(Stats::Example(2)), Now() - TTL),
        ));
        assert!(matches!(
            B.Act(Action::Me).as_slice(),
            [Effect::Api(Request::Lookup(_))]
        ));
        assert!(B.Act(Action::Me).is_empty());
    }
    #[test]
    fn RememberingIsOptionalSeparateAndDoesNotFollowASecondAccount() {
        let mut B = Board::New(Config::default());
        B.Input(Live());
        let Who = B.Match.Players[2].Identity();
        B.Act(Action::Me);
        assert!(B.Act(Action::Remember(B.Match.Players[3].Identity())).is_empty());
        assert!(matches!(
            B.Act(Action::Remember(Who.clone())).as_slice(),
            [Effect::Store(_)]
        ));
        assert!(B.Remembered(&Who) && B.Saved.Players.is_empty());
        let mut Relaunch = Board::New(Config::default());
        Relaunch.Saved = B.Saved.clone();
        Relaunch.RestoreMe();
        assert!(Relaunch.Tabs.is_empty());
        assert!(matches!(Relaunch.Act(Action::Me).as_slice(),[Effect::Api(Request::Lookup(Id))] if *Id==Who));
        assert_eq!(Relaunch.ActiveTab().unwrap().Row.Side(), "");
        assert!(Relaunch.ActiveTab().unwrap().Row.You);
        assert!(matches!(
            Relaunch.Act(Action::Preview).as_slice(),
            [Effect::ResetSearch]
        ));
        let Demo = Relaunch.ActiveTab().unwrap().Row.Identity();
        assert!(Relaunch.Act(Action::Remember(Demo)).is_empty());
        assert!(Relaunch.Saved == B.Saved);
        Relaunch.Act(Action::Preview);
        assert!(Relaunch.Remembered(&Who));
        Relaunch.Act(Action::Me);
        Relaunch.Act(Action::Remember(Who.clone()));
        assert!(Relaunch.Saved.Me.is_none());
        let mut Changed = Live();
        Changed.Players[2].You = false;
        Changed.Players[5].You = true;
        let Other = Changed.Players[5].Identity();
        assert!(B.Input(Changed).iter().all(|E| !matches!(E, Effect::Api(_))));
        B.Report(ResponseUi::Profile(
            Who.clone(),
            Profile::Ready(Arc::new(Stats::Example(2)), Now()),
        ));
        assert!(B.Remembered(&Who) && !B.Remembered(&Other));
        assert!(matches!(B.Act(Action::Me).as_slice(),[Effect::Api(Request::Lookup(Id))] if *Id==Other));
        assert!(!B.ActiveTab().unwrap().Compare && B.ActiveTab().unwrap().Mode == 0);
    }
    #[test]
    fn MeUsesLocalCountersWithTheOlderCompanionAndNoKey() {
        let mut B = Board::New(Config {
            OnDeath: AutoTab::Off,
            OnKill: AutoTab::Off,
            ..Config::default()
        });
        let Old=br#"{"State":"Playing","Match":17,"Players":[{"Name":"Meadow","Id":"","Team":"Red","Head":"","Present":true,"You":true,"Eliminated":false},{"Name":"North","Id":"","Team":"White","Head":"","Present":true,"You":false,"Eliminated":false}],"Event":{"Kind":"Kill","Name":"North","Final":true,"Seq":1}}"#;
        let F = Frame::Parse(Old).unwrap();
        assert!(B.Input(F.clone()).iter().all(|E| !matches!(E, Effect::Api(_))));
        assert!(B.Act(Action::Me).is_empty());
        assert!(matches!(B.ActiveTab().unwrap().Data, Profile::Unavailable));
        B.Input(F.clone());
        assert_eq!(B.MyTotals(), Some((0, 1, 0, None)));
        let mut New = F;
        New.Info.Kills = Some(6);
        New.Info.Finals = Some(4);
        New.Info.Beds = Some(1);
        New.Event = Some(Combat {
            Seq: 2,
            Death: true,
            Final: false,
            Name: "North".into(),
        });
        assert!(B.Input(New).iter().all(|E| !matches!(E, Effect::Api(_))));
        assert_eq!(B.MyTotals(), Some((6, 4, 1, Some(1))));
        B.Input(Frame::State(Phase::Idle));
        assert_eq!(B.MyTotals(), None);
        assert_eq!(B.Saved, Saved::default());
    }
    #[test]
    fn OneSummaryPerGameIncludingDirectRequeueAndExit() {
        let mut B = Board::New(Config {
            FinalOnly: true,
            ..Config::default()
        });
        B.Input(Live());
        B.Input(Frame::State(Phase::Ended));
        assert!(B.Saved.Games.is_empty());
        B.Act(Action::Choice(Choice::GameCache, 1));
        let mut First = Event(false, false);
        First.Info.MapName = "Lighthouse".into();
        First.Info.Mode = "Doubles".into();
        First.Info.Beds = Some(1);
        B.Input(First.clone());
        B.Input(First.clone());
        First.Event = Some(Combat {
            Seq: 2,
            Name: "HoneyOrbit".into(),
            Death: true,
            Final: false,
        });
        B.Input(First);
        let mut Next = Live();
        Next.Number = 8;
        let Changes = B.Input(Next.clone());
        assert!(Changes.iter().any(|E| matches!(E, Effect::Store(_))));
        let Game = &B.Saved.Games[0];
        assert_eq!((Game.Kills, Game.Deaths, Game.Beds), (1, 1, Some(1)));
        assert_eq!(Game.Label(), "Lighthouse · Doubles");
        assert_eq!(Game.End, crate::Saved::End::Left);
        Next.Players[0].Eliminated = true;
        Next.Players[0].Present = false;
        Next.Players[1].Present = false;
        B.Input(Next);
        B.Input(Frame::State(Phase::Ended));
        B.Input(Frame::State(Phase::Ended));
        B.Input(Frame::State(Phase::Offline));
        assert_eq!(B.Saved.Games.len(), 2);
        let Last = &B.Saved.Games[0];
        assert_eq!(
            (Last.Total(), Last.Eliminations(), Last.Kills, Last.Deaths),
            (16, 1, 0, 0)
        );
        assert_eq!((Last.Teams[0].Out, Last.Teams[0].Left), (1, 1));
        assert_eq!(Last.End, crate::Saved::End::Finished);
        B.Input(Live());
        assert!(B.BeforeClose().iter().any(|E| matches!(E, Effect::Store(_))));
        assert!(B.BeforeClose().is_empty());
        assert_eq!(B.Saved.Games.len(), 3);
        assert_eq!(B.Saved.Games[0].End, crate::Saved::End::Interrupted);
        B.Input(Frame {
            Number: 11,
            State: Phase::Playing,
            ..Frame::default()
        });
        B.Input(Frame::State(Phase::Ended));
        assert_eq!(B.Saved.Games.len(), 3);
    }
    #[test]
    fn GridBookmarkNeedsNoLookupOrOpenTabAndRepeatsAreHarmless() {
        let mut B = Board::New(Config::default());
        B.Input(Live());
        let Who = B.Match.Players[1].Identity();
        assert!(matches!(
            B.Act(Action::SavePlayer(Who.clone())).as_slice(),
            [Effect::Store(_)]
        ));
        assert!(B.Act(Action::SavePlayer(Who.clone())).is_empty());
        assert!(B.Saved.Has(&Who) && B.Tabs.is_empty() && B.Active.is_none());
        B.Input(Frame::State(Phase::Ended));
        assert!(B.Act(Action::SavePlayer(Who.clone())).is_empty());
        assert!(B.Saved.Has(&Who) && B.Saved.Games.is_empty());
    }
    #[test]
    fn SavedProfilesAreManualSeparateAndReopenWithoutAMatch() {
        let mut B = Board::New(Config {
            GameCache: 10,
            ..Config::default()
        });
        B.Input(Live());
        let Who = B.Match.Players[3].Identity();
        B.Act(Action::Open(Who.clone()));
        let Out = B.Act(Action::SavePlayer(Who.clone()));
        assert!(matches!(Out.as_slice(), [Effect::Store(_)]));
        B.Input(Frame::State(Phase::Ended));
        assert!(B.Tabs.is_empty() && B.Saved.Players.len() == 1 && B.Saved.Games.len() == 1);
        B.Report(ResponseUi::Cleared(true));
        assert!(B.Act(Action::Shelf(Section::Players)).is_empty());
        assert!(matches!(&B.Act(Action::CopyName(Who.clone()))[0],Effect::Copy(S,_) if S==&Who.Name));
        let Open = B.Act(Action::SavedPlayer(Who.clone()));
        assert!(matches!(Open.as_slice(),[Effect::Api(Request::Lookup(Id))] if Id==&Who));
        assert!(B.Active.as_ref() == Some(&Who) && B.Menu.is_none());
        assert_eq!(B.ActiveTab().unwrap().Row.Side(), "");
        B.Act(Action::Shelf(Section::Games));
        let Id = B.Saved.Games[0].Id;
        assert!(matches!(B.Act(Action::CopyGame(Id)).as_slice(),[Effect::Copy(S,_)] if !S.contains(&Who.Name)));
        B.Act(Action::Delete(Confirm::Games));
        B.Act(Action::Cancel);
        assert!(B.Act(Action::Confirm).is_empty() && B.Saved.Games.len() == 1);
        B.Act(Action::Delete(Confirm::Games));
        assert!(matches!(B.Act(Action::Confirm).as_slice(), [Effect::Store(_)]));
        assert!(B.Saved.Games.is_empty() && B.Saved.Has(&Who));
        B.Act(Action::Shelf(Section::Players));
        B.Act(Action::Delete(Confirm::Player(Who.clone())));
        B.Act(Action::Confirm);
        assert!(!B.Saved.Has(&Who) && B.Act(Action::SavedPlayer(Who)).is_empty());
    }
    #[test]
    fn CacheLimitAndPreviewIsolation() {
        let mut B = Board::New(Config {
            GameCache: 10,
            ..Config::default()
        });
        for _ in 0..14 {
            B.Input(Live());
            B.Input(Frame::State(Phase::Ended));
        }
        assert_eq!(B.Saved.Games.len(), 10);
        let Real = B.Saved.clone();
        B.Act(Action::Preview);
        let Who = B.Match.Players[1].Identity();
        B.Act(Action::Open(Who.clone()));
        assert!(B.Act(Action::SavePlayer(Who)).is_empty());
        assert_eq!(B.Library().Players.len(), 1);
        assert!(B.Act(Action::Choice(Choice::GameCache, 1)).is_empty());
        assert_eq!(B.Confirmation, Some(Confirm::Reduce(1)));
        B.Act(Action::Confirm);
        B.Act(Action::Shelf(Section::Games));
        B.Act(Action::Delete(Confirm::Games));
        assert!(B.Act(Action::Confirm).is_empty());
        assert!(B.Library().Games.is_empty());
        B.Act(Action::Back);
        B.Act(Action::Preview);
        assert_eq!(B.Saved, Real);
        B.Input(Live());
        B.Input(Frame::State(Phase::Ended));
        assert_eq!(B.Saved.Games.len(), 5);
        let Before = B.Saved.clone();
        B.Act(Action::Choice(Choice::GameCache, 0));
        B.Input(Live());
        B.Input(Frame::State(Phase::Ended));
        assert_eq!(B.Saved, Before);
    }
    #[test]
    fn ReducingLimitsIsExplicitAndBookmarksNeverFollowLiveRosterChanges() {
        let mut B = Board::New(Config {
            GameCache: 10,
            ..Config::default()
        });
        for _ in 0..9 {
            B.Input(Live());
            B.Input(Frame::State(Phase::Ended));
        }
        B.Act(Action::Shelf(Section::Games));
        let Before = B.Library().Games.clone();
        B.Act(Action::Choice(Choice::GameCache, 1));
        B.Act(Action::Cancel);
        assert_eq!(B.Settings.GameCache, 10);
        assert_eq!(B.Library().Games, Before);
        B.Act(Action::Choice(Choice::GameCache, 1));
        assert!(matches!(
            B.Act(Action::Confirm).as_slice(),
            [Effect::Save(_), Effect::Store(_)]
        ));
        assert_eq!(B.Library().Games, Before[..5]);
        B.Act(Action::Back);
        B.Input(Live());
        let Who = B.Match.Players[1].Identity();
        B.Act(Action::Open(Who.clone()));
        B.Act(Action::SavePlayer(Who.clone()));
        let Before = B.Saved.Players.clone();
        let mut Late = Live();
        Late.Players[1].Head = Some([0xff1122; 64]);
        Late.Players[1].Eliminated = true;
        assert!(B.Input(Late).is_empty());
        assert_eq!(B.Saved.Players, Before);
        assert!(matches!(B.Act(Action::SavePlayer(Who)).as_slice(), [Effect::Store(_)]));
        assert!(B.Saved.Players.is_empty());
    }
    #[test]
    fn FinalsStayBelowTheRestInAllSortsWithoutCombatSideEffects() {
        let mut B = Board::New(Config {
            OnKill: AutoTab::Selected,
            OnDeath: AutoTab::Selected,
            Popup: true,
            CopyVictim: true,
            CopyKiller: true,
            ..Config::default()
        });
        B.Input(Live());
        let Who = B.Match.Players[0].Identity();
        B.Act(Action::Open(Who.clone()));
        let mut Frame = Live();
        Frame.Players[1].Present = false;
        Frame.Players[0].Present = false;
        Frame.Players[0].Eliminated = true;
        Frame.Players[2].Eliminated = true;
        Frame.Players[12].Eliminated = true;
        assert!(B.Input(Frame).is_empty());
        assert!(B.ActiveTab().unwrap().Row.Eliminated);
        assert_eq!(B.Active.as_ref(), Some(&Who));
        assert_eq!(B.Tabs.len(), 1);
        for Order in 0..=2 {
            B.Settings.Order = Order;
            B.Settings.FinalsLast = false;
            let Ordered = |Final| {
                B.Visible()
                    .iter()
                    .filter(|P| P.Eliminated == Final)
                    .map(|P| P.Identity())
                    .collect::<Vec<_>>()
            };
            let Expected = [Ordered(false), Ordered(true)].concat();
            B.Settings.FinalsLast = true;
            assert_eq!(B.Visible().iter().map(|P| P.Identity()).collect::<Vec<_>>(), Expected);
            assert!(B.Visible()[13..].iter().all(|P| P.Eliminated));
        }
        B.Filter = "red".into();
        assert_eq!(B.Visible()[0].Name, "EchoStack");
        assert_eq!(B.Visible()[1].Name, "CinderFox");
        B.Settings.ShowDeparted = false;
        assert_eq!(B.Visible().len(), 1);
        assert!(B.Visible()[0].Eliminated);
        B.Settings.FinalsLast = false;
        B.Settings.ShowDeparted = true;
        assert_eq!(B.Visible()[0].Name, "CinderFox");
        B.Input(Frame { Number: 8, ..Live() });
        assert!(B.Visible().iter().all(|P| !P.Eliminated));
    }
    #[test]
    fn FlagsAreLocalToOpenedCurrentProfilesAndNeverInCopies() {
        let mut B = Board::New(Config {
            OnKill: AutoTab::Background,
            CloseTabs: false,
            ..Config::default()
        });
        let Out = B.Input(Event(false, true));
        assert!(Out
            .iter()
            .all(|E| matches!(E, Effect::ResetSearch | Effect::Api(Request::Cached(_)))));
        let P = B.Tabs[0].Row.clone();
        let Load =
            |Age| ResponseUi::Profile(P.Identity(), Profile::Ready(Arc::new(Stats::Example(0)), Now() - Age));
        B.Report(Load(0));
        assert!(B.FlagMode(&P).is_none());
        assert!(B.Act(Action::Open(P.Identity())).is_empty());
        assert_eq!(B.FlagMode(&P), Some("Overall"));
        assert!(B.NextExpiry(Now()).is_some());
        assert_eq!(B.NextExpiry(Now() + TTL), None);
        assert!(B.Act(Action::Compare).is_empty() && B.ActiveTab().unwrap().Compare);
        assert!(B.Act(Action::Mode(2)).is_empty());
        assert_eq!(B.FlagMode(&P), Some("Doubles"));
        assert!(
            matches!(&B.Act(Action::CopyStats)[0], Effect::Copy(S,_) if !S.contains("Unusual") && S.contains("Doubles"))
        );
        B.Act(Action::Choice(Choice::GridFlags, 0));
        assert!(B.FlagMode(&P).is_none() && B.ActiveTab().unwrap().Compare);
        B.Act(Action::Choice(Choice::Flags, 0));
        assert!(!B.ActiveTab().unwrap().Compare && B.ActiveTab().unwrap().Review(B.Settings).is_none());
        assert!(B.Act(Action::Choice(Choice::GridFlags, 1)).is_empty());
        B.Act(Action::Choice(Choice::Flags, 1));
        B.Act(Action::Choice(Choice::GridFlags, 1));
        B.Report(Load(TTL));
        assert_eq!(B.NextExpiry(Now()), None);
        assert!(B.FlagMode(&P).is_none());
        B.Report(Load(0));
        assert!(B.FlagMode(&P).is_some());
        B.Input(Frame { Number: 8, ..Live() });
        assert!(!B.Tabs.is_empty() && B.FlagMode(&P).is_none());
        B.Act(Action::Select(P.Identity()));
        assert!(B.FlagMode(&P).is_some());
        B.Act(Action::Close(P.Identity()));
        assert!(B.FlagMode(&P).is_none());
    }
    #[test]
    fn RetryStaysOnTheSelectedProfileAndRecoversInPlace() {
        let mut B = Board::New(Config {
            CloseTabs: false,
            ..Config::default()
        });
        B.Input(Live());
        let Who = B.Match.Players[0].Identity();
        let Other = B.Match.Players[1].Identity();
        let Retry = Action::Retry(Who.clone());
        let Miss = || ResponseUi::Profile(Who.clone(), Profile::Unavailable);
        assert!(
            matches!(B.Act(Action::Open(Who.clone())).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id == &Who)
        );
        assert!(B.Act(Retry.clone()).is_empty());
        B.Report(Miss());
        B.Report(Miss());
        B.Report(ResponseUi::Profile(Who.clone(), Profile::Manual));
        B.Act(Action::Open(Other.clone()));
        B.Report(ResponseUi::Profile(Other.clone(), Profile::Unavailable));
        assert!(B.Act(Retry.clone()).is_empty());
        assert!(B.Act(Action::Select(Who.clone())).is_empty());
        assert!(matches!(B.Act(Retry.clone()).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id == &Who));
        assert!(B.Act(Retry.clone()).is_empty());
        B.Report(Miss());
        assert!(B.ActiveTab().unwrap().Data.CanRetry());
        assert!(B.Act(Action::CopyStats).is_empty());
        assert!(matches!(B.Act(Action::CopyName(Who.clone())).as_slice(),[Effect::Copy(S,_)] if S == &Who.Name));
        assert!(B.Act(Action::Select(Other.clone())).is_empty());
        B.Act(Action::Select(Who.clone()));
        assert!(matches!(
            B.Act(Retry.clone()).as_slice(),
            [Effect::Api(Request::Lookup(_))]
        ));
        B.Report(ResponseUi::Profile(
            Who.clone(),
            Profile::Ready(Arc::new(Stats::Example(1)), Now()),
        ));
        assert!(B.Act(Retry).is_empty());
        assert!(matches!(B.Act(Action::CopyStats).as_slice(), [Effect::Copy(..)]));
        B.Act(Action::Select(Other.clone()));
        B.Act(Action::Retry(Other.clone()));
        B.Report(ResponseUi::Profile(Other, Profile::Unavailable));
        assert!(B.ActiveTab().unwrap().Data.CanRetry());
        B.Input(Frame { Number: 8, ..Live() });
        assert!(B.Tabs.iter().all(|T| !T.Data.CanRetry()));
    }
    #[test]
    fn RetryOnTeamAndMeUsesOnlyTheSelectedPlayer() {
        let mut B = Board::New(Config::default());
        B.Input(Live());
        let Who = B.Match.Players[2].Identity();
        let Mate = B.Match.Players[3].Identity();
        B.Act(Action::Me);
        B.Report(ResponseUi::Profile(Who.clone(), Profile::Unavailable));
        assert!(B.Act(Action::Open(Who.clone())).is_empty());
        B.Act(Action::Team);
        B.Act(Action::TeamStats(Mate.clone()));
        B.Report(ResponseUi::Profile(Mate.clone(), Profile::Unavailable));
        assert!(B.Act(Action::Retry(Who.clone())).is_empty());
        assert!(
            matches!(B.Act(Action::Retry(Mate.clone())).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id==&Mate)
        );
        B.Report(ResponseUi::Profile(Mate.clone(), Profile::Unavailable));
        assert!(B.OnTeam() && B.ViewedProfile(B.Teammates()[0]).unwrap().Data.CanRetry());
        assert!(B.Act(Action::Open(Mate.clone())).is_empty());
        assert!(B.ActiveTab().unwrap().Data.CanRetry());
        B.Act(Action::Me);
        assert!(
            matches!(B.Act(Action::Retry(Who.clone())).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id==&Who)
        );
        assert!(B.Act(Action::Open(Who.clone())).is_empty());
        B.Report(ResponseUi::Profile(Who.clone(), Profile::Unavailable));
        assert!(matches!(B.Personal.as_ref().unwrap().Data, Profile::Unavailable));
        B.Act(Action::Team);
        let mut Changed = Live();
        Changed.Players[3].Team = 0;
        B.Input(Changed);
        assert!(B.Act(Action::Retry(Mate)).is_empty());
        B.Report(ResponseUi::Cleared(true));
        assert!(B.Profiles().all(|T| matches!(T.Data, Profile::Manual)));
    }
    #[test]
    fn RetryRespectsCooldownsAndKeyFailures() {
        let mut B = Board::New(Config {
            OnDeath: AutoTab::Selected,
            ..Config::default()
        });
        let Out = B.Input(Event(true, false));
        assert!(Out.iter().any(|E| matches!(E, Effect::Api(Request::Cached(_)))));
        let Who = B.Active.clone().unwrap();
        B.Report(ResponseUi::Profile(Who.clone(), Profile::Manual));
        B.Report(ResponseUi::Profile(Who.clone(), Profile::Unavailable));
        B.Act(Action::Load);
        for P in [
            Profile::Offline,
            Profile::Offline,
            Profile::Error,
            Profile::Storage,
            Profile::NoStats,
            Profile::NoStats,
        ] {
            B.Report(ResponseUi::Profile(Who.clone(), P));
            assert!(matches!(
                B.Act(Action::Retry(Who.clone())).as_slice(),
                [Effect::Api(Request::Lookup(_))]
            ));
        }
        for P in [Profile::Limited(Now() + 60), Profile::Rejected, Profile::Missing] {
            B.Report(ResponseUi::Profile(Who.clone(), P));
            assert!(B.Act(Action::Retry(Who.clone())).is_empty());
        }
    }
    #[test]
    fn MissingIdRechecksTheVisibleRosterOnly() {
        let mut B = Board::New(Config::default());
        let mut F = Live();
        let Public = F.Players[0].Identity();
        F.Players[0].Id.clear();
        let Who = F.Players[0].Identity();
        B.Input(F);
        assert!(B.Act(Action::Open(Who.clone())).is_empty());
        assert!(B.Act(Action::Select(Who.clone())).is_empty());
        assert!(B.Act(Action::Retry(Who.clone())).is_empty());
        assert!(B.ActiveTab().unwrap().Data.CanRetry());
        assert!(B.Input(Live()).is_empty());
        assert!(
            matches!(B.Act(Action::Retry(Who.clone())).as_slice(),[Effect::Api(Request::Lookup(Id))] if Id==&Public)
        );
        assert_eq!(B.Tabs.len(), 1);
        assert!(B.Act(Action::Retry(Who)).is_empty());
    }
    #[test]
    fn RosterAndAutoTabsCannotStartNetworkWork() {
        let mut B = Board::New(Config {
            OnDeath: AutoTab::Selected,
            OnKill: AutoTab::Background,
            CopyKiller: true,
            Popup: true,
            ..Config::default()
        });
        let Out = B.Input(Live());
        assert!(Out.iter().all(|E| matches!(E, Effect::ResetSearch)));
        let Out = B.Input(Event(true, false));
        assert!(matches!(&Out[0],Effect::Copy(S,_) if S=="HoneyOrbit"));
        assert!(matches!(Out[1], Effect::Popup(_, true, false)));
        assert!(matches!(Out[2], Effect::Api(Request::Cached(_))));
        assert_eq!(Out.len(), 3);
        assert_eq!(B.ActiveTab().unwrap().Row.Name, "HoneyOrbit");
        assert!(B.Input(Event(true, false)).is_empty());
        assert!(matches!(B.Act(Action::Load)[0], Effect::Api(Request::Lookup(_))));
        assert!(B.Act(Action::Load).is_empty());
        let Who = B.Active.clone().unwrap();
        B.Report(ResponseUi::Profile(Who, Profile::Manual));
        assert_eq!(B.ActiveTab().unwrap().Data, Profile::Loading);
        B.Input(Frame::State(Phase::Ended));
        assert!(B.Tabs.is_empty() && B.Active.is_none());
    }
    #[test]
    fn CombatSettingsAreIndependent() {
        let mut B = Board::New(Config {
            OnKill: AutoTab::Background,
            FinalOnly: true,
            CopyVictim: true,
            CloseTabs: false,
            ..Config::default()
        });
        B.Input(Event(false, false));
        assert!(B.Tabs.is_empty());
        B.Input(Frame::State(Phase::Idle));
        B.Input(Event(true, true));
        assert!(B.Tabs.is_empty());
        B.Input(Frame::State(Phase::Waiting));
        let Out = B.Input(Event(false, true));
        assert!(Out.iter().any(|E| matches!(E,Effect::Copy(S,_) if S=="HoneyOrbit")));
        assert!(B.Active.is_none() && B.Tabs.len() == 1);
        B.Input(Frame::State(Phase::Offline));
        assert_eq!(B.Tabs.len(), 1);
        let Id = B.Tabs[0].Row.Identity();
        B.Act(Action::Select(Id.clone()));
        B.Act(Action::Close(Id));
        assert!(B.Tabs.is_empty() && B.Active.is_none());
    }
    #[test]
    fn PreviewKeepsAutomaticEffectsLocal() {
        let mut B = Board::New(Config {
            OnDeath: AutoTab::Selected,
            CopyKiller: true,
            Popup: true,
            ..Config::default()
        });
        B.Act(Action::Preview);
        assert!(B.Act(Action::Simulate(true)).is_empty());
        assert!(B.Visible().last().is_some_and(|P| P.You && P.Eliminated));
        assert!(B.Act(Action::Simulate(false)).is_empty());
        assert!(B.Visible()[14..].iter().all(|P| P.Eliminated));
        assert!(matches!(B.ActiveTab().unwrap().Data, Profile::Ready(..)));
        B.Input(Live());
        assert!(!B.Demo() && B.Tabs.is_empty());
        assert_eq!(B.Visible().len(), 16);
        B.Filter = "pInk".into();
        assert_eq!(B.Visible().len(), 2);
    }
    #[test]
    fn SelectionAndManualCopiesStayStableAsPlayersChange() {
        let mut B = Board::New(Config::default());
        B.Input(Live());
        let Id = B.Match.Players[2].Identity();
        B.Act(Action::Open(Id.clone()));
        B.Act(Action::Open(Id.clone()));
        assert_eq!(B.Tabs.len(), 1);
        let mut F = Live();
        F.Players.reverse();
        B.Input(F);
        assert_eq!(B.Active.as_ref(), Some(&Id));
        B.Report(ResponseUi::Profile(
            Id.clone(),
            Profile::Ready(Arc::new(Stats::Example(1)), Now()),
        ));
        B.Act(Action::Mode(2));
        assert!(matches!(&B.Act(Action::CopyStats)[0],Effect::Copy(S,_) if S.contains("Doubles")));
        B.Act(Action::Choice(Choice::ValueOnly, 1));
        assert!(
            matches!(&B.Act(Action::CopyValue(5))[0],Effect::Copy(S,_) if S.bytes().all(|C|C.is_ascii_digit()))
        );
        B.Act(Action::Home);
        assert!(B.Cycle(true).is_empty());
        assert_eq!(B.Active.as_ref(), Some(&Id));
        B.Input(Frame { Number: 8, ..Live() });
        assert!(B.Active.is_none() && B.Tabs.is_empty());
    }
}
