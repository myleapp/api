// Copied by sdk/generator from sdk/generator/templates/cli/src/config.rs: edit the template.

//! The config file, `~/.config/myle/config.toml` (Stripe's is `~/.config/stripe/config.toml`): one table per
//! project (`[default]`, `[work]`…) holding `api_key`, `organization`, `base_url`, `api_version`, and for a browser
//! login `auth = "oauth"` and where its tokens are (`credentials`: the keyring or `credentials.toml`, never this
//! file). Written with mode 600 in a directory of mode 700; the key is never printed, only its id and suffix
//! ([`mask`]).

use std::path::{Path, PathBuf};

/// The config file and what it holds.
pub struct Config {
    pub path: PathBuf,
    table: toml::Table,
}

impl Config {
    /// `--config`, else `$XDG_CONFIG_HOME/myle/config.toml`, else `~/.config/myle/config.toml` (`%USERPROFILE%` on
    /// Windows).
    pub fn path(explicit: Option<&Path>) -> Result<PathBuf, String> {
        if let Some(path) = explicit {
            return Ok(path.to_path_buf());
        }
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let base = var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .or_else(|| var("USERPROFILE").map(|h| h.join(".config")))
            .ok_or("no home directory: pass --config <file>")?;
        Ok(base.join("myle").join("config.toml"))
    }

    /// The file's content; empty when it does not exist yet.
    pub fn load(path: &Path) -> Result<Self, String> {
        let table = match std::fs::read_to_string(path) {
            Ok(text) => text.parse::<toml::Table>().map_err(|e| format!("{}: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Ok(Self { path: path.to_path_buf(), table })
    }

    /// The directory of the file: `credentials.toml` and the locks of the browser logins.
    pub fn dir(&self) -> PathBuf {
        self.path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf()
    }

    /// The projects (the tables of the file).
    pub fn projects(&self) -> Vec<String> {
        self.table.iter().filter(|(_, v)| v.is_table()).map(|(k, _)| k.clone()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    pub fn get(&self, project: &str, key: &str) -> Option<String> {
        self.table.get(project)?.as_table()?.get(key)?.as_str().map(str::to_string)
    }

    pub fn set(&mut self, project: &str, key: &str, value: &str) {
        let entry = self.table.entry(project.to_string()).or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !entry.is_table() {
            *entry = toml::Value::Table(toml::Table::new());
        }
        if let Some(table) = entry.as_table_mut() {
            table.insert(key.to_string(), toml::Value::String(value.to_string()));
        }
    }

    pub fn unset(&mut self, project: &str, key: &str) -> bool {
        self.table.get_mut(project).and_then(toml::Value::as_table_mut).is_some_and(|t| t.remove(key).is_some())
    }

    /// Forgets a project (its key with it).
    pub fn remove_project(&mut self, project: &str) -> bool {
        self.table.remove(project).is_some()
    }

    /// Writes the file: mode 600, its directory 700 (Unix), through a temporary file renamed over it.
    pub fn save(&self) -> Result<(), String> {
        let text = toml::to_string(&self.table).map_err(|e| e.to_string())?;
        let dir = self.path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let fail = |e: std::io::Error| format!("{}: {e}", self.path.display());
        if !dir.exists() {
            std::fs::create_dir_all(dir).map_err(fail)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(fail)?;
            }
        }
        let tmp = dir.join(format!(".config.toml.{}", std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        {
            use std::io::Write;
            let mut file = options.open(&tmp).map_err(fail)?;
            file.write_all(text.as_bytes()).map_err(fail)?;
            file.sync_all().map_err(fail)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(fail)?;
        }
        std::fs::rename(&tmp, &self.path).map_err(fail)
    }

    /// The file as TOML, every `api_key` shown by its id and suffix.
    pub fn listing(&self) -> String {
        let mut shown = self.table.clone();
        for (_, value) in shown.iter_mut() {
            if let Some(key) = value.as_table_mut().and_then(|t| t.get_mut("api_key"))
                && let Some(token) = key.as_str()
            {
                *key = toml::Value::String(mask(token));
            }
        }
        toml::to_string(&shown).unwrap_or_default()
    }
}

/// A key as Myle shows it after creation: its kind, the first six characters of its id, the last two of the token
/// (`myleOrganizationKey_01JD3Q…••••xQ`). A token without a recognizable id shows only its last two characters.
pub fn mask(token: &str) -> String {
    let crockford = |s: &str| s.len() == 26 && s.bytes().all(|b| b.is_ascii_digit() || (b.is_ascii_uppercase() && !b"ILOU".contains(&b)));
    let suffix: String = token.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
    let mut offset = 0;
    for part in token.split('_') {
        if crockford(part) {
            return format!("{}{}…••••{suffix}", &token[..offset], &part[..6]);
        }
        offset += part.len() + 1;
    }
    format!("••••{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_shows_the_kind_the_id_start_and_two_characters() {
        let token = "myleOrganizationKey_01JD3QF8Z6K4W1Y9X2T5C7N3BA_4fT9qAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA_k2P9xQ";
        assert_eq!(mask(token), "myleOrganizationKey_01JD3Q…••••xQ");
        assert_eq!(mask("myleAccountKey_01JD3QF8Z6K4W1Y9X2T5C7N3BA_4fT9qAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA_abcdef"), "myleAccountKey_01JD3Q…••••ef");
        assert_eq!(mask("opaque-token-123"), "••••23");
        assert!(!mask(token).contains("4fT9q"));
    }
}
