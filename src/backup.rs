//! Groups of a backup: the settings and the macros.
//!
//! An import checks every chosen group strictly before anything changes, and
//! puts the old macros back if the settings cannot be saved. It never starts
//! clicking or playback.

use crate::TOOL;
use crate::config::Config;
use crate::macros::{Macro, Store};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io;
use tuxhub_tool_kit::backup::{self, Group};
use tuxhub_tool_kit::{Failure, Text};

/// Recorded mouse movements make macros long.
const MAX_FILE_BYTES: u64 = 64 << 20;

const SETTINGS: Group = Group {
    id: "settings",
    file: "config.json",
    label: Text {
        en: "Settings",
        de: "Einstellungen",
    },
    description: Text {
        en: "Click interval, button, mode, limits, recording and the stop hotkey",
        de: "Klick-Abstand, Taste, Modus, Grenzen, Aufnahme und die Stopp-Taste",
    },
    max_bytes: MAX_FILE_BYTES,
};
const MACROS: Group = Group {
    id: "macros",
    file: "macros.json",
    label: Text {
        en: "Macros",
        de: "Makros",
    },
    description: Text {
        en: "All macros with their hotkeys",
        de: "Alle Makros mit ihren Tastenkürzeln",
    },
    max_bytes: MAX_FILE_BYTES,
};
pub const GROUPS: [Group; 2] = [SETTINGS, MACROS];

/// Answer to `backup.export {dir, groups}`.
pub fn export(cfg: &Config, store: &Store, params: &Value) -> Result<Value, Failure> {
    backup::export(&TOOL, &GROUPS, params, |g| {
        if *g == MACROS {
            json!({ "macros": usable_macros(store) })
        } else {
            json!(cfg)
        }
    })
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
    let restored = backup::read(&GROUPS, params)?;
    let (mut cfg, mut macros) = (None, None);
    for (g, values) in &restored {
        if **g == MACROS {
            macros = Some(parse_macros(values).ok_or_else(|| g.invalid())?);
        } else {
            cfg = Some(Config::restored(values).map_err(|_| g.invalid())?);
        }
    }
    Ok(Restore {
        cfg,
        macros,
        result: backup::applied(&restored),
    })
}

/// Valid macros with different ids, or nothing.
fn parse_macros(values: &Map<String, Value>) -> Option<Vec<Macro>> {
    let mut macros: Vec<Macro> = Vec::deserialize(values.get("macros")?).ok()?;
    let mut ids = HashSet::new();
    macros
        .iter_mut()
        .all(|m| m.validate().is_ok() && ids.insert(m.id.clone()))
        .then_some(macros)
}
