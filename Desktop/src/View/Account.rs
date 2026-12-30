use super::*;
use crate::Service::Account;

impl Page<'_> {
    pub(super) fn AccountPanel(&mut self, X: i32, Y: i32, W: i32) {
        let P = self.S.P;
        let Health = self.B.Health;
        let State = Health.Account;
        let Waiting = State == Account::Waiting;
        let Paired = State.SignedIn();
        let Left = X + 16;
        let Inner = W - 32;
        let Remaining = Health.Expires.saturating_sub(Now());
        let Tint = match State {
            Account::Connected => self.S.Good(),
            Account::SignedOut | Account::Waiting => P.Focus,
            _ => self.S.Warm(),
        };
        let Headline = match State {
            Account::SignedOut => "Ready to pair",
            Account::Waiting => "Confirm in Minecraft",
            Account::Connected => "Minecraft linked",
            Account::Paused => "Paired · Stats paused",
            Account::Expired => "Session ended",
            Account::Failed => "Pairing failed",
            Account::Unconfirmed => "Signed out locally",
        };
        self.Panel(R(X, Y, W, 134), P.Surface, self.S.Line(), 6);
        self.Icon(Icon::Cube, Left, Y + 17, 20, Tint);
        self.Text(R(Left + 30, Y + 10, Inner - 30, 34), Headline, Bold, Tint, Start);
        self.Text(R(Left, Y + 43, Inner, 24), crate::SERVICE_HOST, Small, P.Muted, Start);
        let (Caption, Cmd, Icon) = if Waiting {
            ("Cancel pairing", Action::SignOut, Icon::Close)
        } else if Paired {
            ("Sign out", Action::SignOut, Icon::Left)
        } else {
            ("Pair with Link", Action::Pair, Icon::Key)
        };
        let Style = if Waiting || Paired {
            ButtonRole::Neutral
        } else {
            ButtonRole::Primary
        };
        self.Button(R(Left, Y + 81, 148, 36), Caption, Some(Icon), Cmd, Style, true);
        let Time = if Waiting {
            format!("{}:{:02} left", Remaining / 60, Remaining % 60)
        } else if Health.Until > Now() {
            format!("Retry in {}s", Health.Until.saturating_sub(Now()))
        } else if Paired {
            format!("{}h {}m left", Remaining / 3600, Remaining / 60 % 60)
        } else {
            "No key needed".into()
        };
        self.Text(R(Left + 152, Y + 81, Inner - 152, 36), &Time, Strong, P.Muted, End);
        let (SectionName, Lines) = match State {
            Account::Waiting => (
                "Finish pairing",
                [
                    "Join Hypixel with Bedboard Link enabled.",
                    "In Controls, assign Confirm Bedboard pairing.",
                    "Return to the game and press that key once.",
                ],
            ),
            Account::Connected => (
                "Your session",
                [
                    "Open a profile to request its Bed Wars stats.",
                    "Results are shared for up to four hours.",
                    "Signing out disconnects both apps.",
                ],
            ),
            Account::Paused => (
                "Statistics unavailable",
                [
                    "Your Minecraft account is verified.",
                    "This service has no active stats connection.",
                    "You can keep using the local match board.",
                ],
            ),
            Account::Unconfirmed => (
                "Service unavailable",
                [
                    "Bedboard cleared its local credentials.",
                    "The service could not confirm sign-out.",
                    "Pair again to replace the previous session.",
                ],
            ),
            Account::Failed | Account::Expired => (
                "Try again",
                [
                    "Check the service and your Minecraft connection.",
                    "Use the matching Link mod and desktop build.",
                    "Start a new pairing and confirm it in game.",
                ],
            ),
            Account::SignedOut => (
                "Before you pair",
                [
                    "Join Hypixel with the matching Link mod.",
                    "Open Minecraft Controls and find Bedboard.",
                    "Assign a key to Confirm Bedboard pairing.",
                ],
            ),
        };
        self.Text(R(X, Y + 147, W, 27), SectionName, Strong, P.Text, Start);
        for (I, Line) in Lines.iter().enumerate() {
            let Top = Y + 179 + I as i32 * 26;
            self.Text(R(X, Top, 21, 24), &format!("{}", I + 1), Strong, P.Focus, Start);
            self.Text(R(X + 23, Top, W - 23, 24), Line, Small, P.Muted, Start);
        }
        self.Box(R(X, Y + 267, W, 1), self.S.Line());
        self.Icon(Icon::Shield, X, Y + 285, 16, P.Focus);
        self.Text(
            R(X + 24, Y + 279, W - 24, 27),
            "What gets shared",
            Strong,
            P.Text,
            Start,
        );
        for (I, Line) in [
            "Link verifies your Minecraft name and UUID.",
            "A lookup sends the selected name and UUID.",
            if self.BackupVisible() {
                "Only a manual backup shares your library."
            } else {
                "Matches and saved players stay on this PC."
            },
        ]
        .iter()
        .enumerate()
        {
            self.Text(R(X, Y + 309 + I as i32 * 23, W, 23), Line, Small, P.Muted, Start);
        }
        #[cfg(feature = "hosted")]
        if self.BackupVisible() {
            self.LibraryPanel(X, Y + 398, W);
        }
    }

    pub(super) fn BackupVisible(&self) -> bool {
        #[cfg(feature = "hosted")]
        {
            self.B.Health.Library && self.B.Health.Account.SignedIn()
        }
        #[cfg(not(feature = "hosted"))]
        {
            false
        }
    }

    #[cfg(feature = "hosted")]
    fn LibraryPanel(&mut self, X: i32, Y: i32, W: i32) {
        use crate::Service::Transfer;
        let P = self.S.P;
        let B = self.B;
        self.Panel(R(X, Y, W, 195), P.Surface, self.S.Line(), 6);
        let Left = X + 14;
        let Width = W - 28;
        self.Icon(Icon::Bookmark, Left, Y + 15, 16, P.Focus);
        self.Text(
            R(Left + 24, Y + 8, Width - 24, 29),
            "Account backup",
            Bold,
            P.Text,
            Start,
        );
        if let Some(Id) = B.Health.Owner.and_then(|V| String::from_utf8(V.to_vec()).ok()) {
            self.Text(
                R(Left + 170, Y + 8, Width - 170, 29),
                &format!("ID ...{}", &Id[24..]),
                Small,
                P.Muted,
                End,
            );
        }
        let Lines = if B.Demo() {
            [
                "End the preview to manage your account copy.",
                "Sample matches stay on this PC.",
                "",
            ]
        } else {
            [
                "Back up public bookmarks and game summaries.",
                "A new copy replaces the last and lasts 30 days.",
                "Merge fills free slots within your local limits.",
            ]
        };
        for (I, Line) in Lines.iter().enumerate() {
            self.Text(R(Left, Y + 41 + I as i32 * 23, Width, 23), Line, Small, P.Muted, Start);
        }
        if B.Transferring {
            self.Text(
                R(Left, Y + 139, Width, 33),
                "Updating account copy...",
                Strong,
                P.Focus,
                Start,
            );
            return;
        }
        if let Some(Confirm::Transfer(Op, _)) = B.Confirmation {
            let (Text, Yes) = match Op {
                Transfer::Upload => ("Replace the online copy?", "Back up"),
                Transfer::Merge => ("Add the online items here?", "Merge"),
                Transfer::Delete => ("Delete the online copy?", "Delete"),
            };
            self.ConfirmRow(Left, Y + 143, Width, Text, Yes);
            return;
        }
        let Size = (Width - 16) / 3;
        for (I, (Op, Label)) in [
            (Transfer::Upload, "Back up"),
            (Transfer::Merge, "Merge"),
            (Transfer::Delete, "Delete copy"),
        ]
        .into_iter()
        .enumerate()
        {
            self.Button(
                R(Left + I as i32 * (Size + 8), Y + 140, Size, 36),
                Label,
                None,
                Action::Transfer(Op),
                ButtonRole::Neutral,
                B.TransferOwner(Op).is_some(),
            );
        }
    }
}
