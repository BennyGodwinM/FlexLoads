//! Preferences kept between sessions in `%APPDATA%\FlexLoads\settings.json`.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub dark: bool,
    pub update_repo: String,
    pub check_on_start: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { dark: true, update_repo: crate::update::DEFAULT_REPO.into(), check_on_start: true }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("FlexLoads").join("settings.json"))
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else { return s };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return s };
        if let Some(b) = v.get("dark").and_then(|x| x.as_bool()) {
            s.dark = b;
        }
        if let Some(r) = v.get("update_repo").and_then(|x| x.as_str()).filter(|r| crate::update::valid_repo(r)) {
            s.update_repo = r.to_string();
        }
        if let Some(b) = v.get("check_on_start").and_then(|x| x.as_bool()) {
            s.check_on_start = b;
        }
        s
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let v = serde_json::json!({ "dark": self.dark, "update_repo": self.update_repo, "check_on_start": self.check_on_start });
        let _ = std::fs::write(path, serde_json::to_string_pretty(&v).unwrap_or_default());
    }
}