use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AppIdentity {
    Id: String,
    DisplayName: String,
    Repository: String,
    ManifestIdentity: String,
}
fn Component(Text: &str) -> bool {
    if Text.is_empty()
        || Text.len() > 80
        || Text.ends_with('.')
        || !Text.bytes().all(|B| B.is_ascii_alphanumeric() || b"-_.".contains(&B))
    {
        return false;
    }
    let Name = Text.split('.').next().unwrap_or("").to_ascii_uppercase();
    !matches!(Name.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "." | "..")
        && !(Name.len() == 4
            && (Name.starts_with("COM") || Name.starts_with("LPT"))
            && matches!(Name.as_bytes()[3], b'1'..=b'9'))
}
impl AppIdentity {
    pub fn New(Id: &str, DisplayName: &str, Repository: &str, ManifestIdentity: &str) -> Result<Self, String> {
        let Parts = Repository.split('/').collect::<Vec<_>>();
        if !Component(Id)
            || DisplayName.trim().is_empty()
            || DisplayName.len() > 160
            || DisplayName.chars().any(char::is_control)
            || Parts.len() != 2
            || Parts.iter().any(|P| !Component(P))
            || !Component(ManifestIdentity)
        {
            return Err("Invalid application identity, name or GitHub repository.".into());
        }
        Ok(Self {
            Id: Id.into(),
            DisplayName: DisplayName.into(),
            Repository: Repository.into(),
            ManifestIdentity: ManifestIdentity.into(),
        })
    }
    pub fn Id(&self) -> &str {
        &self.Id
    }
    pub fn DisplayName(&self) -> &str {
        &self.DisplayName
    }
    pub fn Repository(&self) -> &str {
        &self.Repository
    }
    pub fn ManifestIdentity(&self) -> &str {
        &self.ManifestIdentity
    }
    pub fn WindowClass(&self) -> String {
        format!("Qck.{}.Window", self.Id)
    }
    pub fn DataDirectory(&self) -> Result<PathBuf, String> {
        let Root = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable.")?;
        Ok(PathBuf::from(Root).join("qck").join(&self.Id).join("Data"))
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn IdentitiesCannotEscapeTheAppFolder() {
        for Id in [
            "../Other",
            "..",
            "CON",
            "nul.exe",
            "LPT1",
            "A/B",
            "C:Root",
            "Trailing.",
            "bad\"id",
        ] {
            assert!(
                AppIdentity::New(Id, "App", "gmoddev/example", "Qck.Example").is_err(),
                "{Id}"
            );
        }
        let A = AppIdentity::New("Example", "Example app", "gmoddev/example", "Qck.Example").unwrap();
        assert_ne!(
            A.WindowClass(),
            AppIdentity::New("Other", "Other", "gmoddev/other", "Qck.Other")
                .unwrap()
                .WindowClass()
        );
    }
}
