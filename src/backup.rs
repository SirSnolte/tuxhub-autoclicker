//! Backup contract of tuxhub tools (`backup.describe/export/import`).
//!
//! Each group is a folder `<dir>/<group>/` with a `format.json` and one file
//! with its contents. An import checks every chosen group strictly before
//! anything changes, and puts the old macros back if the settings cannot be
//! saved. It never starts clicking or playback.
//!
//! Errors are codes that the interfaces translate: `backup.bad-dir`,
//! `backup.too-new`, `backup.invalid:<group>`, `backup.write-failed`.

use crate::config::Config;
use crate::live::{Failure, on_field};
use crate::macros::{Macro, Store};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Format of the group folders. Raised when older versions could not read
/// the data correctly; a new setting that they may ignore does not count.
const FORMAT: u64 = 1;
const FORMAT_FILE: &str = "format.json";
/// Largest file an import reads. Recorded mouse movements make macros long.
const MAX_FILE_BYTES: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Settings,
    Macros,
}

impl Group {
    const ALL: [Group; 2] = [Group::Settings, Group::Macros];

    fn id(self) -> &'static str {
        match self {
            Group::Settings => "settings",
            Group::Macros => "macros",
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Group::Settings => "config.json",
            Group::Macros => "macros.json",
        }
    }

    fn invalid(self) -> Failure {
        format!("backup.invalid:{}", self.id()).into()
    }
}

/// Answer to `backup.describe {locale}`, in German for `de` and in English
/// otherwise.
pub fn describe(locale: &str) -> Value {
    let de = locale == "de";
    let t = |en: &'static str, de_text: &'static str| if de { de_text } else { en };
    let groups: Vec<Value> = Group::ALL
        .into_iter()
        .map(|g| {
            let (label, description) = match g {
                Group::Settings => (
                    t("Settings", "Einstellungen"),
                    t(
                        "Click interval, button, mode, limits, recording and the stop hotkey",
                        "Klick-Abstand, Taste, Modus, Grenzen, Aufnahme und die Stopp-Taste",
                    ),
                ),
                Group::Macros => (
                    t("Macros", "Makros"),
                    t(
                        "All macros with their hotkeys",
                        "Alle Makros mit ihren Tastenkürzeln",
                    ),
                ),
            };
            json!({
                "id": g.id(),
                "label": label,
                "description": description,
                "default": true,
                "portable": true,
            })
        })
        .collect();
    json!({ "groups": groups })
}

/// Creates `dir` as a private folder (mode 0700); the parent must exist.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

/// The folder of a request: an absolute path to a private folder of the user.
fn request_dir(params: &Value) -> Result<PathBuf, Failure> {
    params
        .get("dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .filter(|dir| {
            dir.is_absolute()
                && std::fs::symlink_metadata(dir).is_ok_and(|m| {
                    m.is_dir()
                        // SAFETY: getuid cannot fail.
                        && m.uid() == unsafe { libc::getuid() }
                        && m.mode() & 0o777 == 0o700
                })
        })
        .ok_or_else(|| "backup.bad-dir".into())
}

/// The groups of a request; all of them when none are given.
fn request_groups(params: &Value) -> Result<Vec<Group>, Failure> {
    let list = match params.get("groups") {
        None | Some(Value::Null) => return Ok(Group::ALL.to_vec()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(on_field("groups", "expected a list of groups")),
    };
    let mut groups = Vec::new();
    for id in list {
        let group = Group::ALL
            .into_iter()
            .find(|g| id.as_str() == Some(g.id()))
            .ok_or_else(|| on_field("groups", format!("unknown group {id}")))?;
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    Ok(groups)
}

/// Answer to `backup.export {dir, groups}`.
pub fn export(cfg: &Config, store: &Store, params: &Value) -> Result<Value, Failure> {
    let dir = request_dir(params)?;
    if !std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_none()) {
        return Err("backup.bad-dir".into());
    }
    let mut groups = Vec::new();
    for g in request_groups(params)? {
        let contents = match g {
            Group::Settings => json!(cfg),
            Group::Macros => json!({ "macros": usable_macros(store) }),
        };
        let (files, bytes) = export_group(g, &contents, &dir.join(g.id()))
            .map_err(|e| format!("backup.write-failed: {}: {e}", g.id()))?;
        groups.push(json!({ "id": g.id(), "files": files, "bytes": bytes }));
    }
    Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "groups": groups }))
}

