//! Backup contract (`backup.describe/export/import` and the command line),
//! with isolated profiles. No test starts clicking or playback.

mod common;

use common::{Conn, EXE, Env};
use serde_json::{Value, json};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// Settings without any default value.
fn custom() -> Value {
    json!({
        "interval_ms": 250,
        "jitter_pct": 10,
        "button": "right",
        "mode": "double",
        "limit": 50,
        "start_delay_s": 7,
        "record_moves": false,
        "stop_shortcut": "CTRL+F2",
    })
}

fn defaults() -> Value {
    json!(tuxhub_autoclicker::config::Config::default())
}

fn a_macro(id: &str) -> Value {
    json!({
        "id": id,
        "name": format!("Macro {id}"),
        "steps": [
            { "delay_ms": 5, "type": "key", "code": 30, "down": true },
            { "delay_ms": 40, "type": "key", "code": 30, "down": false },
            { "delay_ms": 1, "type": "move", "dx": 3, "dy": -2 },
        ],
        "repeat": 4,
        "speed": 1.5,
        "shortcut": "CTRL+F5",
    })
}

fn config_file(env: &Env) -> PathBuf {
    env.config().join("tuxhub-autoclicker/config.json")
}

fn macros_dir(env: &Env) -> PathBuf {
    env.data().join("tuxhub-autoclicker/macros")
}

