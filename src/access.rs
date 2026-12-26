//! Access to `/dev/uinput`, granted once with the administrator password.
//!
//! Every password dialog runs a polkit action of its own, so the dialog says
//! what the password is for. Each action starts one fixed helper script that
//! takes no arguments. The first setup cannot use them yet: it runs the
//! system shell once, which writes the policy and the helpers from this
//! program and then runs the setup helper. `uninstall` removes them again.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// udev rule that gives the logged-in user access to `/dev/uinput`. It is the
/// same file and text as in the other tuxhub tools, so one setup serves all.
pub const UDEV_RULE_PATH: &str = "/etc/udev/rules.d/60-tuxhub-uinput.rules";
pub const UDEV_RULE: &str =
    "KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"\n";

pub const ACTION_SETUP: &str = "io.github.sirsnolte.tuxhub.autoclicker.input-access";
pub const ACTION_REMOVE: &str = "io.github.sirsnolte.tuxhub.autoclicker.remove-access";
/// polkit reads actions only from this folder.
pub const POLICY_PATH: &str =
    "/usr/share/polkit-1/actions/io.github.sirsnolte.tuxhub.autoclicker.policy";
const POLICY_DIR: &str = "/usr/share/polkit-1/actions";
pub const HELPER_DIR: &str = "/usr/local/libexec/tuxhub-autoclicker";
pub const SETUP_HELPER: &str = "/usr/local/libexec/tuxhub-autoclicker/input-access";
pub const REMOVE_HELPER: &str = "/usr/local/libexec/tuxhub-autoclicker/remove-access";

const POLICY: &str = include_str!("../polkit/io.github.sirsnolte.tuxhub.autoclicker.policy");
const SETUP_SCRIPT: &str = include_str!("../polkit/input-access");
const REMOVE_SCRIPT: &str = include_str!("../polkit/remove-access");
/// Ends the files embedded in the first-setup script; checked by a test.
const HEREDOC_END: &str = "TUXHUB_AUTOCLICKER_EOF";

/// Shown right before the password dialog of the setup. The interfaces show
/// their own translation of the `authorizing` status.
pub const SETUP_NOTICE: &str = "Your system will ask for your password so that Autoclicker can click and type for you. After that, every program you run can do so.";
/// Shown right before the password dialog of `uninstall`.
pub const REMOVE_NOTICE: &str =
    "Your system will ask for your password to remove the system files of Autoclicker.";

/// How a password dialog ended. Cancelling it is no error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Cancelled,
}

/// One `pkexec` call: its arguments and what it gets on standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub args: Vec<String>,
    pub stdin: Vec<u8>,
}

/// `path` below `root`, so tests can stand in for the system folders.
fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

/// Whether `path` below `root` holds exactly `content`.
fn holds(root: &Path, path: &str, content: &str) -> bool {
    std::fs::read(under(root, path)).is_ok_and(|c| c == content.as_bytes())
}

/// Whether the policy and the helpers of this version are in place.
fn installed(root: &Path) -> bool {
    holds(root, POLICY_PATH, POLICY)
        && holds(root, SETUP_HELPER, SETUP_SCRIPT)
        && holds(root, REMOVE_HELPER, REMOVE_SCRIPT)
}

/// Writes one embedded file as root, from a quoted here-document, so the
/// shell expands nothing in it.
fn write_file(out: &mut String, path: &str, content: &str, mode: &str) {
    out.push_str(&format!("cat >'{path}.new' <<'{HEREDOC_END}'\n{content}"));
    if !content.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&format!(
        "{HEREDOC_END}\nchmod {mode} '{path}.new'\nmv -f '{path}.new' '{path}'\n"
    ));
}

/// The script of the first setup, read by `sh -s`. It only holds the files
/// of this program and fixed paths.
fn first_setup_script() -> String {
    let mut s = String::from("set -eu\numask 022\n");
    s.push_str(&format!("mkdir -p '{HELPER_DIR}' '{POLICY_DIR}'\n"));
    write_file(&mut s, SETUP_HELPER, SETUP_SCRIPT, "0755");
    write_file(&mut s, REMOVE_HELPER, REMOVE_SCRIPT, "0755");
    write_file(&mut s, POLICY_PATH, POLICY, "0644");
    s.push_str(&format!("exec '{SETUP_HELPER}'\n"));
    s
}

