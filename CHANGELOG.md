# Changelog

All notable changes are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [0.8.1] - 2026-12-22

### Changed

- The service socket, the window, the installation and the backup come from
  the crate that all tuxhub tools share, instead of a copy in this repository.

### Security

- Updated crates with known vulnerabilities. The build uses GitHub Actions
  pinned to commits.
- Only your user can read recorded macros. The folder of existing macros is
  closed for other users at the next start.
- The setup of the input access says that every program you run can click and
  type afterwards, not only Autoclicker.
- `uninstall` also removes the shared udev rule, unless Always Online is
  installed.

## [0.8.0] - 2026-12-12

### Changed

- The password dialog of the input device setup says what it is for (*Allow
  Autoclicker to click and type for you*) instead of showing a raw `sh -c`
  command. Each dialog runs its own polkit action
  (`io.github.sirsnolte.tuxhub.autoclicker.input-access` and
  `.remove-access`), which starts one fixed helper script that takes no
  arguments. The first setup installs the policy and the helpers; later
  setups use them.
- Right before the dialog, the window and the page in tuxhub say why the
  system asks for the password, and the status shows *Waiting for your
  password*. `tuxhub-autoclicker setup` prints the same line.
- Cancelling the password dialog is no longer reported as an error; the page
  goes back to where it was.
- `tuxhub-autoclicker uninstall` removes the policy and the helpers with the
  last installation, after saying why it asks for the password. The shared
  udev rule stays for the other tuxhub tools.

## [0.7.0] - 2026-12-12

### Changed

- The page is laid out like every other tuxhub page: a centred column of at
  most 960 px, with the tabs `Autoclicker` and `Macros` in a top bar that
  stays in place while the page scrolls. Inside tuxhub the page no longer
  sticks to the left edge.
- The anti-cheat notice, errors and the privacy note of the macros sit below
  the tabs instead of above them.
- The status card shows a dot that turns green while clicking and red on an
  error.
- The page ends with the version (`Autoclicker 0.7.0`).

## [0.6.0] - 2026-12-08

### Added

- Backup and restore with tuxhub 0.15.0 or newer (`backup.describe`,
  `backup.export` and `backup.import` on the live interface). The groups
  `settings` and `macros` (all macros with their hotkeys) can be restored
  separately; a group that is left out stays as it is. Restoring `macros`
  replaces all macros. A restore never starts clicking or playback.
- `tuxhub-autoclicker backup export <dir>` and `backup import <dir>` do the
  same without tuxhub. A restore is checked completely before anything
  changes and takes effect at once in a running service.

## [0.5.0] - 2026-10-25

Requires tuxhub 0.7.0 or newer.

### Changed

- tuxhub talks to the service over its live interface, the socket
  `$XDG_RUNTIME_DIR/tuxhub/autoclicker.sock`, and starts the service when
  needed. The window and the command line use the same socket. tuxhub's
  connection counts as a client: when the last client goes, clicking stops
  at once and the service exits after two seconds, as before.
- The service offers its basic settings (interval, random variation, button,
  mode, number of clicks, start delay, recording of mouse movements) and the
  actions `toggle`, `panic` and `setup` to every live client; changes reach
  all of them at once. Macros and the stop hotkey stay in the tool's own
  interface.
- A file that is not a socket in place of the socket is never removed; the
  service refuses to start instead. A line over 1 MiB, or one that is not a
  JSON object, closes only that connection.

### Removed

- tuxhub mode (`--tuxhub`) and the `configure` request, used by tuxhub 0.5
  and older.

## [0.4.0] - 2026-10-24

### Added

- Own window: `tuxhub-autoclicker` without arguments opens the same interface
  as in tuxhub, and tuxhub can open it from its menu.
- `install` and `uninstall` for an installation without tuxhub, with a
  launcher in the application menu and an icon. tuxhub detects such an
  installation.

### Changed

- Settings, devices and macros belong to a background service shared by the
  window and tuxhub. It stops everything and exits when the last of them
  closes. The settings move from tuxhub to
  `~/.config/tuxhub-autoclicker/config.json`; settings saved in tuxhub are
  imported once.

### Fixed

- The taskbar matches the window to its launcher and icon: the window reports
  its app id to the compositor.
- The page inside tuxhub no longer shows a stray pixel at the top left.

## [0.3.1] - 2026-10-24

### Changed

- The anti-cheat warning and the recording privacy notice can be closed and
  stay hidden afterwards.

## [0.3.0] - 2026-10-23

First public release.

### Added

- Autoclicker with single clicks, double clicks and holding, interval,
  random variation, click limit and start delay.
- Keyboard and mouse macros: recording, playback with repetitions and speed,
  and an editor for steps and delays.
- Integration with tuxhub: localized interface, settings, global hotkeys for
  clicking, recording and stopping, an optional stop hotkey and one hotkey
  per macro.
- Command line interface for clicking, recording and playback.

### Changed

- Interface rebuilt with Web Awesome and the tuxhub theme, so it matches
  tuxhub. Settings appear as rows with a hint below each label.
- Deleting a macro, scaling delays and error messages use the interface's own
  dialog and notice instead of browser dialogs.
- Follows the light or dark appearance reported by tuxhub.

[0.8.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.8.0
[0.7.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.7.0
[0.6.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.6.0
[0.5.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.5.0
[0.4.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.4.0
[0.3.1]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.3.1
[0.3.0]: https://github.com/SirSnolte/tuxhub-autoclicker/releases/tag/v0.3.0
