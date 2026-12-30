use super::*;

impl Page<'_> {
    pub(super) fn MeTab(&mut self, X: i32, Compact: bool) -> i32 {
        let P = self.S.P;
        let Area = R(X, 4, if Compact { 60 } else { 70 }, 40);
        let Hover = self.Hot == Some(&Action::Me);
        if Hover {
            self.Panel(Area, P.Selection, P.Selection, 4);
        }
        let Left = X + if Compact { 6 } else { 10 };
        let Ink = if Hover {
            P.SelectionText
        } else if self.B.OnMe() {
            P.Text
        } else {
            P.Muted
        };
        if let Some(T) = &self.B.Personal {
            self.Face(R(Left, 15, 18, 18), &T.Row, T.Demo);
        } else {
            self.Icon(Icon::Person, Left, 15, 18, if self.B.OnMe() { P.Focus } else { Ink });
        }
        self.Text(
            R(Left + 25, 4, 28, 38),
            "Me",
            if Compact { Strong } else { Bold },
            Ink,
            Start,
        );
        if self.B.OnMe() {
            self.Box(R(Area.X + 3, 45, Area.W - 6, 3), P.Focus);
        }
        self.Hit(Area, Action::Me, "Me, my Bed Wars stats (Ctrl+M)");
        Area.End() + 8
    }

    pub(super) fn MeEmpty(&mut self) {
        let P = self.S.P;
        let W = self.Width;
        let Mid = W / 2;
        let Y = 48 + ((self.Height - 84 - 264) / 2).max(0);
        let Playing = self.B.Match.State == Phase::Playing;
        self.Island(Mid, Y + 1);
        self.Text(R(8, Y + 111, W - 16, 38), "My Bed Wars stats", Title, P.Text, Center);
        self.Text(
            R(8, Y + 151, W - 16, 24),
            if Playing {
                "Waiting for your own name on the live roster."
            } else {
                "Start a Bed Wars match to identify your account."
            },
            Body,
            P.Text,
            Center,
        );
        self.Text(
            R(8, Y + 176, W - 16, 24),
            "Choose Remember me here to use this page after a restart.",
            Small,
            P.Muted,
            Center,
        );
        let (Label, Cmd) = if Playing {
            ("Back to match", Action::Home)
        } else {
            ("Preview stats", Action::Preview)
        };
        self.Button(
            R(Mid - 81, Y + 216, 162, 36),
            Label,
            Some(Icon::Chart),
            Cmd,
            ButtonRole::Primary,
            true,
        );
    }

    pub(super) fn LiveTotals(&self, Top: i32, Totals: (u32, u32, u32, Option<u32>)) {
        let P = self.S.P;
        let M = self.Metrics.Margin;
        let A = R(M, Top, self.Width - 2 * M, 36);
        self.Panel(A, self.S.Fill(P.Surface, self.S.Good(), 4), self.S.Line(), 5);
        let SmallSize = self.Width < 610;
        let X = M + if SmallSize { 94 } else { 121 };
        let (Kills, Finals, Deaths, Beds) = Totals;
        self.Dot(M + 12, Top + 15, 7, self.S.Good());
        self.Text(
            R(M + 25, Top, X - M - 25, 35),
            if SmallSize { "In game" } else { "This game" },
            Strong,
            P.Text,
            Start,
        );
        for (I, (Name, Value)) in [
            ("Kills", Some(Kills)),
            ("Finals", Some(Finals)),
            ("Deaths", Some(Deaths)),
            ("Beds", Beds),
        ]
        .into_iter()
        .enumerate()
        {
            let From = X + (A.End() - X) * I as i32 / 4;
            let To = X + (A.End() - X) * (I as i32 + 1) / 4;
            self.Box(R(From, Top + 9, 1, 18), self.S.Line());
            let Value = Value.map_or_else(|| "—".to_string(), |V| V.to_string());
            let Font = if SmallSize && Value.len() > 3 { Tiny } else { Small };
            let NumberFont = if SmallSize { Strong } else { Bold };
            let N = self.Measure(&Value, NumberFont);
            let Size = self.Measure(Name, Font);
            let L = From + ((To - From - N - 7 - Size) / 2).max(2);
            self.Text(R(L, Top, Size + 1, 35), Name, Font, P.Muted, Start);
            self.Text(R(L + Size + 7, Top, N + 1, 35), &Value, NumberFont, P.Text, Start);
        }
    }
}
