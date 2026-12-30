use super::*;

impl Tab {
    pub(super) fn Share(&mut self, Other: &Tab) {
        if !matches!(self.Data, Profile::Loading)
            && (matches!(Other.Data, Profile::Loading)
                || Other.Data.CanRetry()
                || matches!(&Other.Data, Profile::Ready(_, At) if Other.Demo || Now().saturating_sub(*At) < TTL))
        {
            self.Data = Other.Data.clone();
        }
    }

    // Only an explicit profile action may send a lookup. Incoming game frames
    // update the name, head and local counters without touching the API.
    pub(super) fn Load(&mut self, Manual: bool, Out: &mut Vec<Effect>) {
        if !cfg!(any(test, feature = "development-api", feature = "hosted"))
            || self.Demo
            || self.Data.CanRetry()
            || matches!(self.Data, Profile::Loading)
            || matches!(&self.Data, Profile::Ready(_, At) if Now().saturating_sub(*At) < TTL)
        {
            return;
        }
        let Who = self.Row.Identity();
        if Who.Id.is_empty() {
            if Manual {
                self.Data = Profile::Unavailable;
            }
        } else if Manual {
            self.Data = Profile::Loading;
            Out.push(Effect::Api(Request::Lookup(Who)));
        } else {
            Out.push(Effect::Api(Request::Cached(Who)));
        }
    }
}

impl Board {
    fn MyTab(mut Row: Player, Example: Option<usize>) -> Tab {
        Row.You = true;
        Tab {
            Row,
            Data: Example.map_or(Profile::Manual, |I| Profile::Ready(Arc::new(Stats::Example(I)), 0)),
            Mode: 0,
            Compare: false,
            Viewed: false,
            Event: None,
            Demo: Example.is_some(),
        }
    }

    pub(super) fn Retry(&mut self, Id: Identity, Out: &mut Vec<Effect>) {
        if !cfg!(any(test, feature = "development-api", feature = "hosted")) || self.Menu.is_some() || self.Demo() {
            return;
        }
        let Team = self.TeamTarget(&Id);
        let Target = if Team {
            self.Tabs.iter().find(|T| T.Viewed && T.Row.Identity() == Id)
        } else {
            self.ActiveTab().filter(|T| T.Row.Identity() == Id)
        };
        let Some(Tab) = Target.filter(|T| T.Data.CanRetry() && !T.Demo) else {
            return;
        };
        if Id.Id.is_empty() {
            // Only the companion can supply a public ID. Never look one up by name.
            let Visible = self.Match.Players.iter().find(|P| {
                self.Match.State == Phase::Playing && P.Present && P.Name == Id.Name && P.You == Tab.Row.You
            });
            let Some(Visible) = Visible else {
                self.Notice = Some("No public ID is visible for this player.".into());
                return;
            };
            if !Visible.Id.is_empty() {
                let Current = Visible.Identity();
                self.Close(&Id);
                self.Show(Current, true, !Team, None, Out);
                return;
            }
            self.Notice = Some("Checked the roster · Still no public ID".into());
        }
        let Local = Id.Id.is_empty();
        for T in self.Profiles().filter(|T| !T.Demo && T.Row.Identity() == Id) {
            T.Data = if Local { Profile::Unavailable } else { Profile::Loading };
        }
        if !Local {
            Out.push(Effect::Api(Request::Lookup(Id)));
        }
        if !Team {
            self.Scroll = 0;
        }
    }

    pub fn RestoreMe(&mut self) {
        self.Personal = self.Saved.Me.as_ref().map(|P| Self::MyTab(P.Player(), None));
    }

    pub(super) fn UpdateMe(&mut self, New: bool) {
        if let Some((Index, Row)) = self.Match.Players.iter().enumerate().find(|(_, P)| P.You) {
            if let Some(T) = self.Personal.as_mut().filter(|T| T.Row.Identity() == Row.Identity()) {
                let OldHead = T.Row.Head;
                T.Row = Row.clone();
                T.Row.Head = Row.Head.or(OldHead);
                return;
            }
            // An account change always drops the previous account's stats.
            self.Personal = Some(Self::MyTab(Row.clone(), self.Demo().then_some(Index)));
            if self.OnMe() {
                self.Scroll = 0;
            }
        } else if New {
            // Until the companion identifies the local row, previous accounts
            // cannot be associated with the new game's totals.
            self.Personal = None;
        } else if !matches!(self.Match.State, Phase::Playing | Phase::Demo) {
            if let Some(T) = &mut self.Personal {
                T.Row.Team = 8;
                T.Row.Eliminated = false;
                T.Row.Present = true;
            } else {
                self.RestoreMe();
            }
        }
    }

    pub(super) fn OpenMe(&mut self, Out: &mut Vec<Effect>) {
        self.Active = None;
        self.Menu = None;
        self.Pin = Pinned::Me;
        self.Scroll = 0;
        if let Some(T) = &mut self.Personal {
            if let Some(Other) = self.Tabs.iter().find(|Other| Other.Row.Identity() == T.Row.Identity()) {
                T.Share(Other);
            }
            T.Viewed = true;
            T.Load(true, Out);
        }
    }

    pub fn Remembered(&self, Id: &Identity) -> bool {
        self.Library().Me.as_ref().is_some_and(|B| B.Who == *Id)
    }

    pub(super) fn Remember(&mut self, Id: Identity, Out: &mut Vec<Effect>) {
        if !self.OnMe() || self.Menu.is_some() {
            return;
        }
        let Some(T) = self.Personal.as_ref().filter(|T| T.Row.Identity() == Id) else {
            return;
        };
        let Saved = !self.Remembered(&Id);
        let Entry = Saved.then(|| Bookmark::FromPlayer(&T.Row));
        self.LibraryMut().Me = Entry;
        self.Notice = Some(if self.Demo() {
            "Preview only · Your account is unchanged".into()
        } else if Saved {
            format!("Remembering {} on this PC", Id.Name)
        } else {
            "Account will be forgotten when Bedboard closes".into()
        });
        self.Store(Out);
    }

    pub fn MyTotals(&self) -> Option<(u32, u32, u32, Option<u32>)> {
        if self.Demo() {
            return Some((4, 2, 3, Some(1)));
        }
        if self.Match.State != Phase::Playing || !self.Match.Players.iter().any(|P| P.You) {
            return None;
        }
        Some(self.Current.Totals(&self.Match))
    }
}