fn write(path: PathBuf, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

fn write_macro(env: &Env, m: &Value) {
    let name = format!("{}.json", m["id"].as_str().unwrap());
    write(macros_dir(env).join(name), m);
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// All stored macros by file name.
fn macros(env: &Env) -> Vec<(String, Value)> {
    let mut all: Vec<_> = std::fs::read_dir(macros_dir(env))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().into_string().unwrap(), read_json(&e.path())))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn private_dir(path: PathBuf) -> PathBuf {
    std::fs::create_dir(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}

/// A backup of [`custom`] and one macro as a tool of this version writes it.
fn backup(env: &Env, name: &str) -> PathBuf {
    let dir = private_dir(env.runtime.join(name));
    let format = json!({ "format": 1, "version": "0.6.0", "os": "linux" });
    for (file, value) in [
        ("settings/format.json", &format),
        ("settings/config.json", &custom()),
        ("macros/format.json", &format),
        ("macros/macros.json", &json!({ "macros": [a_macro("a")] })),
    ] {
        write(dir.join(file), value);
    }
    dir
}

/// Runs the command line; returns success, stdout and stderr.
fn run(env: &Env, args: &[&str]) -> (bool, String, String) {
    let out = env
        .command(Path::new(EXE))
        .args(args)
        .stdout(Stdio::piped())
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// Nothing clicks, counts down or plays.
fn assert_idle(c: &mut Conn) {
    assert_eq!(c.call("status", json!({})).unwrap()["running"], false);
    let wait = Duration::from_millis(50);
    assert_eq!(c.notes("status", wait), [] as [Value; 0]);
    assert_eq!(c.notes("macro-status", wait), [] as [Value; 0]);
}

#[test]
fn round_trip_into_an_empty_profile() {
    let (a, b) = (Env::new("bk-a"), Env::new("bk-b"));
    write(config_file(&a), &custom());
    write_macro(&a, &a_macro("a"));
    write_macro(&a, &a_macro("b"));
    // Damaged by hand: left out, so that the rest can be restored.
    let mut broken = a_macro("broken");
    broken["speed"] = json!(99.0);
    write_macro(&a, &broken);

    let dir = a.runtime.join("export");
    let dir = dir.to_str().unwrap();
    let (ok, out, err) = run(&a, &["backup", "export", dir]);
    assert!(ok, "{err}");
    assert!(out.contains("Exported to"), "{out}");
    assert!(err.contains("Macro broken"), "{err}");
    let mode = std::fs::metadata(dir).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);

    for _ in 0..2 {
        let (ok, out, err) = run(&b, &["backup", "import", dir]);
        assert!(ok, "{err}");
        assert!(out.contains("Restored: settings, macros"), "{out}");
        assert_eq!(read_json(&config_file(&b)), custom());
        assert_eq!(
            macros(&b),
            [
                ("a.json".to_string(), a_macro("a")),
                ("b.json".to_string(), a_macro("b"))
            ]
        );
    }
    assert!(!b.socket().exists(), "no service was started");
    for dir in [config_file(&b), macros_dir(&b)] {
        let entries = std::fs::read_dir(dir.parent().unwrap()).unwrap();
        assert_eq!(entries.count(), 1, "nothing is left over");
    }
}

#[test]
fn describe_and_export_cover_the_requested_groups() {
    let env = Env::new("bk-export");
    write_macro(&env, &a_macro("a"));
    let _service = env.daemon();
    let mut c = env.connect();
    for (locale, label) in [("de", "Makros"), ("en", "Macros"), ("fr", "Macros")] {
        let d = c
            .call("backup.describe", json!({ "locale": locale }))
            .unwrap();
        assert_eq!(d["groups"][0]["id"], "settings");
        assert_eq!(d["groups"][1]["id"], "macros");
        assert_eq!(d["groups"][1]["label"], label);
        assert_eq!(d["groups"][1]["portable"], true);
    }

    let dir = private_dir(env.runtime.join("out"));
    let r = c
        .call("backup.export", json!({ "dir": dir, "groups": ["macros"] }))
        .unwrap();
    assert_eq!(r["version"], env!("CARGO_PKG_VERSION"));
    let bytes: u64 = std::fs::read_dir(dir.join("macros"))
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    assert_eq!(
        r["groups"],
        json!([{ "id": "macros", "files": 2, "bytes": bytes }])
    );
    assert!(!dir.join("settings").exists());
}

#[test]
fn unusable_folders_and_parameters_are_refused() {
    let env = Env::new("bk-dirs");
    let _service = env.daemon();
    let mut c = env.connect();
    let full = backup(&env, "full");
    let empty = private_dir(env.runtime.join("empty"));
    let open = backup(&env, "open");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    let link = env.runtime.join("link");
    symlink(&full, &link).unwrap();
    for dir in [
        json!("relative/dir"),
        json!(env.runtime.join("missing")),
        json!(open),
        json!(link),
        json!(null),
    ] {
        for method in ["backup.export", "backup.import"] {
            let e = c.refused(method, json!({ "dir": dir }));
            assert_eq!(e["message"], "backup.bad-dir", "{method} {dir}");
        }
    }
    let e = c.refused("backup.export", json!({ "dir": full }));
    assert_eq!(e["message"], "backup.bad-dir");

    for groups in [
        json!(["../full/settings"]),
        json!(["/etc"]),
        json!(["settings", "nope"]),
        json!([1]),
        json!("settings"),
    ] {
        for (method, dir) in [("backup.export", &empty), ("backup.import", &full)] {
            let e = c.refused(method, json!({ "dir": dir, "groups": groups }));
            assert_eq!(e["field"], "groups", "{method} {groups}");
        }
    }
    let e = c.refused("backup.import", json!({ "dir": full, "source_os": "beos" }));
    assert_eq!(e["field"], "source_os");
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
    assert!(!config_file(&env).exists());
    assert!(macros(&env).is_empty());
}

/// A group that is not chosen keeps its contents, even if its folder in the
/// backup is damaged.
#[test]
fn skipped_groups_stay_as_they_are() {
    let env = Env::new("bk-skip");
    write_macro(&env, &a_macro("mine"));
    let dir = backup(&env, "in");
    std::fs::write(dir.join("macros/macros.json"), "{").unwrap();
    let path = dir.to_str().unwrap();
    let (ok, _, err) = run(&env, &["backup", "import", path, "--groups", "settings"]);
    assert!(ok, "{err}");
    assert_eq!(read_json(&config_file(&env)), custom());
    assert_eq!(macros(&env), [("mine.json".to_string(), a_macro("mine"))]);

    let dir = backup(&env, "in2");
    std::fs::remove_dir_all(dir.join("settings")).unwrap();
    write(config_file(&env), &defaults());
    let path = dir.to_str().unwrap();
    let (ok, _, err) = run(&env, &["backup", "import", path, "--groups", "macros"]);
    assert!(ok, "{err}");
    assert_eq!(read_json(&config_file(&env)), defaults());
    assert_eq!(macros(&env), [("a.json".to_string(), a_macro("a"))]);
}

/// Every damaged backup is refused as a whole: the valid group is not
/// applied either, and no client is notified.
#[test]
fn damaged_backups_change_nothing() {
    let env = Env::new("bk-damaged");
    write(config_file(&env), &defaults());
    write_macro(&env, &a_macro("mine"));
    let _service = env.daemon();
    let mut c = env.connect();
    let mut n = 0;
    let mut check = |code: &str, what: &str, damage: &dyn Fn(&Path)| {
        n += 1;
        let dir = backup(&env, &format!("in{n}"));
        damage(&dir);
        let e = c.refused("backup.import", json!({ "dir": dir, "source_os": "linux" }));
        assert_eq!(e["message"], code, "{what}");
        assert_eq!(read_json(&config_file(&env)), defaults(), "{what}");
        assert_eq!(macros(&env), [("mine.json".to_string(), a_macro("mine"))]);
        assert!(!dir.parent().unwrap().join("evil.json").exists());
    };

    let with = |key: &str, value: Value| {
        let mut m = a_macro("a");
        m[key] = value;
        json!({ "macros": [m] }).to_string()
    };
    for text in [
        "".to_string(),
        "[]".into(),
        "{}".into(),
        r#"{"macros": [{"id""#.into(),
        with("id", json!("../../evil")),
        with("id", json!("/tmp/evil")),
        with("id", json!("")),
        with("speed", json!(0)),
        with("shortcut", json!("a")),
        with(
            "steps",
            json!([{ "type": "key", "code": 9999, "down": true }]),
        ),
        with("steps", json!([{ "type": "run", "command": "x" }])),
        json!({ "macros": [a_macro("a"), a_macro("a")] }).to_string(),
    ] {
        check("backup.invalid:macros", &text, &|d| {
            std::fs::write(d.join("macros/macros.json"), &text).unwrap()
        });
    }
    for text in ["{", "{}", r#"{"format":0}"#, r#"{"format":"1"}"#] {
        check("backup.invalid:macros", text, &|d| {
            std::fs::write(d.join("macros/format.json"), text).unwrap()
        });
    }
    for text in [
        "{",
        r#"{"interval_ms":0}"#,
        r#"{"button":"none"}"#,
        r#"{"stop_shortcut":"q"}"#,
    ] {
        check("backup.invalid:settings", text, &|d| {
            std::fs::write(d.join("settings/config.json"), text).unwrap()
        });
    }
    check("backup.invalid:macros", "missing group", &|d| {
        std::fs::remove_dir_all(d.join("macros")).unwrap()
    });
    check("backup.invalid:macros", "linked group", &|d| {
        std::fs::rename(d.join("macros"), d.join("elsewhere")).unwrap();
        symlink("elsewhere", d.join("macros")).unwrap();
    });
    check("backup.invalid:macros", "linked file", &|d| {
        std::fs::rename(d.join("macros/macros.json"), d.join("outside")).unwrap();
        symlink("../outside", d.join("macros/macros.json")).unwrap();
    });
    check("backup.invalid:macros", "huge file", &|d| {
        let file = std::fs::File::create(d.join("macros/macros.json")).unwrap();
        file.set_len((64 << 20) + 1).unwrap();
    });
    check("backup.too-new", "newer format", &|d| {
        std::fs::write(d.join("macros/format.json"), r#"{"format":2}"#).unwrap();
        std::fs::write(d.join("macros/macros.json"), "something new").unwrap();
    });
    assert!(c.notes("config", Duration::from_millis(200)).is_empty());
    assert!(
        c.notes("macros-changed", Duration::from_millis(50))
            .is_empty()
    );
}

/// Settings a later version adds are ignored, settings an older version did
/// not have get their default.
#[test]
fn unknown_settings_are_ignored_and_missing_ones_get_the_default() {
    let env = Env::new("bk-keys");
    write(config_file(&env), &custom());
    let dir = backup(&env, "in");
    std::fs::write(
        dir.join("settings/config.json"),
        r#"{"interval_ms":333,"new_setting":{"a":1}}"#,
    )
    .unwrap();
    let path = dir.to_str().unwrap();
    let (ok, _, err) = run(&env, &["backup", "import", path, "--groups", "settings"]);
    assert!(ok, "{err}");
    let mut expected = defaults();
    expected["interval_ms"] = json!(333);
    assert_eq!(read_json(&config_file(&env)), expected);
}

/// Recorded mouse movements make macros far longer than a request may be.
#[test]
fn long_macros_survive() {
    let (a, b) = (Env::new("bk-long-a"), Env::new("bk-long-b"));
    let mut long = a_macro("long");
    long["steps"] = (0..60_000)
        .map(|i| json!({ "delay_ms": 8, "type": "move", "dx": i % 7, "dy": -1 }))
        .collect();
    write_macro(&a, &long);
    let dir = private_dir(a.runtime.join("out"));
    let (_sa, _sb) = (a.daemon(), b.daemon());
    a.connect()
        .call("backup.export", json!({ "dir": dir }))
        .unwrap();
    assert!(
        std::fs::metadata(dir.join("macros/macros.json"))
            .unwrap()
            .len()
            > 2 << 20
    );
    b.connect()
        .call("backup.import", json!({ "dir": dir }))
        .unwrap();
    assert!(macros(&b) == [("long.json".to_string(), long)]);
}

/// With a running service, the command line goes through it: every client
/// learns about the settings, macros and hotkeys, and nothing starts.
#[test]
fn import_into_a_running_service_notifies_every_client() {
    let env = Env::new("bk-live");
    let dir = backup(&env, "in");
    let _service = env.daemon();
    let (mut a, mut b) = (env.connect(), env.connect());
    for c in [&mut a, &mut b] {
        c.hello();
        // The service may have announced its own start before the answer.
        c.notes.clear();
    }
    let (ok, _, err) = run(&env, &["backup", "import", dir.to_str().unwrap()]);
    assert!(ok, "{err}");
    for c in [&mut a, &mut b] {
        assert_eq!(c.call("config.get", json!({})).unwrap(), custom());
        let wait = Duration::from_millis(100);
        assert_eq!(c.notes("config", wait), [custom()]);
        let changed = c.notes("changed", wait);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0]["values"]["interval_ms"], 250);
        assert_eq!(c.notes("macros-changed", wait).len(), 1);
        let hotkeys = c.notes("shortcuts", wait).pop().unwrap();
        assert_eq!(hotkeys[0]["shortcut"], "CTRL+F2");
        assert_eq!(hotkeys[1]["id"], "macro:a");
        assert_idle(c);
    }
    let r = a
        .call("backup.import", json!({ "dir": dir, "groups": ["macros"] }))
        .unwrap();
    assert_eq!(
        r,
        json!({ "applied": ["macros"], "skipped": [], "warnings": [] })
    );
}