/// The macros that an import accepts. One damaged by hand must not make the
/// whole backup unusable.
fn usable_macros(store: &Store) -> Vec<Macro> {
    let mut ids = HashSet::new();
    store
        .list()
        .into_iter()
        .filter_map(|mut m| match m.validate() {
            Ok(()) => ids.insert(m.id.clone()).then_some(m),
            Err(e) => {
                eprintln!("macro {:?} is not in the backup: {e}", m.name);
                None
            }
        })
        .collect()
}

/// Writes one group and returns the number of files and bytes.
fn export_group(g: Group, contents: &Value, dir: &Path) -> io::Result<(usize, usize)> {
    let format = json!({
        "format": FORMAT,
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
    });
    let files = [
        (FORMAT_FILE, format.to_string()),
        (
            g.file_name(),
            serde_json::to_string_pretty(contents)? + "\n",
        ),
    ];
    create_private_dir(dir)?;
    for (name, text) in &files {
        std::fs::write(dir.join(name), text)?;
    }
    Ok((files.len(), files.iter().map(|(_, text)| text.len()).sum()))
}

/// The checked contents of a backup; `None` for groups that were not chosen.
pub struct Restore {
    cfg: Option<Config>,
    macros: Option<Vec<Macro>>,
    /// Answer to send once everything is applied.
    pub result: Value,
}

impl Restore {
    pub fn has_macros(&self) -> bool {
        self.macros.is_some()
    }

    /// Writes the chosen groups, all or none. Returns the restored settings.
    pub fn save(&self, store: &Store) -> Result<Option<Config>, Failure> {
        let failed = |e: io::Error| Failure::from(format!("backup.write-failed: {e}"));
        let save_cfg = || self.cfg.as_ref().map_or(Ok(()), Config::save);
        match &self.macros {
            Some(macros) => store.replace_all(macros, save_cfg),
            None => save_cfg(),
        }
        .map_err(failed)?;
        Ok(self.cfg.clone())
    }
}

/// Checks `backup.import {dir, groups, source_os}` without changing anything.
pub fn read(params: &Value) -> Result<Restore, Failure> {
    let dir = request_dir(params)?;
    let groups = request_groups(params)?;
    // Only checked: the groups are the same on every system.
    match &params["source_os"] {
        Value::Null => {}
        Value::String(os) if matches!(os.as_str(), "linux" | "windows") => {}
        _ => return Err(on_field("source_os", "expected \"linux\" or \"windows\"")),
    }
    let (mut cfg, mut macros) = (None, None);
    for g in &groups {
        let values = read_group(*g, &dir.join(g.id()))?;
        match g {
            Group::Settings => cfg = Some(Config::restored(&values).map_err(|_| g.invalid())?),
            Group::Macros => macros = Some(parse_macros(values).ok_or_else(|| g.invalid())?),
        }
    }
    let applied: Vec<&str> = groups.iter().map(|g| g.id()).collect();
    Ok(Restore {
        cfg,
        macros,
        result: json!({ "applied": applied, "skipped": [], "warnings": [] }),
    })
}

/// Valid macros with different ids, or nothing.
fn parse_macros(mut values: Map<String, Value>) -> Option<Vec<Macro>> {
    let mut macros: Vec<Macro> = serde_json::from_value(values.remove("macros")?).ok()?;
    let mut ids = HashSet::new();
    macros
        .iter_mut()
        .all(|m| m.validate().is_ok() && ids.insert(m.id.clone()))
        .then_some(macros)
}

fn read_group(g: Group, dir: &Path) -> Result<Map<String, Value>, Failure> {
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Err(g.invalid());
    }
    let format = read_object(&dir.join(FORMAT_FILE)).ok_or_else(|| g.invalid())?;
    match format.get("format").and_then(Value::as_u64) {
        Some(1..=FORMAT) => {}
        Some(n) if n > FORMAT => return Err("backup.too-new".into()),
        _ => return Err(g.invalid()),
    }
    read_object(&dir.join(g.file_name())).ok_or_else(|| g.invalid())
}

/// Reads a JSON object from a regular file of limited size, never a link.
fn read_object(path: &Path) -> Option<Map<String, Value>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}
