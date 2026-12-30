use crate::{
    Board::{Action, Board, Confirm, Menu},
    Config::Choice,
    Paint::{
        Align::{Center, End, Start},
        Draw, Icon, Layer, Rect, Style,
        Type::*,
        R,
    },
    Protocol::{Phase, Player},
    Service::{KeyState, Now, Profile},
    Stats::{
        Flags::{Band, Review},
        Number as Group, LABELS, MODES,
    },
    DEVELOPMENT_API, HOSTED, STATS,
};
use qck_native_app::{ButtonRole, Dpi, Metrics, Theme::Color};
use std::ops::Deref;
mod Account;
mod Library;
mod Personal;
mod Team;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Search,
    Bookmarks,
    Key,
}
#[derive(Clone)]
pub struct Target {
    pub Area: Rect,
    pub Action: Action,
    pub Label: String,
}
pub struct Scene {
    pub Layer: Layer,
    pub Targets: Vec<Target>,
    pub Field: Option<(Field, Rect)>,
    pub D: Dpi,
    pub Scroll: i32,
    pub Max: i32,
    pub FirstTab: usize,
    pub Capacity: usize,
}
struct Page<'a> {
    Draw: Draw<'a>,
    B: &'a Board,
    Hot: Option<&'a Action>,
    Focus: Option<&'a Action>,
    Width: i32,
    Height: i32,
    Metrics: Metrics,
    Clip: Rect,
    Hits: Vec<Target>,
    Edit: Option<(Field, Rect)>,
    Scroll: i32,
    Max: i32,
    First: usize,
    Capacity: usize,
}
impl<'a> Deref for Page<'a> {
    type Target = Draw<'a>;
    fn deref(&self) -> &Self::Target {
        &self.Draw
    }
}
impl Scene {
    pub fn Render(
        B: &Board,
        S: &Style,
        Width: i32,
        Height: i32,
        Hot: Option<&Action>,
        Focus: Option<&Action>,
    ) -> Result<Self, String> {
        let Layer = Layer::New(Width, Height)?;
        let W = (Width * 96 / S.D.Value() as i32).max(1);
        let H = (Height * 96 / S.D.Value() as i32).max(1);
        let mut Page = Page {
            Draw: Draw { S, Layer: &Layer },
            B,
            Hot,
            Focus,
            Width: W,
            Height: H,
            Metrics: Metrics::default(),
            Clip: R(0, 0, W, H),
            Hits: vec![],
            Edit: None,
            Scroll: 0,
            Max: 0,
            First: B.FirstTab,
            Capacity: 1,
        };
        Page.Box(R(0, 0, W + 1, H + 1), S.P.Background);
        if B.Menu == Some(Menu::Library) {
            Page.Library();
        } else if let Some(Section) = B.Menu {
            Page.Settings(Section);
        } else {
            Page.Tabs();
            if let Some(Tab) = B.ActiveTab() {
                Page.Profile(Tab);
            } else if B.OnMe() {
                Page.MeEmpty();
            } else if B.OnTeam() {
                Page.Team();
            } else {
                Page.Match();
            }
        }
        Page.Footer();
        let Page {
            Hits,
            Edit,
            Scroll,
            Max,
            First,
            Capacity,
            ..
        } = Page;
        Ok(Self {
            Layer,
            Targets: Hits,
            Field: Edit,
            D: S.D,
            Scroll,
            Max,
            FirstTab: First,
            Capacity,
        })
    }
}

