use super::*;
use crate::{
    Protocol::TEAMS,
    Saved::{End as GameEnd, Game, Section},
};

impl Page<'_> {
    pub(super) fn Library(&mut self) {
        let P = self.S.P;
        let M = self.Metrics.Margin;
        let W = self.Width;
        let B = self.B;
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
        self.Text(R(M + 103, 7, 112, 40), "Saved", Heading, P.Text, Start);
        let Step = if W < 620 { 118 } else { 138 };
        let Left = W - M - 2 * Step;
        self.Panel(R(Left - 2, 9, 2 * Step + 4, 38), P.Background, self.S.Line(), 5);
        let Data = B.Library();
        for (I, (Page, Name, N)) in [
            (Section::Games, "Games", Data.Games.len()),
            (Section::Players, "Players", Data.Players.len()),
        ]
        .into_iter()
        .enumerate()
        {
            let Area = R(Left + I as i32 * Step, 11, Step, 34);
            let Selected = (B.Shelf == Section::Players) == (Page == Section::Players);
            let Cmd = Action::Shelf(Page);
            let Hover = self.Hot == Some(&Cmd);
            if Selected || Hover {
                self.Panel(Area, P.Selection, if Hover { P.Focus } else { P.Selection }, 4);
            }
            let Label = format!("{Name}  {N}");
            self.Text(
                Area,
                &Label,
                Strong,
                if Selected || Hover { P.SelectionText } else { P.Muted },
                Center,
            );
            self.Hit(
                Area,
                Cmd,
                format!("{Name}, {N} saved{}", if Selected { ", selected" } else { "" }),
            );
        }
        match B.Shelf {
            Section::Players => self.Bookmarks(),
            Section::Detail(Id) => {
                if let Some(G) = Data.Game(Id) {
                    self.Detail(G)
                } else {
                    self.Games()
                }
            }
            Section::Games => self.Games(),
        }
    }

    fn EmptySaved(&self, Top: i32, Symbol: Icon, TitleText: &str, Detail: &str) {
        let P = self.S.P;
        let W = self.Width;
        let Y = Top + ((self.Height - 36 - Top - 105) / 2).max(6);
        self.Icon(Symbol, W / 2 - 13, Y, 26, self.S.Warm());
        self.Text(R(16, Y + 32, W - 32, 32), TitleText, Heading, P.Text, Center);
        self.Text(R(16, Y + 65, W - 32, 26), Detail, Small, P.Muted, Center);
    }

    fn Games(&mut self) {
        let B = self.B;
        let Data = B.Library();
        let P = self.S.P;
        let M = self.Metrics.Margin;
        let W = self.Width;
        let Options = R(M, 70, W - 2 * M, 72);
        self.Panel(Options, P.Surface, self.S.Line(), 6);
        self.Option(
            Options,
            Choice::GameCache,
            "Cache games",
            "Choose how many games to keep. Off pauses saving.",
        );
        if Data.Games.is_empty() {
            if B.Settings.GameCache == 0 {
                self.EmptySaved(
                    149,
                    Icon::Grid,
                    "Game cache is off",
                    "Pick a limit above to save a summary after each match.",
                );
            } else {
                self.EmptySaved(
                    149,
                    Icon::Grid,
                    "No games saved yet",
                    "Your next Bed Wars game will appear here when it ends.",
                );
            }
            return;
        }
        if B.Confirmation == Some(Confirm::Games) {
            self.ConfirmRow(M, 152, W - 2 * M, "Clear every cached game?", "Clear");
        } else {
            self.Text(
                R(M, 149, W - 2 * M - 115, 38),
                if B.Demo() { "Sample games" } else { "Recent games" },
                Bold,
                P.Text,
                Start,
            );
            self.TextLink(
                R(W - M - 103, 152, 103, 32),
                "Clear games",
                Action::Delete(Confirm::Games),
            );
        }
        let (Y, Span, Saved) = self.BeginBody(M, 193, W - M, Data.Games.len() as i32 * 84 + 4);
        for (I, G) in Data.Games.iter().enumerate() {
            let Area = R(M, Y + I as i32 * 84, Span, 76);
            if self.Clip.Clip(Area).is_none() {
                continue;
            }
            let Cmd = Action::Shelf(Section::Detail(G.Id));
            let Hot = self.Hot == Some(&Cmd);
            let Fill = if Hot { P.Selection } else { P.Surface };
            let Ink = if Hot { P.SelectionText } else { P.Text };
            let Sub = if Hot { P.SelectionText } else { P.Muted };
            self.Panel(Area, Fill, if Hot { P.Focus } else { self.S.Line() }, 6);
            let Tone = G.Local.map(|Team| self.S.Team(Team)).unwrap_or(P.Focus);
            self.Box(R(M, Area.Y + 12, 3, 52), Tone);
            let X = M + 16;
            let Wide = Span >= 605;
            let InfoWidth = Span - if Wide { 351 } else { 196 };
            self.Text(R(X, Area.Y + 9, InfoWidth, 28), &G.Label(), Bold, Ink, Start);
            self.Text(
                R(X, Area.Y + 36, InfoWidth, 27),
                &format!("{}  ·  {}", G.Date(), G.Duration()),
                Small,
                Sub,
                Start,
            );
            if Wide {
                let Score = Area.End() - 324;
                self.Text(
                    R(Score, Area.Y + 9, 176, 28),
                    &format!(
                        "{}  ·  {}",
                        crate::Saved::Amount(G.Kills, "kill"),
                        crate::Saved::Amount(G.Finals, "final")
                    ),
                    Strong,
                    Ink,
                    Start,
                );
                self.Text(R(Score, Area.Y + 36, 176, 27), &G.BedsLabel(), Small, Sub, Start);
            }
            self.Text(
                R(Area.End() - 164, Area.Y + 9, 124, 28),
                G.End.Label(),
                Strong,
                if Hot {
                    Ink
                } else if G.End == GameEnd::Finished {
                    self.S.Good()
                } else {
                    self.S.Warm()
                },
                End,
            );
            self.Text(
                R(Area.End() - 164, Area.Y + 36, 124, 27),
                &crate::Saved::Amount(G.Total(), "player"),
                Small,
                Sub,
                End,
            );
            self.Icon(Icon::Right, Area.End() - 28, Area.Y + 30, 16, Sub);
            self.Hit(
                Area,
                Cmd,
                format!("Open {}, {}, {}", G.Label(), G.Date(), G.End.Label()),
            );
        }
        self.EndBody(Saved);
    }

    fn Detail(&mut self, G: &Game) {
        let P = self.S.P;
        let M = self.Metrics.Margin;
        let W = self.Width;
        let Teams: Vec<_> = G.Teams.iter().enumerate().filter(|(_, T)| T.Size > 0).collect();
        let Cols = if W >= 690 { 2 } else { 1 };
        let Rows = (Teams.len() as i32 + Cols - 1) / Cols;
        let (Y, Width, Saved) = self.BeginBody(M, 64, W - M, 251 + Rows * 56);
        let Right = M + Width;
        if self.B.Confirmation == Some(Confirm::Game(G.Id)) {
            self.ConfirmRow(M, Y + 2, Width, "Remove this game?", "Remove");
        } else {
            self.Text(R(M, Y, Width - 181, 38), &G.Label(), Heading, P.Text, Start);
            self.Button(
                R(Right - 174, Y + 2, 130, 34),
                "Copy game",
                Some(Icon::Copy),
                Action::CopyGame(G.Id),
                ButtonRole::Neutral,
                true,
            );
            self.Ghost(
                R(Right - 38, Y + 2, 38, 34),
                Icon::Trash,
                "Remove this game",
                Action::Delete(Confirm::Game(G.Id)),
                true,
            );
        }
        let Status = format!("{}  ·  {}  ·  {}", G.Date(), G.Duration(), G.End.Label());
        self.Text(R(M, Y + 39, Width, 24), &Status, Small, P.Muted, Start);
        let Gap = 8;
        for (I, (Text, Value, Symbol, Color)) in [
            (
                "Kills",
                G.Kills.to_string(),
                Icon::Swords,
                self.S.Accent(0x83c3ff, 0x135eaa),
            ),
            ("Final kills", G.Finals.to_string(), Icon::Bolt, self.S.Warm()),
            (
                "Deaths",
                G.Deaths.to_string(),
                Icon::Heart,
                self.S.Accent(0xff9094, 0xb9364a),
            ),
            ("Beds", G.BedText(), Icon::Flag, self.S.Good()),
        ]
        .into_iter()
        .enumerate()
        {
            let X = M + (Width + Gap) * I as i32 / 4;
            let A = R(X, Y + 74, M + (Width + Gap) * (I + 1) as i32 / 4 - X - Gap, 67);
            self.Panel(
                A,
                self.S.Fill(P.Surface, Color, 6),
                self.S.Fill(self.S.Line(), Color, 25),
                6,
            );
            self.Icon(Symbol, X + 10, A.Y + 9, 15, Color);
            self.Text(R(X + 30, A.Y + 3, A.W - 33, 26), Text, Small, P.Muted, Start);
            self.Text(R(X + 10, A.Y + 27, A.W - 16, 33), &Value, Number, P.Text, Start);
        }
        self.Text(
            R(M, Y + 145, Width, 24),
            "Your totals from the sidebar and chat. Deaths count credited kills only.",
            Small,
            P.Muted,
            Start,
        );
        self.Text(R(M, Y + 179, Width - 194, 30), "Teams", Bold, P.Text, Start);
        self.Text(
            R(Right - 194, Y + 179, 194, 30),
            &format!("{} players  ·  {} out", G.Total(), G.Eliminations()),
            Small,
            P.Muted,
            End,
        );
        for (I, (Team, Stats)) in Teams.into_iter().enumerate() {
            let Col = I as i32 % Cols;
            let X = M + (Width + Gap) * Col / Cols;
            let A = R(
                X,
                Y + 217 + (I as i32 / Cols) * 56,
                M + (Width + Gap) * (Col + 1) / Cols - X - Gap,
                48,
            );
            if A.Clip(self.Clip).is_none() {
                continue;
            }
            let Color = self.S.Team(Team);
            let Name = if TEAMS[Team].is_empty() { "Other" } else { TEAMS[Team] };
            let Label = if G.Local == Some(Team) {
                format!("{Name} · You")
            } else {
                Name.to_owned()
            };
            self.Panel(
                A,
                self.S.Fill(P.Surface, Color, 4),
                self.S.Fill(self.S.Line(), Color, 18),
                5,
            );
            self.Dot(X + 12, A.Y + 20, 8, Color);
            self.Text(R(X + 28, A.Y, A.W - 209, A.H), &Label, Strong, Color, Start);
            self.Text(
                R(A.End() - 184, A.Y, 172, A.H),
                &format!("{} in  ·  {} out  ·  {} left", Stats.Active(), Stats.Out, Stats.Left),
                Small,
                P.Text,
                End,
            );
        }
        self.Text(
            R(M, Y + 218 + Rows * 56, Width, 24),
            if G.Out {
                "You were eliminated. Only team totals are kept."
            } else {
                "Team totals reflect the last visible roster."
            },
            Small,
            P.Muted,
            Start,
        );
        self.EndBody(Saved);
    }

    fn Bookmarks(&mut self) {
        let P = self.S.P;
        let B = self.B;
        let Data = B.Library();
        let M = self.Metrics.Margin;
        let W = self.Width;
        if let Some(Confirm::Player(Id)) = &B.Confirmation {
            self.ConfirmRow(M, 69, W - 2 * M, &format!("Remove {}?", Id.Name), "Remove");
        } else {
            self.Text(R(M, 65, W - 2 * M - 204, 33), "Saved players", Heading, P.Text, Start);
            if !Data.Players.is_empty() || !B.PlayerFilter.is_empty() {
                let Filter = R(W - M - 194, 66, 194, 34);
                self.Panel(Filter, P.Surface, self.S.Line(), 5);
                self.Icon(Icon::Search, Filter.X + 11, 76, 15, P.Muted);
                let Edit = R(
                    Filter.X + 34,
                    72,
                    Filter.W - 40 - if B.PlayerFilter.is_empty() { 0 } else { 24 },
                    22,
                );
                self.Edit = Some((Field::Bookmarks, Edit));
                if B.PlayerFilter.is_empty() {
                    self.Text(Edit, "Find a saved player", Small, P.Muted, Start);
                } else {
                    self.Text(Edit, &B.PlayerFilter, Small, P.Text, Start);
                    self.Ghost(
                        R(Filter.End() - 30, 67, 29, 32),
                        Icon::Close,
                        "Clear player filter",
                        Action::ClearBookmarks,
                        true,
                    );
                }
            }
        }
        self.Text(
            R(M, 101, W - 2 * M, 24),
            "Select a name to open a profile. Bookmarks stay on this PC.",
            Small,
            P.Muted,
            Start,
        );
        if Data.Players.is_empty() {
            self.EmptySaved(
                130,
                Icon::Bookmark,
                "No saved players",
                "Open a player tab and select Save player to bookmark them.",
            );
            return;
        }
        let Visible = B.Bookmarks();
        if Visible.is_empty() {
            self.EmptySaved(
                130,
                Icon::Search,
                "No matching players",
                "Try a shorter name or clear the filter.",
            );
            return;
        }
        let (Y, Width, Saved) = self.BeginBody(M, 138, W - M, Visible.len() as i32 * 66 + 6);
        for (I, Mark) in Visible.iter().enumerate() {
            let Area = R(M, Y + I as i32 * 66, Width, 59);
            if self.Clip.Clip(Area).is_none() {
                continue;
            }
            let EndX = Area.End();
            let Cmd = Action::SavedPlayer(Mark.Who.clone());
            let Hot = self.Hot == Some(&Cmd);
            self.Panel(
                Area,
                if Hot { P.Selection } else { P.Surface },
                if Hot { P.Focus } else { self.S.Line() },
                6,
            );
            self.Face(R(M + 12, Area.Y + 11, 36, 36), &Mark.Player(), B.Demo());
            let Name = &Mark.Who.Name;
            let Size = if self.Measure(Name, Bold) > Width - 259 {
                Strong
            } else {
                Bold
            };
            self.Text(
                R(M + 62, Area.Y, Width - 257, 59),
                Name,
                Size,
                if Hot { P.SelectionText } else { P.Text },
                Start,
            );
            self.Icon(
                Icon::Right,
                EndX - 196,
                Area.Y + 22,
                15,
                if Hot { P.SelectionText } else { P.Muted },
            );
            self.Hit(R(M, Area.Y, Width - 172, 59), Cmd, format!("Open saved player {Name}"));
            self.Button(
                R(EndX - 167, Area.Y + 13, 119, 33),
                "Copy name",
                Some(Icon::Copy),
                Action::CopyName(Mark.Who.clone()),
                ButtonRole::Neutral,
                true,
            );
            self.Ghost(
                R(EndX - 43, Area.Y + 10, 37, 39),
                Icon::Trash,
                &format!("Remove {Name}"),
                Action::Delete(Confirm::Player(Mark.Who.clone())),
                true,
            );
        }
        self.EndBody(Saved);
    }
}
