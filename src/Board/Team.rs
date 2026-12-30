use super::*;

impl Board {
    // Only the self row of this match can establish a team. A remembered
    // account, an unknown color, or a lobby frame cannot identify teammates.
    pub fn MyTeam(&self) -> Option<usize> {
        if !matches!(self.Match.State, Phase::Playing | Phase::Demo) {
            return None;
        }
        self.Match
            .Players
            .iter()
            .find(|P| P.You && !P.Side().is_empty())
            .map(|P| P.Team)
    }

    pub fn Teammates(&self) -> Vec<&Player> {
        self.Rows(true)
    }

    pub(super) fn TeamTarget(&self, Id: &Identity) -> bool {
        self.OnTeam() && self.Menu.is_none() && self.Teammates().iter().any(|P| P.Identity() == *Id)
    }

    pub(super) fn CopyTeam(&self, Out: &mut Vec<Effect>) {
        if !self.OnTeam() || self.Menu.is_some() {
            return;
        }
        let Names = self
            .Teammates()
            .into_iter()
            .map(|P| P.Name.as_str())
            .collect::<Vec<_>>();
        if !Names.is_empty() {
            let Label = if Names.len() == 1 {
                "Copied teammate name"
            } else {
                "Copied teammate names"
            };
            Out.push(Effect::Copy(Names.join(", "), Label.into()));
        }
    }
}