impl Page<'_> {
    fn Hit(&mut self, Area: Rect, Command: Action, Name: impl Into<String>) {
        let Some(Visible) = Area.Clip(self.Clip) else {
            return;
        };
        if Visible.H < 10 || Visible.W < 10 {
            return;
        }
        if self.Focus == Some(&Command) {
            self.Focus(Visible);
        }
        self.Hits.push(Target {
            Area: Visible,
            Action: Command,
            Label: Name.into(),
        });
    }

    fn Button(
        &mut self,
        Area: Rect,
        Label: &str,
        Mark: Option<Icon>,
        Command: Action,
        Role: ButtonRole,
        Enabled: bool,
    ) {
        let P = self.S.P;
        let Hover = Enabled && self.Hot == Some(&Command);
        let (mut Fill, mut Ink) = P.Button(Role, !Enabled);
        let mut Edge = if Role == ButtonRole::Neutral || !Enabled {
            self.S.Line()
        } else {
            Fill
        };
        if Hover {
            if Role == ButtonRole::Neutral {
                Fill = P.Selection;
                Ink = P.SelectionText;
                Edge = P.Focus;
            } else {
                Fill = self.S.Fill(Fill, Ink, 10);
                Edge = Fill;
            }
        }
        self.Panel(Area, Fill, Edge, 5);
        let Size = if Area.H <= 30 { 14 } else { 16 };
        let Font = if Area.H <= 32 { Strong } else { Bold };
        let mut Text = Area.Inset(2);
        if let Some(Icon) = Mark {
            let Gap = if Label.is_empty() { 0 } else { 8 };
            let Total = Size + Gap + self.Measure(Label, Font);
            self.Icon(
                Icon,
                Area.X + ((Area.W - Total) / 2).max(4),
                Area.Y + (Area.H - Size) / 2,
                Size,
                Ink,
            );
            Text.X += Size + Gap;
            Text.W -= Size + Gap;
        }
        self.Text(Text, Label, Font, Ink, Center);
        if Enabled {
            self.Hit(Area, Command, Label);
        }
    }
    fn Ghost(&mut self, Area: Rect, Mark: Icon, Label: &str, Command: Action, Enabled: bool) {
        let P = self.S.P;
        let Hover = Enabled && self.Hot == Some(&Command);
        if Hover {
            self.Panel(Area.Inset(2), P.Selection, P.Selection, 4);
        }
        let Ink = if !Enabled {
            self.S.Line()
        } else if Hover {
            P.SelectionText
        } else {
            P.Muted
        };
        self.Icon(Mark, Area.X + (Area.W - 16) / 2, Area.Y + (Area.H - 16) / 2, 16, Ink);
        if Enabled {
            self.Hit(Area, Command, Label);
        }
    }
    fn TextLink(&mut self, Area: Rect, Label: &str, Command: Action) {
        let P = self.S.P;
        self.Text(
            Area,
            Label,
            Strong,
            if self.Hot == Some(&Command) { P.Text } else { P.Focus },
            Center,
        );
        self.Hit(Area, Command, Label);
    }
    fn Badge(&self, X: i32, Y: i32, T: &str, Tint: Color) -> i32 {
        let W = self.Measure(T, Tiny) + 18;
        let Fill = self.S.Fill(self.S.P.Surface, Tint, 13);
        self.Panel(R(X, Y, W, 23), Fill, Fill, 5);
        self.Text(R(X, Y - 1, W, 24), T, Tiny, Tint, Center);
        W
    }
    fn BeginBody(&mut self, X: i32, Top: i32, Right: i32, Height: i32) -> (i32, i32, i32) {
        let Limit = self.Height - 36;
        let H = (Limit - Top).max(1);
        self.Max = (Height - H).max(0);
        self.Scroll = self.B.Scroll.clamp(0, self.Max);
        let W = (Right - X - if self.Max > 0 { 18 } else { 0 }).max(1);
        if self.Max > 0 {
            let Rail = R(Right - 11, Top + 32, 4, (H - 64).max(4));
            self.Box(Rail, self.S.Line());
            let Thumb = (Rail.H * H / Height.max(1)).clamp(10, Rail.H.max(10));
            let Pos = (Rail.H - Thumb) * self.Scroll / self.Max;
            self.Box(R(Rail.X, Rail.Y + Pos, 4, Thumb), self.S.P.Muted);
            let Delta = (H - 38).max(48);
            self.Ghost(
                R(Right - 18, Top, 20, 28),
                Icon::Up,
                "Scroll up",
                Action::Page(-Delta),
                self.Scroll > 0,
            );
            self.Ghost(
                R(Right - 18, Limit - 28, 20, 28),
                Icon::Down,
                "Scroll down",
                Action::Page(Delta),
                self.Scroll < self.Max,
            );
        }
        self.Clip = R(X, Top, W, H);
        let Saved = self.Clip(self.Clip);
        (Top - self.Scroll, W, Saved)
    }
    fn EndBody(&mut self, Saved: i32) {
        self.Restore(Saved);
        self.Clip = R(0, 0, self.Width, self.Height);
    }

    fn Tabs(&mut self) {
        let P = self.S.P;
        let W = self.Width;
        self.Box(R(0, 0, W, 48), P.Surface);
        self.Box(R(0, 47, W, 1), self.S.Line());
        let Selected = self.B.Active.is_none() && !self.B.OnMe() && !self.B.OnTeam();
        let Active = if Selected { P.Focus } else { P.Muted };
        let Count = self.B.Tabs.len();
        let Compact = W < 800;
        let Area = R(6, 4, if Compact { 78 } else { 94 }, 40);
        if self.Hot == Some(&Action::Home) {
            self.Panel(Area, P.Selection, P.Selection, 4);
        }
        self.Icon(Icon::Grid, if Compact { 12 } else { 17 }, 16, 16, Active);
        self.Text(
            R(if Compact { 34 } else { 42 }, 4, 54, 38),
            "Match",
            if Compact { Strong } else { Bold },
            if Selected { P.Text } else { P.Muted },
            Start,
        );
        if Selected {
            self.Box(R(Area.X + 3, 45, Area.W - 6, 3), P.Focus);
        }
        self.Hit(Area, Action::Home, "Match roster");
        let TeamX = self.MeTab(Area.End() + 2, Compact);
        let FirstTab = self.TeamTab(TeamX - 5, Compact);
        self.Box(R(FirstTab - 4, 12, 1, 24), self.S.Line());
        let Settings = Action::Settings(Menu::Layout);
        let SmallNav = W < 650 || (W < 800 && Count >= 3);
        let Gear = if SmallNav {
            R(W - 46, 7, 36, 33)
        } else {
            R(W - 109, 7, 98, 33)
        };
        if self.Hot == Some(&Settings) {
            self.Panel(Gear, P.Selection, P.Selection, 4);
        }
        self.Icon(Icon::Gear, Gear.X + 9, 16, 16, P.Muted);
        if !SmallNav {
            self.Text(R(W - 76, 7, 68, 32), "Settings", Strong, P.Text, Start);
        }
        self.Hit(Gear, Settings, "Settings");
        let Library = Action::Settings(Menu::Library);
        let IconOnly = W < 600 && Count >= 2;
        let Mark = if IconOnly {
            R(Gear.X - 40, 7, 36, 33)
        } else {
            R(Gear.X - 89, 7, 85, 33)
        };
        let Hover = self.Hot == Some(&Library);
        if Hover {
            self.Panel(Mark, P.Selection, P.Selection, 4);
        }
        self.Icon(
            Icon::Bookmarked,
            Mark.X + 8,
            16,
            16,
            if Hover { P.SelectionText } else { self.S.Warm() },
        );
        if !IconOnly {
            self.Text(
                R(Mark.X + 30, 7, 54, 32),
                "Saved",
                Strong,
                if Hover { P.SelectionText } else { P.Text },
                Start,
            );
        }
        self.Hit(Mark, Library, "Saved games and players");
        let B = self.B;
        let Right = Mark.X - 6 - if Count >= 2 { 32 } else { 0 };
        let Overflow = Count as i32 * 112 > Right - FirstTab;
        let Buttons = if Overflow { 62 } else { 0 };
        let Available = (Right - FirstTab - Buttons).max(1);
        self.Capacity = (Available / 112).max(1) as usize;
        self.First = self.First.min(Count.saturating_sub(self.Capacity));
        let Step = (Available / (Count.min(self.Capacity).max(1) as i32)).min(167);
        for (Index, T) in B.Tabs.iter().skip(self.First).take(self.Capacity).enumerate() {
            let A = R(FirstTab + Index as i32 * Step, 3, Step, 42);
            let Id = T.Row.Identity();
            let Command = Action::Select(Id.clone());
            let Picked = B.Active.as_ref() == Some(&Id);
            let Hover = self.Hot == Some(&Command);
            if Picked || Hover {
                let Fill = if Picked { P.Background } else { P.Selection };
                self.Panel(A.Inset(2), Fill, Fill, 5);
            }
            if Picked {
                self.Box(R(A.X + 3, 45, Step - 6, 3), P.Focus);
            }
            self.Face(R(A.X + 10, 15, 18, 18), &T.Row, T.Demo);
            self.PlayerName(
                R(A.X + 35, 3, Step - 65, 40),
                &T.Row.Name,
                Strong,
                if Picked {
                    P.Text
                } else if Hover {
                    P.SelectionText
                } else {
                    P.Muted
                },
                Start,
                T.Highlight(B.Settings),
            );
            self.Hit(R(A.X, A.Y, Step - 29, A.H), Command, format!("{} profile", T.Row.Name));
            self.Ghost(
                R(A.End() - 29, 7, 29, 33),
                Icon::Close,
                &format!("Close {}", T.Row.Name),
                Action::Close(Id),
                true,
            );
        }
        if Overflow {
            self.Ghost(
                R(Right - 60, 7, 30, 33),
                Icon::Left,
                "Previous tabs",
                Action::ShiftTabs(-1),
                self.First > 0,
            );
            self.Ghost(
                R(Right - 30, 7, 30, 33),
                Icon::Right,
                "Next tabs",
                Action::ShiftTabs(1),
                self.First + self.Capacity < Count,
            );
        }
        if Count >= 2 {
            self.Ghost(
                R(Right, 7, 32, 33),
                Icon::Trash,
                "Close all player tabs",
                Action::CloseAll,
                true,
            );
        }
    }

    fn Match(&mut self) {
        let B = self.B;
        let P = self.S.P;
        if !matches!(B.Match.State, Phase::Playing | Phase::Demo) {
            self.Empty();
            return;
        }
        let M = self.Metrics.Margin;
        let W = self.Width;
        let Visible = B.Visible();
        let Count = B.Match.Players.iter().filter(|P| P.Present && !P.Eliminated).count();
        let Out = B.Match.Players.iter().filter(|P| P.Eliminated).count();
        let Left = B.Match.Players.len() - Count - Out;
        self.Bed(M, 60, 2);
        self.Text(R(M + 40, 55, 110, 43), "Bed Wars", Heading, P.Text, Start);
        let BadgeX = M + 141;
        let X = BadgeX
            + if B.Demo() {
                self.Badge(BadgeX, 66, "PREVIEW", self.S.Warm())
            } else {
                self.Badge(BadgeX, 66, "LIVE", self.S.Good())
            }
            + 12;
        let FilterWidth = if W < 640 { 144 } else { 192 };
        let Filter = R(W - FilterWidth - M, 60, FilterWidth, 34);
        let mut N = if !B.Filter.is_empty() {
            format!("{} shown", Visible.len())
        } else if Out > 0 || Left > 0 {
            let mut Summary = format!("{Count} active");
            if Out > 0 {
                Summary.push_str(&format!(" · {Out} out"));
            }
            if Left > 0 {
                Summary.push_str(&format!(" · {Left} left"));
            }
            Summary
        } else {
            format!("{Count} players")
        };
        if B.Filter.is_empty() && X + self.Measure(&N, Small) >= Filter.X - 8 {
            N = if Out > 0 {
                format!("{Count} in · {Out} out")
            } else {
                format!("{Count} active")
            };
        }
        if X + self.Measure(&N, Small) < Filter.X - 8 {
            self.Text(R(X, 56, Filter.X - X - 6, 41), &N, Small, P.Muted, Start);
        }
        self.Panel(Filter, P.Surface, self.S.Line(), 5);
        self.Icon(Icon::Search, Filter.X + 11, 70, 15, P.Muted);
        let Edit = R(
            Filter.X + 34,
            66,
            Filter.W - 40 - if B.Filter.is_empty() { 0 } else { 24 },
            22,
        );
        self.Edit = Some((Field::Search, Edit));
        if B.Filter.is_empty() {
            self.Text(Edit, "Filter players", Small, P.Muted, Start);
        } else {
            self.Text(Edit, &B.Filter, Small, P.Text, Start);
            self.Ghost(
                R(Filter.End() - 30, 61, 29, 32),
                Icon::Close,
                "Clear filter",
                Action::ClearSearch,
                true,
            );
        }
        if Visible.is_empty() {
            let Y = (self.Height - 156) / 2 + 72;
            let T = if !B.Filter.is_empty() {
                "No matching players"
            } else if B.Match.Players.is_empty() {
                "Waiting for visible players"
            } else {
                "All players are hidden"
            };
            self.Text(R(M, Y, W - 2 * M, 35), T, Heading, P.Text, Center);
            if !B.Filter.is_empty() {
                self.TextLink(R(W / 2 - 70, Y + 39, 140, 32), "Clear filter", Action::ClearSearch);
            } else if !B.Match.Players.is_empty() {
                self.TextLink(
                    R(W / 2 - 70, Y + 39, 140, 32),
                    "Grid settings",
                    Action::Settings(Menu::Layout),
                );
            }
            return;
        }
        let Compact = B.Settings.Compact;
        let Gap = if Compact { 6 } else { self.Metrics.Gap };
        let MaxWidth = W - M * 2;
        let Min = if Compact { 114 } else { 146 };
        let Possible = ((MaxWidth + Gap) / (Min + Gap)).clamp(1, 10);
        let Total = Visible.len() as i32;
        let Desired = if B.Settings.Columns == 0 {
            if (4..8).contains(&Possible) && (8..=16).contains(&Total) && !Compact {
                4
            } else if Possible >= 8 && Total == 16 {
                8
            } else {
                Possible
            }
        } else {
            B.Settings.Columns as i32
        };
        let Limit = ((MaxWidth - 18 + Gap) / (if Compact { 104 } else { 127 } + Gap)).max(1);
        let Columns = Desired.clamp(1, Limit.min(Total.max(3)));
        let Rows = (Total + Columns - 1) / Columns;
        let Top = 106;
        let CellH = if Compact {
            82
        } else {
            ((self.Height - 36 - Top - 12 + Gap) / Rows - Gap).clamp(92, 113)
        };
        let TotalHeight = (CellH + Gap) * Rows - Gap + 12;
        let (Y, Span, Saved) = self.BeginBody(M, Top, W - M, TotalHeight);
        for (I, Entry) in Visible.into_iter().enumerate() {
            let Col = I as i32 % Columns;
            let Row = I as i32 / Columns;
            let A = M + (Span + Gap) * Col / Columns;
            let Right = M + (Span + Gap) * (Col + 1) / Columns - Gap;
            let Area = R(A, Y + Row * (CellH + Gap), Right - A, CellH);
            if self.Clip.Clip(Area).is_some() {
                self.Card(Area, Entry, Compact);
            }
        }
        self.EndBody(Saved);
    }
    fn Card(&mut self, Area: Rect, Row: &Player, Compact: bool) {
        let P = self.S.P;
        let Command = Action::Open(Row.Identity());
        let Hot = self.Hot == Some(&Command);
        let Team = self.S.Team(Row.Team);
        let Playing = Row.Present && !Row.Eliminated;
        let Tone = if Playing { Team } else { self.S.Fill(P.Muted, Team, 20) };
        let Fill = if Hot {
            P.Selection
        } else {
            self.S.Fill(P.Surface, Tone, if Playing { 4 } else { 0 })
        };
        let Edge = if Hot {
            P.Focus
        } else {
            self.S.Fill(self.S.Line(), Tone, 14)
        };
        self.Panel(Area, Fill, Edge, 6);
        let Head = if Compact {
            36
        } else if Area.H >= 100 {
            48
        } else {
            40
        };
        let X = Area.X + (Area.W - Head) / 2;
        let Y = Area.Y + (Area.H - Head - 28) / 2;
        self.Face(R(X, Y, Head, Head), Row, self.B.Demo());
        if !Row.Side().is_empty() {
            let Name = if Row.Team == 7 { "S" } else { &Row.Side()[..1] };
            let Flag = self.S.Fill(Fill, Tone, 15);
            self.Panel(R(Area.X + 8, Area.Y + 8, 20, 20), Flag, Flag, 4);
            self.Text(
                R(Area.X + 8, Area.Y + 7, 20, 21),
                Name,
                Tiny,
                if Hot && P.HighContrast { P.SelectionText } else { Tone },
                Center,
            );
        }
        if Row.You || !Playing {
            self.Text(
                R(Area.End() - 39, Area.Y + 6, 32, 22),
                if Row.Eliminated {
                    "Out"
                } else if Row.Present {
                    "You"
                } else {
                    "Left"
                },
                Tiny,
                if Hot {
                    P.SelectionText
                } else if Row.Eliminated {
                    self.S.Accent(0xff969b, 0xa73442)
                } else {
                    P.Muted
                },
                End,
            );
        }
        let FlagMode = self.B.FlagMode(Row);
        if FlagMode.is_some() {
            let Top = Area.Y + if Row.You || !Playing { 32 } else { 8 };
            let Ink = if Hot && P.HighContrast {
                P.SelectionText
            } else {
                self.S.Warm()
            };
            let Tint = self.S.Fill(Fill, Ink, 14);
            self.Panel(R(Area.End() - 28, Top, 20, 20), Tint, Tint, 4);
            self.Icon(Icon::Flag, Area.End() - 25, Top + 3, 14, Ink);
        }
        let Font = if !Compact && self.Measure(&Row.Name, Bold) <= Area.W - 14 {
            Bold
        } else {
            Strong
        };
        let Ink = if Hot {
            P.SelectionText
        } else if Playing {
            P.Text
        } else {
            P.Muted
        };
        self.PlayerName(
            R(Area.X + 6, Y + Head + 4, Area.W - 12, 24),
            &Row.Name,
            Font,
            Ink,
            Center,
            FlagMode.is_some(),
        );
        let Extra = if Row.Eliminated {
            ", eliminated"
        } else if Row.You {
            ", you"
        } else if !Row.Present {
            ", left"
        } else {
            ""
        };
        let Flag = FlagMode
            .map(|Mode| format!(", unusual {Mode} stats"))
            .unwrap_or_default();
        self.Hit(
            Area,
            Command,
            format!("Open {}, {} team{Extra}{Flag}", Row.Name, Row.Side()),
        );
    }

    fn Empty(&mut self) {
        let P = self.S.P;
        let W = self.Width;
        let Mid = W / 2;
        let H = self.Height - 84;
        let Y = 48 + ((H - 264) / 2).max(0);
        let (Headline, Detail) = match self.B.Match.State {
            Phase::Idle => ("Waiting for a match", "Join a Bed Wars game to see the roster here."),
            Phase::Waiting => (
                "Waiting for the game to start",
                "Names appear once the match is live and players are visible.",
            ),
            Phase::Ended => ("Match finished", "Your next Bed Wars roster will appear here."),
            Phase::Unavailable => (
                "Companion connection unavailable",
                "Close other Bedboard windows and restart the app.",
            ),
            _ => (
                "Waiting for the companion",
                "Add Bedboard Link to Lunar Client 1.8.9, then launch the game.",
            ),
        };
        self.Island(Mid, Y + 2);
        self.Text(R(12, Y + 112, W - 24, 38), Headline, Title, P.Text, Center);
        self.Text(R(8, Y + 154, W - 16, 25), Detail, Small, P.Muted, Center);
        let Needs = self.B.NeedsKey();
        let A = if Needs { Mid - 158 } else { Mid - 78 };
        self.Button(
            R(A, Y + 202, 156, 36),
            "Preview match",
            Some(Icon::Grid),
            Action::Preview,
            ButtonRole::Primary,
            true,
        );
        if Needs {
            self.Button(
                R(A + 166, Y + 202, 150, 36),
                if HOSTED { "Pair Minecraft" } else { "Developer API" },
                Some(Icon::Key),
                Action::Settings(Menu::Api),
                ButtonRole::Neutral,
                true,
            );
        }
    }

    fn Island(&self, X: i32, Y: i32) {
        let P = self.S.P;
        for (I, (Dx, Dy)) in [(-109, 25), (-77, 66), (-62, 11), (56, 16), (77, 77), (104, 33)]
            .iter()
            .enumerate()
        {
            let Ink = if I % 2 == 0 { self.S.Warm() } else { P.Focus };
            self.Box(R(X + Dx - 3, Y + Dy, 9, 3), Ink);
            self.Box(R(X + Dx, Y + Dy - 3, 3, 9), Ink);
        }
        let Grass = self.S.Accent(0x6bc890, 0x3c9d69);
        let Stone = self.S.Accent(0x637184, 0x8193ac);
        let Shade = self.S.Accent(0x353d50, 0x536273);
        for (I, (Left, Right)) in [
            (-48, 48),
            (-42, 42),
            (-36, 36),
            (-36, 36),
            (-24, 30),
            (-18, 18),
            (-18, 12),
            (-6, 6),
        ]
        .into_iter()
        .enumerate()
        {
            self.Box(
                R(X + Left, Y + 48 + I as i32 * 6, Right - Left, 6),
                if I == 0 { Grass } else { Stone },
            );
            if I > 0 {
                self.Box(R(X + Right - 12, Y + 48 + I as i32 * 6, 12, 6), Shade);
            }
        }
        for (Dx, Dy) in [(-24, 60), (-18, 60), (-6, 72), (12, 54), (0, 84), (6, 84)] {
            self.Box(R(X + Dx, Y + Dy, 6, 6), Shade);
        }
        self.Bed(X - 33, Y - 8, 4);
        self.Box(R(X - 40, Y + 40, 4, 8), Grass);
        self.Box(R(X - 44, Y + 44, 12, 4), Grass);
        self.Box(R(X + 32, Y + 36, 4, 12), Grass);
        self.Box(R(X + 36, Y + 40, 4, 8), Grass);
    }
}

