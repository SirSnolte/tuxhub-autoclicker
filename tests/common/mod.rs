//! Runs the tool as separate processes with their own XDG directories, so
//! nothing touches the real session.

// Not every test file needs every helper.
#![allow(dead_code)]

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub const EXE: &str = env!("CARGO_BIN_EXE_tuxhub-autoclicker");

/// Isolated home, XDG directories and a short runtime directory (socket
/// paths are limited to 108 bytes).
pub struct Env {
    pub root: PathBuf,
    pub runtime: PathBuf,
}

impl Env {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tag = format!("{}-{n}", std::process::id());
        let root = std::env::temp_dir().join(format!("tuxhub-autoclicker-{name}-{tag}"));
        let user_run = PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() }));
        let runtime = if user_run.is_dir() {
            user_run.join(format!("tac-{tag}"))
        } else {
            root.join("run")
        };
        for dir in [&root, &runtime] {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).unwrap();
        }
        Self { root, runtime }
    }

    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }
    pub fn config(&self) -> PathBuf {
        self.root.join("config")
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn socket(&self) -> PathBuf {
        self.runtime.join("tuxhub/autoclicker.sock")
    }

    pub fn command(&self, exe: &Path) -> Command {
        let mut cmd = Command::new(exe);
        cmd.env("HOME", self.home())
            .env("XDG_CONFIG_HOME", self.config())
            .env("XDG_DATA_HOME", self.data())
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("PATH", self.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd
    }

    /// `PATH` with a stand-in for `pkexec` first, so no test ever opens a
    /// real password dialog. It records each call in `pkexec-calls` and
    /// exits with the code in `pkexec-code`, by default 126 (cancelled).
    fn path(&self) -> String {
        let bin = self.root.join("bin");
        let fake = bin.join("pkexec");
        if !fake.exists() {
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(
                &fake,
                format!(
                    "#!/bin/sh\n\
                     printf '%s\\n' \"$*\" >>'{0}/pkexec-calls'\n\
                     cat >/dev/null\n\
                     exit \"$(cat '{0}/pkexec-code' 2>/dev/null || echo 126)\"\n",
                    self.root.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let rest = std::env::var("PATH").unwrap_or_default();
        format!("{}:{rest}", bin.display())
    }

    /// The `pkexec` calls so far, one line of arguments each.
    pub fn pkexec_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("pkexec-calls"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// Makes the stand-in for `pkexec` exit with `code`.
    pub fn pkexec_exits_with(&self, code: i32) {
        std::fs::write(self.root.join("pkexec-code"), code.to_string()).unwrap();
    }

    /// Starts the service in the foreground.
    pub fn daemon(&self) -> Guard {
        let child = self.command(Path::new(EXE)).arg("daemon").spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while UnixStream::connect(self.socket()).is_err() {
            assert!(Instant::now() < deadline, "the service did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        Guard(child)
    }

    pub fn connect(&self) -> Conn {
        let stream = UnixStream::connect(self.socket()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Conn {
            reader: BufReader::new(stream.try_clone().unwrap()),
            stream,
            next: 0,
            notes: Vec::new(),
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.runtime);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Kills a process that a failed test left running.
pub struct Guard(pub Child);

impl Guard {
    pub fn exits_within(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.0.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A connection to the service that keeps the notifications it skips.
pub struct Conn {
    pub stream: UnixStream,
    pub reader: BufReader<UnixStream>,
    pub next: u64,
    pub notes: Vec<Value>,
}

impl Conn {
    /// The next line, or `None` once the connection is closed.
    pub fn try_read(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(serde_json::from_str(&line).unwrap()),
        }
    }

    /// The error object of a refused request.
    pub fn refused(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        writeln!(
            self.stream,
            "{}",
            json!({ "id": id, "method": method, "params": params })
        )
        .unwrap();
        loop {
            let msg = self.read();
            if msg["id"] == json!(id) {
                return msg.get("error").cloned().expect("the request was accepted");
            }
            self.notes.push(msg);
        }
    }

    pub fn hello(&mut self) -> Value {
        self.call(
            "hello",
            json!({ "protocol": 1, "client": "test", "locale": "en" }),
        )
        .unwrap()
    }

    /// Notifications named `method` received within `wait`, including
    /// skipped ones.
    pub fn notes(&mut self, method: &str, wait: Duration) -> Vec<Value> {
        self.stream.set_read_timeout(Some(wait)).unwrap();
        while let Some(msg) = self.try_read() {
            self.notes.push(msg);
        }
        self.stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        self.notes
            .iter()
            .filter(|n| n["method"] == method)
            .map(|n| n["params"].clone())
            .collect()
    }

    pub fn read(&mut self) -> Value {
        let mut line = String::new();
        assert!(
            self.reader.read_line(&mut line).unwrap() > 0,
            "connection closed"
        );
        serde_json::from_str(&line).unwrap()
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        writeln!(
            self.stream,
            "{}",
            json!({ "id": id, "method": method, "params": params })
        )
        .unwrap();
        loop {
            let msg = self.read();
            if msg["id"] == json!(id) {
                return match msg.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or_default().to_string()),
                    None => Ok(msg["result"].clone()),
                };
            }
            self.notes.push(msg);
        }
    }

    /// Waits for the next notification `method`, including skipped ones.
    pub fn notification(&mut self, method: &str) -> Value {
        if let Some(i) = self.notes.iter().position(|m| m["method"] == method) {
            return self.notes.remove(i)["params"].clone();
        }
        loop {
            let msg = self.read();
            if msg["method"] == method {
                return msg["params"].clone();
            }
        }
    }
}