/// The `pkexec` call of the setup: the helper with its own dialog text if
/// this version installed it, otherwise the first setup.
pub fn setup_invocation(root: &Path) -> Invocation {
    if installed(root) {
        Invocation {
            args: vec![SETUP_HELPER.into()],
            stdin: Vec::new(),
        }
    } else {
        Invocation {
            args: vec!["/bin/sh".into(), "-s".into()],
            stdin: first_setup_script().into_bytes(),
        }
    }
}

/// The `pkexec` call that removes the policy and the helpers, or `None` if
/// none of them is there. The script also removes the shared udev rule unless
/// Always Online needs it; the helper of an earlier version kept it, so an
/// outdated one is not run.
pub fn remove_invocation(root: &Path) -> Option<Invocation> {
    if holds(root, REMOVE_HELPER, REMOVE_SCRIPT) {
        Some(Invocation {
            args: vec![REMOVE_HELPER.into()],
            stdin: Vec::new(),
        })
    } else if under(root, POLICY_PATH).exists() || under(root, HELPER_DIR).exists() {
        Some(Invocation {
            args: vec!["/bin/sh".into(), "-s".into()],
            stdin: REMOVE_SCRIPT.as_bytes().to_vec(),
        })
    } else {
        None
    }
}

/// Reads the exit code of `pkexec`: 126 and 127 mean the dialog was
/// cancelled or the password was not given.
pub fn outcome(code: Option<i32>) -> io::Result<Outcome> {
    match code {
        Some(0) => Ok(Outcome::Done),
        Some(126 | 127) => Ok(Outcome::Cancelled),
        Some(code) => Err(io::Error::other(format!(
            "the setup failed (exit code {code})"
        ))),
        None => Err(io::Error::other("the setup was stopped")),
    }
}

/// Runs `program` (`pkexec`, or a fake in tests) with the invocation. The
/// input is written before the dialog shows, so nothing waits for it.
pub fn run_with(program: &Path, inv: &Invocation) -> io::Result<Outcome> {
    let mut child = Command::new(program)
        .args(&inv.args)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let written = stdin.write_all(&inv.stdin);
    drop(stdin);
    let status = child.wait()?;
    // A cancelled dialog closes the pipe before the input is read.
    if status.success() {
        written?;
    }
    outcome(status.code())
}

/// Grants access to `/dev/uinput`. Asks for the password in a dialog of the
/// system; [`SETUP_NOTICE`] belongs right before it.
pub fn setup() -> io::Result<Outcome> {
    run_with(Path::new("pkexec"), &setup_invocation(Path::new("/")))
}