impl Page<'_> {
    fn Profile(&mut self, T: &crate::Board::Tab) {
        let P = self.S.P;
        let M = self.Metrics.Margin;
        let W = self.Width;
        let Row = &T.Row;
        let Personal = self.B.OnMe();
        let Narrow = !Personal && (W < 716 || self.Measure(&Row.Name, Heading) > W - 546);
        let Dense = Personal && (W < 662 || self.Measure(&Row.Name, Strong) > W - 544);
        let (SaveWidth, NameWidth, StatsWidth) = if Dense {
            (116, 76, 76)
        } else if Personal {
            (148, 136, 136)
        } else {
            (132, 136, 136)
        };
        let ButtonsX = if Narrow {
            M
        } else {
            W - M - (SaveWidth + NameWidth + StatsWidth + 16)
        };
        let ButtonsY = if Narrow {
            133
        } else if Personal {
            65
        } else {
            78
        };
        let Ready = matches!(T.Data, Profile::Ready(..));
        let Size = if Dense {
            40
        } else if Personal || Narrow {
            48
        } else {
            64
        };
        self.Face(
            R(
                M,
                if Dense {
                    63
                } else if Personal {
                    59
                } else {
                    65
                },
                Size,
                Size,
            ),
            Row,
            T.Demo,
        );
        let NameX = M + Size + if Dense { 9 } else { 14 };
        let NameW = if Narrow { W - NameX - M } else { ButtonsX - NameX - 8 };
        let F = if self.Measure(&Row.Name, Heading) > NameW {
            if self.Measure(&Row.Name, Strong) > NameW {
                Tiny
            } else {
                Strong
            }
        } else if Personal || self.Measure(&Row.Name, Title) > NameW {
            Heading
        } else {
            Title
        };
        self.PlayerName(
            R(NameX, if Personal { 51 } else { 59 }, NameW, 34),
            &Row.Name,
            F,
            P.Text,
            Start,
            T.Highlight(self.B.Settings),
        );
        let mut Origin = if Personal {
            "My stats".to_string()
        } else if Row.You {
            "You".to_string()
        } else {
            String::new()
        };
        if let Some(E) = &T.Event {
            Origin = (if E.Death { "Killed you" } else { "You killed them" }).into();
            if Row.Eliminated && (E.Death || !E.Final) {
                Origin.push_str(" · Now out");
            } else if E.Final {
                Origin.push_str(" · Final");
            }
        } else if Row.Eliminated {
            Origin = if Personal {
                "Out"
            } else if Row.You {
                "You · Eliminated"
            } else {
                "Eliminated"
            }
            .into();
        } else if !Row.Present {
            Origin = "Left the match".into();
        }
        let BadgeY = if Personal { 84 } else { 99 };
        let Badge = if Row.Side().is_empty() {
            0
        } else {
            self.Badge(NameX, BadgeY, Row.Side(), self.S.Team(Row.Team)) + 10
        };
        self.Text(
            R(NameX + Badge, BadgeY - 3, NameW - Badge, 27),
            &Origin,
            Small,
            P.Muted,
            Start,
        );
        let Who = Row.Identity();
        let Bookmarked = if Personal {
            self.B.Remembered(&Who)
        } else {
            self.B.Library().Has(&Who)
        };
        let Cmd = if Personal {
            Action::Remember(Who)
        } else {
            Action::SavePlayer(Who)
        };
        let Area = R(ButtonsX, ButtonsY, SaveWidth, 36);
        let Hover = self.Hot == Some(&Cmd);
        let Tint = if Bookmarked { self.S.Warm() } else { P.Text };
        let Ink = if Hover { P.SelectionText } else { Tint };
        let Fill = if Hover {
            P.Selection
        } else if Bookmarked {
            self.S.Fill(P.Surface, Tint, 11)
        } else {
            P.Surface
        };
        self.Panel(
            Area,
            Fill,
            if Hover {
                P.Focus
            } else if Bookmarked {
                self.S.Fill(self.S.Line(), Tint, 50)
            } else {
                self.S.Line()
            },
            5,
        );
        let Label = match (Personal, Bookmarked) {
            (true, true) if Dense => "Saved",
            (true, false) if Dense => "Remember",
            (true, true) => "Remembered",
            (true, false) => "Remember me",
            (false, true) => "Saved",
            (false, false) => "Save player",
        };
        let ButtonFont = if Personal { Strong } else { Bold };
        let TextX = Area.X + (Area.W - self.Measure(Label, ButtonFont) - 22) / 2;
        self.Icon(
            if Bookmarked { Icon::Bookmarked } else { Icon::Bookmark },
            TextX,
            Area.Y + 10,
            16,
            Ink,
        );
        self.Text(
            R(TextX + 22, Area.Y, Area.End() - TextX - 22, 36),
            Label,
            ButtonFont,
            Ink,
            Start,
        );
        self.Hit(
            Area,
            Cmd,
            format!(
                "{} {}",
                match (Personal, Bookmarked) {
                    (true, true) => "Stop remembering",
                    (true, false) => "Remember my account",
                    (false, true) => "Unsave",
                    (false, false) => "Save player",
                },
                Row.Name
            ),
        );
        let ButtonsX = ButtonsX + SaveWidth + 8;
        self.Button(
            R(ButtonsX, ButtonsY, NameWidth, 36),
            if Dense { "Name" } else { "Copy name" },
            Some(Icon::Copy),
            Action::CopyName(Row.Identity()),
            ButtonRole::Neutral,
            true,
        );
        let Local = !STATS && !T.Demo;
        let Slot = R(ButtonsX + NameWidth + 8, ButtonsY, StatsWidth, 36);
        if Local {
            let Team = self.B.Pin == crate::Board::Pinned::Team;
            self.Button(
                Slot,
                if Team { "Team" } else { "Match" },
                Some(if Team { Icon::Team } else { Icon::Grid }),
                if Team { Action::Team } else { Action::Home },
                ButtonRole::Primary,
                true,
            );
        } else {
            self.Button(
                Slot,
                if Dense { "Stats" } else { "Copy stats" },
                Some(if Dense { Icon::Copy } else { Icon::Chart }),
                Action::CopyStats,
                ButtonRole::Primary,
                Ready,
            );
        }
        let mut Top = if Personal {
            118
        } else if Narrow {
            181
        } else {
            142
        };
        if Personal {
            if let Some(Totals) = self.B.MyTotals() {
                self.LiveTotals(Top, Totals);
                Top += 44;
            }
        }
        if Local {
            self.MatchProfile(Top, T);
            return;
        }
        let Profile::Ready(Data, Stamp) = &T.Data else {
            self.ProfileEmpty(Top, T);
            return;
        };
        let Short = W < 580;
        let ModeLabels = if Short {
            ["Overall", "Solo", "Doubles", "3s", "4s", "4v4"]
        } else {
            MODES
        };
        self.Panel(R(M, Top, W - 2 * M, 38), P.Surface, self.S.Line(), 5);
        for (I, Label) in ModeLabels.iter().enumerate() {
            let Step = W - 2 * M - 6;
            let Left = M + 3 + (I as i32 * Step) / 6;
            let Right = M + 3 + ((I as i32 + 1) * Step) / 6;
            let A = R(Left, Top + 3, Right - Left, 32);
            let Cmd = Action::Mode(I);
            let Selected = I == T.Mode;
            let Hover = self.Hot == Some(&Cmd);
            if Selected || Hover {
                self.Panel(A, P.Selection, P.Selection, 4);
            }
            self.Text(
                A,
                Label,
                if Selected { Strong } else { Small },
                if Selected || Hover { P.SelectionText } else { P.Muted },
                Center,
            );
            self.Hit(
                A,
                Cmd,
                format!("{} statistics{}", MODES[I], if Selected { ", selected" } else { "" }),
            );
        }
        let Values = Data.Metrics(T.Mode);
        let Review = T.Review(self.B.Settings);
        let Comparing = T.Compare && Review.is_some();
        let Gap = self.Metrics.Gap;
        let Columns = if W < 585 { 3 } else { 4 };
        let Rows = (16 + Columns - 1) / Columns;
        let TileHeight = ((self.Height - Top - 156) / Rows - Gap).clamp(if Personal { 58 } else { 64 }, 98);
        let Height = if Comparing {
            365
        } else {
            55 + (TileHeight + Gap) * Rows + 24
        };
        let (Base, Span, Saved) = self.BeginBody(M, Top + 41, W - M, Height);
        let mut X = M;
        let InfoEnd = M + Span - if Review.is_some() { 170 } else { 0 };
        if let Some(N) = Data.Level {
            let L = format!("Level {}", Group(N));
            let A = R(X, Base + 6, (self.Measure(&L, Strong) + 27).min(InfoEnd - X), 32);
            self.Icon(Icon::Star, X + 1, Base + 14, 16, self.S.Warm());
            self.Text(R(X + 23, Base + 6, A.W - 20, 32), &L, Strong, P.Text, Start);
            self.Hit(A, Action::CopyValue(16), format!("Copy {L}"));
            X += A.W + 14;
        }
        if let Some(N) = Data.Coins.filter(|_| InfoEnd - X >= 65) {
            let L = format!("{} coins", Group(N));
            let A = R(X, Base + 6, (self.Measure(&L, Small) + 4).min(InfoEnd - X), 32);
            self.Text(A, &L, Small, P.Muted, Start);
            self.Hit(A, Action::CopyValue(17), format!("Copy {L}"));
            X += A.W + 14;
        }
        if let Some(Favorite) = Data.Favorite() {
            let L = format!("Most played · {Favorite}");
            if X + self.Measure(&L, Small) + 8 < InfoEnd {
                self.Text(R(X, Base + 6, InfoEnd - X, 32), &L, Small, P.Muted, End);
            }
        }
        if let Some(Review) = &Review {
            let A = R(M + Span - 156, Base + 5, 156, 34);
            let Label = if Comparing { "All stats" } else { Review.Label() };
            let Flagged = !Comparing && Review.Flagged();
            let Hover = self.Hot == Some(&Action::Compare);
            let Ink = if Hover {
                P.SelectionText
            } else if Flagged {
                self.S.Warm()
            } else {
                P.Focus
            };
            let Fill = if Hover {
                P.Selection
            } else {
                self.S.Fill(P.Surface, Ink, if Flagged { 13 } else { 4 })
            };
            let Border = if Hover {
                P.Focus
            } else {
                self.S.Fill(self.S.Line(), Ink, if Flagged { 55 } else { 16 })
            };
            self.Panel(A, Fill, Border, 5);
            self.Icon(
                if Comparing {
                    Icon::Left
                } else if Flagged {
                    Icon::Flag
                } else {
                    Icon::Chart
                },
                A.X + 11,
                A.Y + 9,
                16,
                Ink,
            );
            self.Text(R(A.X + 31, A.Y, A.W - 51, A.H), Label, Strong, Ink, Center);
            if !Comparing {
                self.Icon(Icon::Right, A.End() - 20, A.Y + 10, 14, Ink);
            }
            self.Hit(
                A,
                Action::Compare,
                if Comparing {
                    "Back to all stats".to_owned()
                } else {
                    format!("{Label}, compare {} stats", MODES[T.Mode])
                },
            );
            if Comparing {
                self.Comparisons(M, Base + 46, Span, Review, &Values);
                self.EndBody(Saved);
                return;
            }
        }
        let Marks = [
            Icon::Target,
            Icon::Chart,
            Icon::Flag,
            Icon::Trophy,
            Icon::Bolt,
            Icon::Trophy,
            Icon::Flag,
            Icon::Grid,
            Icon::Heart,
            Icon::Down,
            Icon::Shield,
            Icon::Swords,
            Icon::Swords,
            Icon::Heart,
            Icon::Cube,
            Icon::Copy,
        ];
        for (I, Label) in LABELS.iter().enumerate() {
            let Col = I as i32 % Columns;
            let Row = I as i32 / Columns;
            let Left = M + (Span + Gap) * Col / Columns;
            let Area = R(
                Left,
                Base + 46 + Row * (TileHeight + Gap),
                M + (Span + Gap) * (Col + 1) / Columns - Left - Gap,
                TileHeight,
            );
            if Area.Clip(self.Clip).is_none() {
                continue;
            }
            let Cmd = Action::CopyValue(I);
            let Hover = self.Hot == Some(&Cmd);
            let Ink = match I % 4 {
                0 => self.S.Accent(0xff9094, 0xb9364a),
                1 => self.S.Good(),
                2 => self.S.Accent(0x83c3ff, 0x135eaa),
                _ => self.S.Accent(0xc3a5ff, 0x7946ad),
            };
            let BG = self.S.Fill(P.Surface, Ink, if I < 4 { 9 } else { 2 });
            let Border = self.S.Fill(self.S.Line(), Ink, if I < 4 { 32 } else { 5 });
            let Pad = if Area.W < 132 { 9 } else { 13 };
            self.Panel(
                Area,
                if Hover { P.Selection } else { BG },
                if Hover { P.Focus } else { Border },
                6,
            );
            let Value = Values[I].as_deref().unwrap_or("–");
            let Color = if Hover {
                P.SelectionText
            } else if Values[I].is_none() {
                P.Muted
            } else if I < 4 {
                Ink
            } else {
                P.Text
            };
            let Y = Area.Y + (Area.H - 53) / 2;
            self.Icon(
                if Hover { Icon::Copy } else { Marks[I] },
                Area.X + Pad,
                Y + 5,
                14,
                if Hover { P.SelectionText } else { Ink },
            );
            let L = R(Area.X + Pad + 21, Y, Area.W - Pad - 24, 22);
            self.Text(
                L,
                Label,
                if self.Measure(Label, Small) > L.W { Tiny } else { Small },
                if Hover { P.SelectionText } else { P.Muted },
                Start,
            );
            let V = R(Area.X + Pad, Y + 22, Area.W - Pad - 4, 32);
            let F = if self.Measure(Value, Number) <= V.W {
                Number
            } else if self.Measure(Value, Bold) <= V.W {
                Bold
            } else {
                Strong
            };
            self.Text(V, Value, F, Color, Start);
            if Values[I].is_some() {
                self.Hit(Area, Cmd, format!("Copy {Label}, {Value}"));
            }
        }
        let Note = if T.Demo {
            "Preview data".to_owned()
        } else {
            let Age = Now().saturating_sub(*Stamp);
            if Age >= crate::Stats::TTL {
                "Snapshot over 4 hours old".to_owned()
            } else if Age < 60 {
                "Updated just now".to_owned()
            } else {
                format!("Updated {} min ago", Age / 60)
            }
        };
        let Bottom = Base + 46 + Rows * (TileHeight + Gap);
        self.Text(
            R(M, Bottom, Span / 2, 24),
            if Values.iter().all(Option::is_none) {
                "No stats reported for this mode."
            } else {
                "Click a stat to copy it."
            },
            Small,
            P.Muted,
            Start,
        );
        if !T.Demo && Now().saturating_sub(*Stamp) >= crate::Stats::TTL {
            self.TextLink(
                R(M + Span - 182, Bottom, 182, 30),
                "Over 4 h old · Refresh",
                Action::Load,
            );
        } else {
            self.Text(R(M + Span / 2, Bottom, Span / 2, 24), &Note, Small, P.Muted, End);
        }
        self.EndBody(Saved);
    }

    fn Comparisons(&mut self, X: i32, Y: i32, Width: i32, Review: &Review, Values: &[Option<String>; 16]) {
        let P = self.S.P;
        let Accent = if Review.Flagged() { self.S.Warm() } else { P.Focus };
        let HeadingText = if !Review.Enough() {
            format!("Minimum of {} games", Review.Minimum)
        } else if Review.Available < Review.Required {
            format!("Only {} of 4 groups available", Review.Available)
        } else {
            format!("{} of 4 groups unusual", Review.Count)
        };
        let Volume = Review
            .Games
            .map(|G| format!("{} games", Group(G)))
            .unwrap_or_else(|| "Games unknown".into());
        self.Icon(
            if Review.Flagged() { Icon::Flag } else { Icon::Chart },
            X + 1,
            Y + 7,
            17,
            Accent,
        );
        self.Text(R(X + 26, Y, Width - 191, 30), &HeadingText, Bold, Accent, Start);
        self.Text(R(X + Width - 165, Y, 165, 30), &Volume, Strong, P.Muted, End);
        let Table = R(X, Y + 38, Width, 211);
        self.Panel(Table, P.Surface, self.S.Line(), 6);
        let Left = X + 12;
        let Span = Width - 24;
        let Cell = |Col: usize, Top: i32, Height: i32| {
            let Stops = [0, 24, 46, 62, 79, 100];
            let A = Left + Span * Stops[Col] / 100;
            R(A, Top, Left + Span * Stops[Col + 1] / 100 - A - 2, Height)
        };
        for (I, Label) in ["Metric", "Player", "High", "Unusual", "Result"].iter().enumerate() {
            self.Text(
                Cell(I, Table.Y + 1, 34),
                Label,
                Strong,
                P.Muted,
                if I == 0 { Start } else { End },
            );
        }
        for (I, Row) in Review.Rows.iter().enumerate() {
            let Top = Table.Y + 35 + I as i32 * 35;
            let Area = R(X + 2, Top, Width - 4, 35);
            let Cmd = Action::CopyValue(Row.Metric);
            let Hover = self.Hot == Some(&Cmd) && Values[Row.Metric].is_some();
            if Hover {
                self.Panel(Area.Inset(1), self.S.Fill(P.Surface, P.Focus, 9), P.Focus, 4);
            }
            self.Box(R(Left, Top, Span, 1), self.S.Line());
            let Label = LABELS[Row.Metric];
            let Value = Values[Row.Metric].as_deref().unwrap_or("—");
            let Ink = match Row.Band {
                _ if !Review.Enough() => P.Muted,
                Band::Unusual => self.S.Warm(),
                Band::High => self.S.Good(),
                _ => P.Muted,
            };
            let Result = if Review.Enough() { Row.Band.Label() } else { "—" };
            self.Text(Cell(0, Top, 35), Label, Small, P.Text, Start);
            self.Text(Cell(1, Top, 35), Value, Strong, P.Text, End);
            self.Text(Cell(2, Top, 35), &Row.Label(Row.High), Small, P.Muted, End);
            self.Text(Cell(3, Top, 35), &Row.Label(Row.Unusual), Small, P.Muted, End);
            self.Text(Cell(4, Top, 35), Result, Strong, Ink, End);
            if Values[Row.Metric].is_some() {
                self.Hit(
                    Area,
                    Cmd,
                    format!(
                        "Copy {Label}, {Value}, {Result}, high at {}, unusual at {}",
                        Row.Label(Row.High),
                        Row.Label(Row.Unusual)
                    ),
                );
            }
        }
        let Tip = format!(
            "A flag needs {} unusual groups. Win rate and W/L count once.",
            Review.Required
        );
        self.Text(R(X, Y + 256, Width, 24), &Tip, Small, P.Text, Start);
        self.Text(
            R(X, Y + 280, Width, 24),
            if Review.Rows.iter().any(|R| R.Band == Band::LowCount) && Review.Enough() {
                "Too few events to rate a stat. See Stats flags for sample sizes."
            } else {
                "These are estimates. Strong stats alone can’t prove cheating."
            },
            Small,
            P.Muted,
            Start,
        );
    }

    fn MatchProfile(&mut self, Top: i32, T: &crate::Board::Tab) {
        let M = self.Metrics.Margin;
        let P = self.S.P;
        let Game = &self.B.Match;
        let Current = Game.State == Phase::Playing && Game.Players.iter().any(|P| P.Identity() == T.Row.Identity());
        let (Y, Width, Saved) = self.BeginBody(M, Top, self.Width - M, 143);
        let HeadingText = if Current { "Current match" } else { "Player profile" };
        self.Text(R(M, Y, Width, 32), HeadingText, Heading, P.Text, Start);
        if Current {
            let Status = if T.Row.Eliminated {
                "Eliminated"
            } else if T.Row.Present {
                "Active"
            } else {
                "Left"
            };
            let Fields = [
                ("Status", Status),
                ("Mode", Game.Info.Mode.as_str()),
                ("Map", Game.Info.MapName.as_str()),
            ];
            for (I, (Label, Value)) in Fields.into_iter().enumerate() {
                let X = M + I as i32 * (Width + 8) / 3;
                let W = M + (I as i32 + 1) * (Width + 8) / 3 - X - 8;
                let Value = if Value.is_empty() { "Unknown" } else { Value };
                self.Panel(R(X, Y + 38, W, 65), P.Surface, self.S.Line(), 6);
                self.Text(R(X + 12, Y + 44, W - 24, 23), Label, Small, P.Muted, Start);
                self.Text(
                    R(X + 12, Y + 67, W - 24, 29),
                    Value,
                    if self.Measure(Value, Bold) > W - 24 {
                        Strong
                    } else {
                        Bold
                    },
                    P.Text,
                    Start,
                );
            }
        } else {
            self.Text(
                R(M, Y + 45, Width, 25),
                "Match details appear when this player is on the roster.",
                Body,
                P.Text,
                Start,
            );
        }
        self.Text(
            R(M, Y + 111, Width, 25),
            "Lifetime stats are unavailable in local mode.",
            Small,
            P.Muted,
            Start,
        );
        self.EndBody(Saved);
    }

    fn ProfileEmpty(&mut self, Top: i32, T: &crate::Board::Tab) {
        let Key = self.B.NeedsKey();
        let M = self.Metrics.Margin;
        let P = self.S.P;
        let W = self.Width;
        let Retry = Action::Retry(T.Row.Identity());
        let (Headline, Detail, Button, Go) = match &T.Data {
            _ if HOSTED && self.B.Health.Account == crate::Service::Account::Paused => (
                "Stats service paused",
                "Your match board still works locally.",
                "Account",
                Action::Settings(Menu::Api),
            ),
            _ if HOSTED && Key => (
                "Connect Minecraft",
                "Pair Bedboard Link to request lifetime stats.",
                "Account",
                Action::Settings(Menu::Api),
            ),
            Profile::Loading => (
                "Loading statistics",
                "You can keep browsing the match.",
                "",
                Action::Load,
            ),
            Profile::Unavailable => (
                "Stats unavailable",
                if T.Row.Id.is_empty() {
                    "No public ID is visible. Retry checks the roster again."
                } else {
                    "Hypixel didn’t return a matching player profile."
                },
                "Retry",
                Retry,
            ),
            Profile::NoStats => (
                "No Bed Wars stats",
                "This profile matched, but it has no Bed Wars stats available.",
                "Retry",
                Retry,
            ),
            Profile::Limited(Until) if *Until > Now() => (
                "Request limit reached",
                "Open this profile again when the cooldown ends.",
                "API settings",
                Action::Settings(Menu::Api),
            ),
            Profile::Offline => (
                "Couldn’t reach Hypixel",
                "The roster and name copying still work.",
                "Retry",
                Retry,
            ),
            Profile::Storage => (
                "Local storage unavailable",
                "Bedboard couldn’t save request usage. Check the data folder.",
                "Retry",
                Retry,
            ),
            Profile::Error => (
                "Incomplete response",
                "Hypixel didn’t return a readable player profile.",
                "Retry",
                Retry,
            ),
            Profile::Rejected => (
                "API key expired or rejected",
                "Replace the key in Settings to use live stats.",
                "API settings",
                Action::Settings(Menu::Api),
            ),
            _ if Key => (
                "Development access",
                "Live stats require a key for a project you develop.",
                "API settings",
                Action::Settings(Menu::Api),
            ),
            _ => (
                "Ready to look up",
                "This tab opened without sending a request to Hypixel.",
                "Load stats",
                Action::Load,
            ),
        };
        let (Y, Span, Saved) = self.BeginBody(M, Top, W - M, 150);
        let CenterX = M + Span / 2;
        let CenterY = Y + ((self.Height - Top - 36 - 150) / 2).max(0);
        self.Box(R(M, Y + 1, Span, 1), self.S.Line());
        self.Icon(
            if Key && !T.Data.CanRetry() {
                Icon::Key
            } else {
                Icon::Chart
            },
            CenterX - 12,
            CenterY + 6,
            24,
            P.Focus,
        );
        self.Text(R(M, CenterY + 34, Span, 35), Headline, Heading, P.Text, Center);
        self.Text(R(M, CenterY + 68, Span, 24), Detail, Small, P.Muted, Center);
        if !Button.is_empty() {
            self.Button(
                R(CenterX - 70, CenterY + 104, 140, 36),
                Button,
                None,
                Go,
                ButtonRole::Primary,
                true,
            );
        }
        self.EndBody(Saved);
    }

    fn Footer(&mut self) {
        let P = self.S.P;
        let W = self.Width;
        let Y = self.Height - 36;
        let B = self.B;
        self.Box(R(0, Y, W, 36), P.Surface);
        self.Box(R(0, Y, W, 1), self.S.Line());
        let (Status, Color) = match B.Match.State {
            Phase::Offline => ("Companion offline", P.Muted),
            Phase::Demo => ("Preview · Sample players", self.S.Warm()),
            Phase::Unavailable => ("Link unavailable", self.S.Warm()),
            _ => ("Companion connected", self.S.Good()),
        };
        let M = self.Metrics.Margin;
        let Span = if W > 620 { 200 } else { 162 };
        if B.Menu == Some(Menu::Library) {
            let Message = if B.Demo() {
                "Preview · Sample data only"
            } else if B.SavedUnreadable {
                "Saved data unreadable · Changes are temporary"
            } else if B.SavedError {
                "Changes could not be saved"
            } else {
                "Saved on this PC"
            };
            let Tone = if B.Demo() || B.SavedError || B.SavedUnreadable {
                self.S.Warm()
            } else {
                self.S.Good()
            };
            self.Dot(M, Y + 15, 7, Tone);
            self.Text(
                R(M + 16, Y + 1, W - 2 * M - 16, 34),
                B.Notice.as_deref().unwrap_or(Message),
                Small,
                P.Muted,
                Start,
            );
            return;
        }
        if B.Demo() && B.Menu.is_none() {
            self.TextLink(R(W - 111, Y + 2, 100, 32), "End preview", Action::Preview);
            if B.Notice.is_none() {
                self.TextLink(R(W - 236, Y + 2, 118, 32), "Test death", Action::Simulate(true));
                self.TextLink(R(W - 316, Y + 2, 80, 32), "Test kill", Action::Simulate(false));
            }
        } else if B.Menu != Some(Menu::Api)
            && (B.Menu.is_some() || B.Match.State == Phase::Playing || B.Active.is_some() || !B.NeedsKey())
        {
            let Label = if HOSTED {
                B.Health.Account.Label()
            } else if !DEVELOPMENT_API {
                "Local mode"
            } else if B.Health.Until > Now() {
                "API cooling down"
            } else {
                match B.Health.State {
                    KeyState::Missing => "Developer API",
                    KeyState::Stored => "Key saved",
                    KeyState::Accepted => "API connected",
                    KeyState::Rejected | KeyState::Unreadable => "Check API key",
                }
            };
            self.Text(R(W - Span, Y + 2, Span - M, 32), Label, Strong, P.Focus, End);
            self.Hit(
                R(W - Span + 10, Y + 2, Span - 16, 32),
                Action::Settings(Menu::Api),
                Label,
            );
        }
        if let Some(Note) = &B.Notice {
            self.Text(R(M, Y + 1, W - M - Span, 34), Note, Strong, P.Text, Start);
            return;
        }
        if B.Menu.is_none() {
            if let Some(Action::Open(Id)) = self.Hot {
                if let Some(Ply) = B.Match.Players.iter().find(|P| P.Identity() == *Id) {
                    let Tip = if let Some(Mode) = B.FlagMode(Ply) {
                        format!("   ·   Unusual {Mode} stats")
                    } else if Ply.Eliminated {
                        "   ·   Eliminated".to_string()
                    } else if B.Settings.RightClick {
                        "   ·   Right-click to copy".to_string()
                    } else {
                        String::new()
                    };
                    let Team = if Ply.Side().is_empty() {
                        String::new()
                    } else {
                        format!("   ·   {} team", Ply.Side())
                    };
                    let Room = W - M - if B.Demo() { 325 } else { Span };
                    let mut Label = format!("{}{Team}{Tip}", Id.Name);
                    let Hint = "   ·   Ctrl+click to save";
                    if self.Measure(&Label, Small) + self.Measure(Hint, Small) <= Room {
                        Label.push_str(Hint);
                    }
                    self.Text(R(M, Y + 1, Room, 34), &Label, Small, P.Text, Start);
                    return;
                }
            }
        }
        self.Dot(M, Y + 15, 7, Color);
        self.Text(R(M + 15, Y + 1, W - M - Span - 15, 34), Status, Small, P.Muted, Start);
    }
}

