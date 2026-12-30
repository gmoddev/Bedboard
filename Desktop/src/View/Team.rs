use super::*;
use crate::{Board::Tab, Protocol::TEAMS, Saved::Amount, Stats::TTL};

impl Page<'_> {
    pub(super) fn TeamTab(&mut self, X: i32, Compact: bool) -> i32 {
        let P = self.S.P;
        let Short = self.Width < 600;
        let A = R(
            X,
            4,
            if Short {
                55
            } else if Compact {
                75
            } else {
                87
            },
            40,
        );
        let Hot = self.Hot == Some(&Action::Team);
        let Selected = self.B.OnTeam();
        if Hot {
            self.Panel(A, P.Selection, P.Selection, 4);
        }
        let Ink = if Hot {
            P.SelectionText
        } else if Selected {
            P.Text
        } else {
            P.Muted
        };
        let Label = if Short {
            A
        } else {
            let Left = X + if Compact { 6 } else { 9 };
            let IconInk = if Hot && P.HighContrast {
                Ink
            } else {
                self.B
                    .MyTeam()
                    .map(|I| self.S.Team(I))
                    .unwrap_or(if Selected { P.Focus } else { Ink })
            };
            self.Icon(Icon::Team, Left, 15, 18, IconInk);
            R(Left + 19, A.Y, A.End() - Left - 22, A.H)
        };
        self.Text(
            R(Label.X, 4, Label.W, 38),
            "Team",
            if Compact { Strong } else { Bold },
            Ink,
            Center,
        );
        if Selected {
            self.Box(R(A.X + 3, 45, A.W - 6, 3), P.Focus);
        }
        self.Hit(A, Action::Team, "Team, my Bed Wars teammates (Ctrl+T)");
        A.End() + 8
    }

    pub(super) fn Team(&mut self) {
        let B = self.B;
        let Some(Side) = B.MyTeam() else {
            self.EmptyTeam(None);
            return;
        };
        let Players = B.Teammates();
        if Players.is_empty() {
            self.EmptyTeam(Some(Side));
            return;
        }
        let M = self.Metrics.Margin;
        let W = self.Width;
        let P = self.S.P;
        let Count = Players.len() as u32;
        let Active = Players.iter().filter(|P| P.Present && !P.Eliminated).count();
        let Out = Players.iter().filter(|P| P.Eliminated).count();
        let Left = Players.len() - Active - Out;
        let Color = self.S.Team(Side);
        let Label = format!("{} team", TEAMS[Side]);
        self.Icon(Icon::Team, M, 68, 24, Color);
        self.Text(R(M + 34, 58, W - 2 * M - 187, 39), &Label, Heading, P.Text, Start);
        let X = M + 45 + self.Measure(&Label, Heading);
        if X + 115 < W - M - 149 {
            self.Badge(X, 67, &Amount(Count, "teammate"), Color);
        }
        if Count > 1 {
            self.Button(
                R(W - M - 143, 62, 143, 35),
                "Copy names",
                Some(Icon::Copy),
                Action::CopyTeam,
                ButtonRole::Neutral,
                true,
            );
        }
        let Summary = format!("{Active} active   ·   {Out} out   ·   {Left} left");
        self.Text(R(M, 96, W - 2 * M, 26), &Summary, Small, P.Muted, Start);
        let Hint = if !STATS && !B.Demo() {
            "Select a name to open a profile."
        } else if W >= 658 {
            "Select a name for stats or a value to copy it."
        } else {
            "Select a name for stats."
        };
        if self.Measure(Hint, Small) + self.Measure(&Summary, Small) + 20 <= W - 2 * M {
            self.Text(R(M, 96, W - 2 * M, 26), Hint, Small, P.Muted, End);
        }
        let At = Now();
        let Rows = Players
            .iter()
            .map(|Player| {
                let T = B.ViewedProfile(Player);
                let Ready = T.is_some_and(
                    |T| matches!(T.Data,Profile::Ready(_,Stamp) if T.Demo || At.saturating_sub(Stamp) < TTL),
                );
                (*Player, T, if Ready { 128 } else { 76 })
            })
            .collect::<Vec<_>>();
        let Height = Rows.iter().map(|(_, _, H)| *H + 9).sum::<i32>() + 4;
        let (mut Y, Span, Saved) = self.BeginBody(M, 130, W - M, Height);
        for (Player, T, H) in Rows {
            let A = R(M, Y, Span, H);
            if A.Clip(self.Clip).is_some() {
                self.Teammate(A, Player, T, H > 76);
            }
            Y += H + 9;
        }
        self.EndBody(Saved);
    }

    fn Teammate(&mut self, A: Rect, Row: &Player, T: Option<&Tab>, Ready: bool) {
        let P = self.S.P;
        let Compact = A.W < 584;
        let Who = Row.Identity();
        let Open = Action::Open(Who.clone());
        let Hover = self.Hot == Some(&Open);
        let Flagged = self.B.FlagMode(Row).is_some();
        let Team = self.S.Team(Row.Team);
        let Ink = if Hover { P.SelectionText } else { P.Text };
        let Sub = if Hover { P.SelectionText } else { P.Muted };
        let (Status, StatusInk) = if Row.Eliminated {
            ("Out", self.S.Accent(0xff969b, 0xa73442))
        } else if !Row.Present {
            ("Left", P.Muted)
        } else {
            ("Active", self.S.Good())
        };
        let Fill = if Hover {
            P.Selection
        } else {
            self.S.Fill(P.Surface, Team, 3)
        };
        self.Panel(A, Fill, if Hover { P.Focus } else { self.S.Line() }, 6);
        self.Box(R(A.X, A.Y + 10, 3, A.H - 20), Team);
        let Face = if Compact { 40 } else { 48 };
        self.Face(R(A.X + 14, A.Y + (74 - Face) / 2, Face, Face), Row, self.B.Demo());
        let NameX = A.X + Face + if Compact { 24 } else { 28 };
        let StatsW = if Compact { 106 } else { 136 };
        let CopyW = if Compact { 68 } else { 132 };
        let Right = A.End() - 12;
        let SaveX = Right - StatsW - CopyW - 50;
        let NameW = SaveX - NameX - 4;
        let NameF = if self.Measure(&Row.Name, Heading) <= NameW {
            Heading
        } else if self.Measure(&Row.Name, Strong) <= NameW {
            Strong
        } else {
            Tiny
        };
        self.PlayerName(R(NameX, A.Y + 9, NameW, 29), &Row.Name, NameF, Ink, Start, Flagged);
        let Mark = if Hover && P.HighContrast { Ink } else { StatusInk };
        self.Dot(NameX, A.Y + 49, 7, Mark);
        let Label = match T {
            Some(T) if Ready => MODES[T.Mode],
            Some(T) => match T.Data {
                Profile::Missing | Profile::Rejected => {
                    if HOSTED {
                        "Pair Link"
                    } else {
                        "Key needed"
                    }
                }
                Profile::NoStats => "No stats",
                Profile::Unavailable => "Unavailable",
                Profile::Offline => "Offline",
                Profile::Limited(_) => "Cooldown",
                Profile::Ready(..) => "Expired",
                Profile::Storage | Profile::Error => "Try again",
                _ => "",
            },
            None => "",
        };
        let SubText = if Label.is_empty() {
            Status.into()
        } else {
            format!("{Status} · {Label}")
        };
        let Available = NameW - 13 - if Flagged { 21 } else { 0 };
        let Text = &SubText;
        self.Text(
            R(NameX + 13, A.Y + 40, Available, 24),
            Text,
            if self.Measure(Text, Small) > Available {
                Tiny
            } else {
                Small
            },
            Sub,
            Start,
        );
        if Flagged {
            self.Icon(
                Icon::Flag,
                SaveX - 24,
                A.Y + 45,
                14,
                if P.HighContrast { Ink } else { self.S.Warm() },
            );
        }
        self.Hit(
            R(A.X, A.Y, SaveX - A.X, 74),
            Open,
            format!(
                "Open {}, {Status}{}",
                Row.Name,
                if Flagged { ", unusual stats" } else { "" }
            ),
        );
        let Bookmarked = self.B.Library().Has(&Who);
        let Save = Action::SavePlayer(Who.clone());
        let Hot = self.Hot == Some(&Save);
        let Slot = R(SaveX, A.Y + 18, 36, 38);
        if Hot {
            self.Panel(Slot.Inset(2), P.Selection, P.Selection, 4);
        }
        self.Icon(
            if Bookmarked { Icon::Bookmarked } else { Icon::Bookmark },
            Slot.X + 10,
            Slot.Y + 11,
            16,
            if Bookmarked {
                self.S.Warm()
            } else if Hot {
                P.SelectionText
            } else {
                P.Muted
            },
        );
        self.Hit(
            Slot,
            Save,
            format!("{} {}", if Bookmarked { "Already saved" } else { "Save" }, Row.Name),
        );
        self.Button(
            R(SaveX + 41, A.Y + 20, CopyW, 34),
            if Compact { "Copy" } else { "Copy name" },
            if Compact { None } else { Some(Icon::Copy) },
            Action::CopyName(Who.clone()),
            ButtonRole::Neutral,
            true,
        );
        let Data = T.map(|T| &T.Data);
        let Cmd = Action::TeamStats(Who.clone());
        let (Text, Cmd, Enabled) = match Data {
            _ if !STATS && !self.B.Demo() => ("Profile", Action::Select(Who.clone()), true),
            _ if HOSTED && !self.B.Demo() && self.B.Health.Account != crate::Service::Account::Connected => {
                ("Account", Action::Settings(Menu::Api), true)
            }
            _ if Ready => ("Full stats", Action::Select(Who.clone()), true),
            Some(Profile::Loading) => ("Loading…", Cmd, false),
            Some(Profile::Missing | Profile::Rejected) => (
                if HOSTED { "Account" } else { "API key" },
                Action::Settings(Menu::Api),
                true,
            ),
            Some(Profile::Limited(Until)) if *Until > Now() => ("Cooldown", Action::Settings(Menu::Api), true),
            Some(P) if P.CanRetry() => ("Retry", Action::Retry(Who.clone()), true),
            _ if Row.Id.is_empty() && !self.B.Demo() => ("Check ID", Cmd, true),
            _ => ("Load stats", Cmd, true),
        };
        self.Button(
            R(Right - StatsW, A.Y + 20, StatsW, 34),
            Text,
            if Compact {
                None
            } else if !STATS && !self.B.Demo() {
                Some(Icon::Person)
            } else {
                Some(Icon::Chart)
            },
            Cmd,
            ButtonRole::Primary,
            Enabled,
        );
        if let Some(T) = T.filter(|_| Ready) {
            let Profile::Ready(Data, _) = &T.Data else { return };
            let Metrics = Data.Metrics(T.Mode);
            let Stats = [
                ("Level", Data.Level.map(Group)),
                ("Final K/D", Metrics[0].clone()),
                ("Win / loss", Metrics[1].clone()),
                ("Beds ratio", Metrics[2].clone()),
                ("Win rate", Metrics[3].clone()),
            ];
            self.Box(R(A.X + 14, A.Y + 72, A.W - 28, 1), self.S.Line());
            for (I, (Name, Value)) in Stats.iter().enumerate() {
                let X = A.X + 10 + (A.W - 20) * I as i32 / 5;
                let W = (A.W - 20) / 5;
                let V = Value.as_deref().unwrap_or("—");
                let Cmd = Action::TeamValue(Who.clone(), [16, 0, 1, 2, 3][I]);
                let Slot = R(X, A.Y + 75, W, 48);
                let Hot = Value.is_some() && self.Hot == Some(&Cmd);
                if Hot {
                    self.Panel(Slot, P.Selection, P.Selection, 4);
                }
                self.Text(
                    R(X, A.Y + 76, W, 20),
                    Name,
                    Small,
                    if Hot { P.SelectionText } else { Sub },
                    Center,
                );
                self.Text(
                    R(X, A.Y + 95, W, 26),
                    V,
                    if self.Measure(V, Bold) < W { Bold } else { Tiny },
                    if Hot { P.SelectionText } else { Ink },
                    Center,
                );
                if Value.is_some() {
                    self.Hit(Slot, Cmd, format!("Copy {} {Name}, {V}", Row.Name));
                }
            }
        }
    }

    fn EmptyTeam(&mut self, Side: Option<usize>) {
        let P = self.S.P;
        let Mid = self.Width / 2;
        let Y = 48 + ((self.Height - 84 - 259) / 2).max(0);
        let Playing = matches!(self.B.Match.State, Phase::Playing | Phase::Demo);
        let (TitleText, Detail) = if let Some(I) = Side {
            if self.B.Match.Info.Mode.eq_ignore_ascii_case("Solo") {
                ("Solo match", "There are no teammates in Solo.")
            } else if !self.B.Settings.ShowDeparted && self.B.Match.Players.iter().any(|P| !P.You && P.Team == I) {
                (
                    "No teammates connected",
                    "Enable Keep disconnected players to show anyone who left.",
                )
            } else {
                (
                    "No teammates visible",
                    "Players will appear here when they join your team.",
                )
            }
        } else if Playing {
            (
                "Waiting for your team",
                "Your team color needs to be visible on the live roster.",
            )
        } else {
            ("Your teammates", "Start a Bed Wars match to see who’s on your team.")
        };
        self.Island(Mid, Y);
        self.Text(R(8, Y + 110, self.Width - 16, 39), TitleText, Title, P.Text, Center);
        self.Text(R(8, Y + 153, self.Width - 16, 27), Detail, Small, P.Muted, Center);
        let (Text, Cmd, Icon) = if Playing {
            ("Back to match", Action::Home, Icon::Grid)
        } else {
            ("Preview team", Action::Preview, Icon::Team)
        };
        self.Button(
            R(Mid - 82, Y + 201, 164, 36),
            Text,
            Some(Icon),
            Cmd,
            ButtonRole::Primary,
            true,
        );
    }
}