/// Removes the policy and the helpers, if they are there. Asks for the
/// password; [`REMOVE_NOTICE`] belongs right before it.
pub fn remove() -> io::Result<Option<Outcome>> {
    remove_invocation(Path::new("/"))
        .map(|inv| run_with(Path::new("pkexec"), &inv))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tuxhub-autoclicker-access-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, path: &str, content: &str) {
        let p = under(root, path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    /// The text of the element `tag` with `xml:lang="de"`, or without one.
    fn texts<'a>(action: &'a str, tag: &str) -> (Option<&'a str>, Option<&'a str>) {
        let find = |open: &str| {
            let start = action.find(open)? + open.len();
            let end = action[start..].find(&format!("</{tag}>"))?;
            Some(action[start..start + end].trim())
        };
        (
            find(&format!("<{tag}>")),
            find(&format!("<{tag} xml:lang=\"de\">")),
        )
    }

    #[test]
    fn policy_is_valid_xml() {
        let out = Command::new("xmllint")
            .args(["--noout", "--nonet", "-"])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                c.stdin.take().unwrap().write_all(POLICY.as_bytes())?;
                c.wait_with_output()
            })
            .expect("xmllint is installed");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn every_action_has_english_and_german_text_and_its_helper() {
        let actions: Vec<&str> = POLICY.split("<action id=\"").skip(1).collect();
        let ids: Vec<&str> = actions.iter().map(|a| &a[..a.find('"').unwrap()]).collect();
        assert_eq!(ids, [ACTION_SETUP, ACTION_REMOVE]);
        for (action, helper) in actions.iter().zip([SETUP_HELPER, REMOVE_HELPER]) {
            for tag in ["description", "message"] {
                let (en, de) = texts(action, tag);
                assert!(en.is_some_and(|t| !t.is_empty()), "{tag} in {action}");
                assert!(de.is_some_and(|t| !t.is_empty()), "{tag} de in {action}");
                assert_ne!(en, de);
            }
            assert!(action.contains(&format!(
                "<annotate key=\"org.freedesktop.policykit.exec.path\">{helper}</annotate>"
            )));
            for key in ["allow_any", "allow_inactive", "allow_active"] {
                assert!(action.contains(&format!("<{key}>auth_admin</{key}>")));
            }
        }
        assert_eq!(
            texts(actions[0], "message").0,
            Some("Allow your programs to click and type, so that Autoclicker can do it for you")
        );
    }

    #[test]
    fn helpers_are_valid_shell_and_take_no_arguments() {
        for script in [SETUP_SCRIPT, REMOVE_SCRIPT, &first_setup_script()] {
            let check = Command::new("sh")
                .args(["-n", "-c", script])
                .status()
                .unwrap();
            assert!(check.success(), "{script}");
        }
        for script in [SETUP_SCRIPT, REMOVE_SCRIPT] {
            // Run with an argument: refused before anything is touched.
            let out = Command::new("sh")
                .args(["-c", script, "helper", "/etc/passwd"])
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2));
            assert!(!script.contains("$1") && !script.contains("$@") && !script.contains("$*"));
        }
    }

    #[test]
    fn setup_helper_writes_the_shared_rule() {
        let line = format!("'{}'", UDEV_RULE.trim_end());
        assert!(SETUP_SCRIPT.contains(&line));
        assert!(SETUP_SCRIPT.contains(&format!("rule={UDEV_RULE_PATH}\n")));
        assert!(REMOVE_SCRIPT.contains(&format!("rule={UDEV_RULE_PATH}\n")));
        for path in [POLICY_PATH, SETUP_HELPER, REMOVE_HELPER] {
            assert!(REMOVE_SCRIPT.contains(&format!("rm -f {path}\n")), "{path}");
        }
    }

    #[test]
    fn removing_the_access_takes_the_shared_rule_unless_the_other_tool_is_there() {
        // Runs the real script with its fixed paths moved into a scratch
        // folder and stand-ins for udevadm and getent.
        let other_helper = "usr/local/libexec/tuxhub-always-online/x";
        let other_launcher =
            "home/.local/share/applications/io.github.sirsnolte.TuxhubAlwaysOnline.desktop";
        for (name, other, stays) in [
            ("alone", None, false),
            ("other-helper", Some(other_helper), true),
            ("other-launcher", Some(other_launcher), true),
        ] {
            let root =
                std::env::temp_dir().join(format!("tuxhub-ac-rule-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let put = |path: &str, text: &str| {
                let path = root.join(path.trim_start_matches('/'));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            };
            let r = root.display();
            put(
                "bin/udevadm",
                &format!("#!/bin/sh\necho \"$*\" >>'{r}/udevadm.log'\n"),
            );
            put(
                "bin/getent",
                &format!(
                    "#!/bin/sh\n[ \"$*\" = 'passwd 1000' ] && echo 'u:x:1000:1000::{r}/home:/bin/sh'\n"
                ),
            );
            for path in [UDEV_RULE_PATH, POLICY_PATH, SETUP_HELPER, REMOVE_HELPER] {
                put(path, "");
            }
            if let Some(other) = other {
                put(other, "");
            }
            let script = REMOVE_SCRIPT
                .replace("/usr/local/", &format!("{r}/usr/local/"))
                .replace("/usr/share/", &format!("{r}/usr/share/"))
                .replace("/etc/", &format!("{r}/etc/"))
                .replace("PATH=/usr/sbin", &format!("PATH={r}/bin:/usr/sbin"));
            let out = Command::new("sh")
                .args(["-c", &script])
                .env("PKEXEC_UID", "1000")
                .output()
                .unwrap();
            assert!(out.status.success(), "{name}: {out:?}");
            let there = |path: &str| root.join(path.trim_start_matches('/')).exists();
            assert_eq!(there(UDEV_RULE_PATH), stays, "{name}");
            assert!(!there(POLICY_PATH) && !there(HELPER_DIR), "{name}");
            let log = std::fs::read_to_string(root.join("udevadm.log")).unwrap_or_default();
            let reloaded = "control --reload-rules\ntrigger --name-match=uinput\n";
            assert_eq!(log, if stays { "" } else { reloaded }, "{name}");
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn first_setup_writes_the_files_unchanged_then_runs_the_helper() {
        for content in [POLICY, SETUP_SCRIPT, REMOVE_SCRIPT] {
            assert!(!content.lines().any(|l| l == HEREDOC_END));
        }
        // Run the script against a folder in place of `/`.
        let root = temp_dir("first-setup");
        let script = first_setup_script().replace("'/", &format!("'{}/", root.display()));
        let script = script.replace(
            &format!("exec '{}{SETUP_HELPER}'", root.display()),
            "echo helper-ran",
        );
        let out = Command::new("sh").args(["-c", &script]).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "helper-ran\n");
        assert!(installed(&root));
        let mode = |p: &str| {
            std::fs::metadata(under(&root, p))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(SETUP_HELPER), 0o755);
        assert_eq!(mode(REMOVE_HELPER), 0o755);
        assert_eq!(mode(POLICY_PATH), 0o644);
        assert!(first_setup_script().ends_with(&format!("exec '{SETUP_HELPER}'\n")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn setup_uses_the_helper_once_this_version_installed_it() {
        let root = temp_dir("setup");
        let first = setup_invocation(&root);
        assert_eq!(first.args, ["/bin/sh", "-s"]);
        assert_eq!(first.stdin, first_setup_script().into_bytes());

        put(&root, POLICY_PATH, POLICY);
        put(&root, SETUP_HELPER, SETUP_SCRIPT);
        put(&root, REMOVE_HELPER, REMOVE_SCRIPT);
        let next = setup_invocation(&root);
        assert_eq!(next.args, [SETUP_HELPER]);
        assert!(next.stdin.is_empty());

        // A helper of another version is written again.
        put(&root, SETUP_HELPER, "#!/bin/sh\nold\n");
        assert_eq!(setup_invocation(&root).args, ["/bin/sh", "-s"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remove_runs_only_when_something_is_there() {
        let root = temp_dir("remove");
        assert_eq!(remove_invocation(&root), None);
        // The shared udev rule alone is not removed.
        put(&root, UDEV_RULE_PATH, UDEV_RULE);
        assert_eq!(remove_invocation(&root), None);

        put(&root, POLICY_PATH, POLICY);
        let partial = remove_invocation(&root).unwrap();
        assert_eq!(partial.args, ["/bin/sh", "-s"]);
        assert_eq!(partial.stdin, REMOVE_SCRIPT.as_bytes());

        put(&root, REMOVE_HELPER, REMOVE_SCRIPT);
        let full = remove_invocation(&root).unwrap();
        assert_eq!(full.args, [REMOVE_HELPER]);
        assert!(full.stdin.is_empty());

        // The helper of an earlier version would keep the udev rule.
        put(&root, REMOVE_HELPER, "#!/bin/sh\nold\n");
        assert_eq!(remove_invocation(&root), Some(partial));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_interface_shows_the_same_notice() {
        let ui = include_str!("../ui/app.js");
        assert!(ui.contains(&format!("\"notice.password\": \"{SETUP_NOTICE}\"")));
    }

    #[test]
    fn cancelling_the_dialog_is_no_error() {
        assert_eq!(outcome(Some(0)).unwrap(), Outcome::Done);
        assert_eq!(outcome(Some(126)).unwrap(), Outcome::Cancelled);
        assert_eq!(outcome(Some(127)).unwrap(), Outcome::Cancelled);
        assert!(outcome(Some(1)).is_err());
        assert!(outcome(None).is_err());
    }

    /// A stand-in for `pkexec` that records its arguments and input.
    fn fake_pkexec(dir: &Path, code: i32) -> PathBuf {
        let fake = dir.join("pkexec");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >'{0}/args'\ncat >'{0}/stdin'\nexit {code}\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        fake
    }

    #[test]
    fn runs_pkexec_with_the_invocation() {
        let dir = temp_dir("run");
        let inv = Invocation {
            args: vec!["/bin/sh".into(), "-s".into()],
            stdin: b"echo hi\n".to_vec(),
        };
        assert_eq!(
            run_with(&fake_pkexec(&dir, 0), &inv).unwrap(),
            Outcome::Done
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("args")).unwrap(),
            "/bin/sh\n-s\n"
        );
        assert_eq!(std::fs::read(dir.join("stdin")).unwrap(), b"echo hi\n");

        assert_eq!(
            run_with(&fake_pkexec(&dir, 126), &inv).unwrap(),
            Outcome::Cancelled
        );
        assert!(run_with(&fake_pkexec(&dir, 3), &inv).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