impl Page<'_> {
    fn Settings(&mut self, Section: Menu) {
        let P = self.S.P;
        let W = self.Width;
        let M = self.Metrics.Margin;
        let Wide = W >= 722;
        let Nav = [
            (Menu::Layout, if Wide { "Appearance" } else { "Layout" }, Icon::Grid),
            (Menu::Events, if Wide { "Match & tabs" } else { "Match" }, Icon::Swords),
            (Menu::Clipboard, "Clipboard", Icon::Copy),
            (Menu::Flags, if Wide { "Stats flags" } else { "Flags" }, Icon::Flag),
            (
                Menu::Api,
                if HOSTED {
                    "Account"
                } else if DEVELOPMENT_API {
                    "Dev API"
                } else {
                    "API"
                },
                if HOSTED { Icon::Person } else { Icon::Key },
            ),
        ];
        let Side = if Wide { 169 } else { 0 };
        self.Box(R(0, 0, W, 56), P.Surface);
        self.Box(R(0, 55, W, 1), self.S.Line());
        self.Button(
            R(M, 11, 86, 34),
            "Back",
            Some(Icon::Left),
            Action::Back,
            ButtonRole::Neutral,
            true,
        );
        self.Text(R(119, 7, 141, 40), "Settings", Heading, P.Text, Start);
        let Status = if self.B.SettingsError {
            "Settings not saved"
        } else {
            "Changes save automatically"
        };
        self.Text(
            R(236, 8, W - 236 - M, 40),
            Status,
            Small,
            if self.B.SettingsError { self.S.Warm() } else { P.Muted },
            End,
        );
        if Wide {
            self.Box(R(Side, 56, 1, self.Height - 92), self.S.Line());
        }
        for (I, (Item, Label, Icon)) in Nav.into_iter().enumerate() {
            let Step = (W - 2 * M) / Nav.len() as i32;
            let A = if Wide {
                R(10, 72 + I as i32 * 46, Side - 20, 40)
            } else {
                R(M + I as i32 * Step, 64, Step, 36)
            };
            let Cmd = Action::Settings(Item);
            let Selected = Item == Section;
            let Hover = self.Hot == Some(&Cmd);
            let Ink = if Selected || Hover { P.SelectionText } else { P.Muted };
            if Selected || Hover {
                self.Panel(A, P.Selection, P.Selection, 5);
            }
            if Selected && Wide {
                self.Box(R(A.X, A.Y + 8, 3, A.H - 16), P.Focus);
            }
            let WithIcon = Wide || Step >= 148;
            let StartX = if WithIcon { A.X + 38 } else { A.X + 3 };
            if WithIcon {
                self.Icon(
                    Icon,
                    A.X + 13,
                    A.Y + (A.H - 16) / 2,
                    16,
                    if Selected && !P.HighContrast { P.Focus } else { Ink },
                );
            }
            self.Text(
                R(StartX, A.Y, A.End() - StartX - 3, A.H),
                Label,
                Strong,
                Ink,
                if WithIcon { Start } else { Center },
            );
            self.Hit(
                A,
                Cmd,
                format!("{Label} settings{}", if Selected { ", selected" } else { "" }),
            );
        }
        let X = Side + if Wide { 20 } else { M };
        let Top = if Wide { 66 } else { 109 };
        let Right = W - M;
        let C = self.B.Settings;
        let Header = match Section {
            Menu::Library => return,
            Menu::Layout => "Match grid",
            Menu::Events => "Match & tabs",
            Menu::Clipboard => "Copy to clipboard",
            Menu::Flags => "Unusual stats",
            Menu::Api => {
                if HOSTED {
                    "Minecraft account"
                } else if DEVELOPMENT_API {
                    "Developer API"
                } else {
                    "API access"
                }
            }
        };
        let Subtitle = match Section {
            Menu::Library => return,
            Menu::Layout => "The grid uses fewer columns when space is limited.",
            Menu::Events => "New tabs stay in the background. Show tab selects it in Bedboard.",
            Menu::Clipboard => "Automatic copying replaces your clipboard. It never types in chat.",
            Menu::Flags => {
                if STATS {
                    "Compare the selected mode for an open profile."
                } else {
                    "Try these settings on the sample profiles in Preview match."
                }
            }
            Menu::Api => {
                if HOSTED && self.B.Health.Account == crate::Service::Account::Waiting {
                    "Press your Bedboard pairing key in Minecraft."
                } else if HOSTED {
                    "Optional sign-in for Bed Wars statistics."
                } else if DEVELOPMENT_API {
                    "Development only. Use a key solely for a project you develop."
                } else {
                    "Bedboard runs locally. There is no hosted stats service."
                }
            }
        };
        let K: &[(Choice, &str, &str)] = match Section {
            Menu::Library => return,
            Menu::Layout => &[
                (Choice::Theme, "Theme", ""),
                (Choice::Density, "Tile size", ""),
                (Choice::Columns, "Columns", ""),
                (Choice::Order, "Sort players by", ""),
                (Choice::FinalsLast, "Move eliminated players to the bottom", ""),
                (Choice::ShowSelf, "Show my tile", ""),
                (
                    Choice::ShowDeparted,
                    "Keep disconnected players",
                    "Confirmed final deaths always stay visible as Out.",
                ),
                (Choice::Topmost, "Always on top", ""),
                (Choice::Remember, "Remember window size and position", ""),
            ],
            Menu::Events => &[
                (
                    Choice::AutoLaunch,
                    "Open Bedboard when I join Hypixel",
                    "Opens once per connection and leaves Minecraft in focus.",
                ),
                (Choice::OnDeath, "When I die", ""),
                (Choice::OnKill, "When I get a kill", ""),
                (
                    Choice::GameCache,
                    "Cache games",
                    "Choose how many summaries to keep in Saved → Games.",
                ),
                (
                    Choice::FinalOnly,
                    "Final kills only",
                    "Applies to automatic tabs, pop-ups and name copying.",
                ),
                (
                    Choice::Popup,
                    "Show a corner pop-up",
                    "For enabled tab events. Never takes keyboard focus.",
                ),
                (
                    Choice::CloseTabs,
                    "Close player tabs at match end",
                    "Also applies when you leave or switch games.",
                ),
                (
                    Choice::OpenMatch,
                    "Show the grid at match start",
                    "Leaves Settings open if you’re editing preferences.",
                ),
            ],
            Menu::Clipboard => &[
                (
                    Choice::CopyKiller,
                    "Copy my killer’s name",
                    "After an attributed death.",
                ),
                (
                    Choice::CopyVictim,
                    "Copy the name of a player I kill",
                    "After a credited kill.",
                ),
                (Choice::RightClick, "Right-click a tile to copy its name", ""),
                (Choice::Format, "Stats format", ""),
                (
                    Choice::ValueOnly,
                    "Copy only the value",
                    "Omit labels and digit grouping for individual stats.",
                ),
            ],
            Menu::Flags => &[
                (
                    Choice::Flags,
                    "Flag unusually high stats",
                    "Select Compare stats or the flag on a player tab for details.",
                ),
                (
                    Choice::GridFlags,
                    "Show flags on Match and Team",
                    "Flagged names turn yellow while their tabs are open.",
                ),
                (
                    Choice::MinGames,
                    "Minimum games",
                    "Applies to the selected mode. Small samples get no flag.",
                ),
                (
                    Choice::Needed,
                    "Unusual groups",
                    "Final K/D, K/D, beds and wins. Win rate and W/L count once.",
                ),
                (
                    Choice::BedLimit,
                    "Bed ratio cutoff",
                    "By mode uses 4 for Solo, 3 for Doubles or Overall, 2 for 3s and 4s.",
                ),
            ],
            Menu::Api => &[],
        };
        let Heights: Vec<i32> = K
            .iter()
            .map(|(Option, _, Note)| {
                if Note.is_empty() {
                    48
                } else if Option.Options().is_empty() {
                    62
                } else {
                    72
                }
            })
            .collect();
        let Extra = if Section == Menu::Clipboard {
            99
        } else if Section == Menu::Flags {
            69
        } else if Section == Menu::Events {
            6
        } else {
            12
        };
        let Content = if Section == Menu::Api {
            if HOSTED && self.BackupVisible() {
                678
            } else if HOSTED {
                458
            } else if DEVELOPMENT_API {
                474
            } else {
                212
            }
        } else {
            69 + Heights.iter().sum::<i32>() + Extra
        };
        let (Base, Width, Saved) = self.BeginBody(X, Top, Right, Content);
        self.Text(R(X, Base, Width, 33), Header, Heading, P.Text, Start);
        self.Text(R(X, Base + 31, Width, 25), Subtitle, Small, P.Muted, Start);
        let mut Y = Base + 66;
        if Section == Menu::Api {
            self.Api(X, Y, Width);
        } else {
            let BoxHeight = Heights.iter().sum::<i32>();
            self.Panel(R(X, Y, Width, BoxHeight), P.Surface, self.S.Line(), 6);
            for (I, (&(Option, Label, Description), H)) in K.iter().zip(Heights).enumerate() {
                let Row = R(X, Y, Width, H);
                if I != 0 {
                    self.Box(R(X + 14, Y, Width - 28, 1), self.S.Line());
                }
                self.Option(Row, Option, Label, Description);
                Y += H;
            }
            if Section == Menu::Flags {
                self.Icon(Icon::Flag, X + 1, Y + 16, 16, self.S.Warm());
                self.Text(
                    R(X + 25, Y + 10, Width - 25, 27),
                    "High stats alone cannot establish cheating.",
                    Strong,
                    P.Text,
                    Start,
                );
                self.Text(
                    R(X, Y + 36, Width, 24),
                    "Min. 50 final kills + deaths, 100 kills + deaths, 30 beds broken + lost.",
                    Small,
                    P.Muted,
                    Start,
                );
            } else if Section == Menu::Clipboard {
                let Example = match C.Format {
                    1 => "CloudJune [302★] · Solo    /    Final K/D 3.64    /    Wins 790",
                    2 => "Player,Mode,Level,Final K/D,Win / loss,…",
                    _ => "CloudJune [302★] · Solo · Final K/D 3.64 · Wins 790 · …",
                };
                self.Text(R(X, Y + 10, Width, 28), "Copy stats preview", Strong, P.Text, Start);
                self.Text(R(X, Y + 38, Width, 22), Example, Small, P.Muted, Start);
                if C.FinalOnly && (C.CopyKiller || C.CopyVictim) {
                    self.Text(
                        R(X, Y + 62, Width, 22),
                        "Final kills only is enabled in Match & tabs.",
                        Small,
                        self.S.Warm(),
                        Start,
                    );
                }
            }
        }
        self.EndBody(Saved);
    }

    fn Option(&mut self, A: Rect, Key: Choice, Label: &str, Detail: &str) {
        let P = self.S.P;
        if Key == Choice::GameCache {
            if let Some(Confirm::Reduce(Index)) = &self.B.Confirmation {
                let Limit = crate::Config::GAME_LIMITS[*Index];
                let Count = self.B.Saved.Games.len().saturating_sub(Limit);
                self.ConfirmRow(
                    A.X + 14,
                    A.Y + 7,
                    A.W - 28,
                    &format!("Keep only the last {Limit} games?"),
                    "Keep",
                );
                self.Text(
                    R(A.X + 14, A.Y + 40, A.W - 28, 24),
                    &format!(
                        "{} removes {} from your game cache.",
                        if self.B.Demo() { "The next match" } else { "This change" },
                        crate::Saved::Amount(Count as u32, "older game")
                    ),
                    Small,
                    P.Muted,
                    Start,
                );
                return;
            }
        }
        let C = self.B.Settings;
        let Enabled = Key.Enabled(C);
        let Current = C.Selected(Key);
        let Items = Key.Options();
        let TitleColor = if Enabled { P.Text } else { P.Muted };
        let Left = A.X + 14;
        let EndX = A.End() - 14;
        if Items.is_empty() {
            let Cmd = Action::Choice(Key, 1 - Current);
            let Top = A.Y + (A.H - 22) / 2;
            let Hover = Enabled && self.Hot == Some(&Cmd);
            let Active = Current == 1;
            let Fill = if !Enabled {
                self.S.Line()
            } else if Active {
                P.Primary
            } else {
                self.S.Fill(P.Surface, P.Border, 65)
            };
            let Fill = if P.HighContrast && Active { P.Selection } else { Fill };
            let Ring = if Hover {
                P.Focus
            } else if P.HighContrast {
                P.Border
            } else {
                Fill
            };
            self.Panel(R(EndX - 40, Top, 40, 22), Fill, Ring, 11);
            self.Dot(
                EndX - if Active { 19 } else { 37 },
                Top + 3,
                16,
                if !Enabled {
                    P.Muted
                } else if P.HighContrast {
                    if Active {
                        P.SelectionText
                    } else {
                        P.Text
                    }
                } else {
                    P.OnPrimary
                },
            );
            let H = if Detail.is_empty() { A.H } else { 28 };
            self.Text(
                R(Left, A.Y + if Detail.is_empty() { 0 } else { 6 }, A.W - 84, H),
                Label,
                Bold,
                TitleColor,
                Start,
            );
            if !Detail.is_empty() {
                self.Text(R(Left, A.Y + 31, A.W - 81, 24), Detail, Small, P.Muted, Start);
            }
            if Enabled {
                self.Hit(
                    A.Inset(2),
                    Cmd,
                    format!("{Label}, {}", if Active { "on" } else { "off" }),
                );
            }
        } else {
            let Step = if Key == Choice::GameCache {
                51
            } else if Key == Choice::Columns {
                43
            } else if Key == Choice::MinGames {
                64
            } else if Items.len() == 2 {
                100
            } else {
                85
            };
            let ChoiceW = Step * Items.len() as i32;
            let LeftEdge = EndX - ChoiceW;
            let Top = if Detail.is_empty() {
                A.Y + (A.H - 32) / 2
            } else {
                A.Y + 8
            };
            self.Text(R(Left, Top, LeftEdge - Left - 5, 32), Label, Bold, TitleColor, Start);
            if !Detail.is_empty() {
                self.Text(R(Left, A.Y + 40, A.W - 28, 24), Detail, Small, P.Muted, Start);
            }
            self.Panel(
                R(LeftEdge - 2, Top - 2, ChoiceW + 4, 36),
                P.Background,
                self.S.Line(),
                5,
            );
            for (I, Text) in Items.iter().enumerate() {
                let Area = R(LeftEdge + I as i32 * Step, Top, Step, 32);
                let Cmd = Action::Choice(Key, I);
                let Chosen = I == Current;
                let Hover = Enabled && self.Hot == Some(&Cmd);
                if Chosen || Hover {
                    self.Panel(Area, P.Selection, if Hover { P.Focus } else { P.Selection }, 4);
                }
                let Ink = if Enabled && (Chosen || Hover) {
                    P.SelectionText
                } else {
                    P.Muted
                };
                self.Text(Area, Text, if Chosen { Strong } else { Small }, Ink, Center);
                if Enabled {
                    self.Hit(
                        Area,
                        Cmd,
                        format!("{Label}, {Text}{}", if Chosen { ", selected" } else { "" }),
                    );
                }
            }
        }
    }

    fn Api(&mut self, X: i32, Y: i32, W: i32) {
        if HOSTED {
            return self.AccountPanel(X, Y, W);
        }
        let B = self.B;
        let P = self.S.P;
        let Health = B.Health;
        let Inner = W - 32;
        let Left = X + 16;
        if !DEVELOPMENT_API {
            self.Panel(R(X, Y, W, 135), P.Surface, self.S.Line(), 6);
            self.Icon(Icon::Key, Left, Y + 18, 16, P.Focus);
            self.Text(
                R(Left + 26, Y + 10, Inner - 26, 32),
                "No API key included",
                Bold,
                P.Text,
                Start,
            );
            for (I, Line) in [
                "The key setting is for development builds only.",
                "Your roster, match counters and saved games work locally.",
                "Preview match uses sample data to show lifetime stats.",
            ]
            .iter()
            .enumerate()
            {
                self.Text(R(Left, Y + 45 + I as i32 * 24, Inner, 24), Line, Small, P.Muted, Start);
            }
            return;
        }
        let Cool = Health.Until.saturating_sub(Now());
        let Tint = if B.NeedsKey() || Cool > 0 {
            self.S.Warm()
        } else {
            self.S.Good()
        };
        self.Panel(R(X, Y, W, 168), P.Surface, self.S.Line(), 6);
        self.Icon(Icon::Key, Left, Y + 19, 16, P.Focus);
        self.Text(R(Left + 26, Y + 10, 146, 32), "Development key", Bold, P.Text, Start);
        let Status = if Cool > 0 {
            format!("Cooldown · {Cool}s")
        } else {
            Health.State.Label().to_string()
        };
        self.Text(R(Left + 169, Y + 10, Inner - 169, 32), &Status, Strong, Tint, End);
        let Existing = Health.State != KeyState::Missing;
        let Field = R(Left, Y + 51, Inner - 111, 36);
        self.Panel(Field, P.Surface, P.Border, 5);
        let Edit = R(Field.X + 9, Field.Y + 7, Field.W - 18, 22);
        self.Text(
            Edit,
            if Existing {
                "Paste a replacement key"
            } else {
                "Development key"
            },
            Small,
            P.Muted,
            Start,
        );
        if Edit.Clip(self.Clip) == Some(Edit) {
            self.Edit = Some((Field::Key, Edit));
        }
        self.Button(
            R(Field.End() + 8, Field.Y, 103, 36),
            if B.SavingKey {
                "Saving…"
            } else if Existing {
                "Replace"
            } else {
                "Save key"
            },
            None,
            Action::SaveKey,
            ButtonRole::Primary,
            !B.SavingKey && self.Edit.is_some(),
        );
        self.Text(
            R(Left, Y + 95, Inner, 24),
            "Windows protects the key for your user account.",
            Small,
            P.Muted,
            Start,
        );
        if B.Confirmation == Some(Confirm::Forget) {
            self.ConfirmRow(Left, Y + 124, Inner, "Remove the saved key?", "Remove");
        } else if Existing {
            self.TextLink(R(Left - 5, Y + 123, 106, 32), "Remove key", Action::Forget);
        } else {
            self.Text(
                R(Left, Y + 120, Inner, 27),
                "It’s checked on your first uncached lookup.",
                Small,
                P.Muted,
                Start,
            );
        }
        let Y = Y + 181;
        self.Panel(R(X, Y, W, 160), P.Surface, self.S.Line(), 6);
        self.Text(R(Left, Y + 8, 145, 32), "API requests", Bold, P.Text, Start);
        self.Text(
            R(Left + 130, Y + 8, Inner - 130, 32),
            &format!("{} / 300 in 5 min", Health.Used),
            Strong,
            P.Text,
            End,
        );
        self.Panel(R(Left, Y + 47, Inner, 6), self.S.Line(), self.S.Line(), 3);
        let Length = Inner * Health.Used.min(300) as i32 / 300;
        if Length > 0 {
            self.Box(R(Left, Y + 47, Length, 6), P.Focus);
        }
        self.Text(
            R(Left, Y + 59, Inner, 25),
            &format!(
                "{} today (UTC)   ·   {} in 30 days",
                Group(Health.Today.into()),
                Group(Health.Month.into())
            ),
            Small,
            P.Text,
            Start,
        );
        let Y = Y + 24;
        self.Text(
            R(Left, Y + 59, Inner, 25),
            &format!("{} cached profiles · Reused for 4 hours", Health.Cached),
            Small,
            P.Muted,
            Start,
        );
        if B.Confirmation == Some(Confirm::Clear) {
            self.ConfirmRow(Left, Y + 91, Inner, "Clear saved stats and open views?", "Clear");
        } else {
            self.Button(
                R(Left, Y + 91, 118, 32),
                "Clear cache",
                None,
                Action::ClearCache,
                ButtonRole::Neutral,
                Health.Cached > 0,
            );
        }
        self.Text(
            R(X, Y + 144, W, 22),
            "No background player lookups. Your key stays out of Minecraft.",
            Small,
            P.Muted,
            Start,
        );
        self.Text(
            R(X, Y + 166, W, 22),
            "Independent project. Not affiliated with or endorsed by Hypixel.",
            Small,
            P.Muted,
            Start,
        );
    }
    fn ConfirmRow(&mut self, X: i32, Y: i32, W: i32, Question: &str, Yes: &str) {
        self.Text(R(X, Y, W - 176, 32), Question, Small, self.S.P.Text, Start);
        self.Button(
            R(X + W - 167, Y, 76, 32),
            "Cancel",
            None,
            Action::Cancel,
            ButtonRole::Neutral,
            true,
        );
        self.Button(
            R(X + W - 83, Y, 83, 32),
            Yes,
            None,
            Action::Confirm,
            ButtonRole::Destructive,
            true,
        );
    }
}
