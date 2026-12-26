<h1 align="center">
  <img src="assets/readme/hero.svg" alt="Autoclicker" width="100%">
</h1>

<p align="center">
  Autoclicker and keyboard and mouse macros for Linux.
</p>

<p align="center">
  <a href="https://github.com/SirSnolte/tuxhub-autoclicker/releases/latest"><img src="https://img.shields.io/github/v/release/SirSnolte/tuxhub-autoclicker?style=for-the-badge&color=36a466&labelColor=15181d&label=release" alt="Latest release"></a>
  <a href="https://github.com/SirSnolte/tuxhub-autoclicker/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/SirSnolte/tuxhub-autoclicker/ci.yml?style=for-the-badge&labelColor=15181d&label=tests" alt="Test status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/SirSnolte/tuxhub-autoclicker?style=for-the-badge&color=36a466&labelColor=15181d" alt="License: MIT"></a>
  <br>
  <img src="https://img.shields.io/badge/Linux-supported-5fd08e?style=flat-square&logo=linux&logoColor=white&labelColor=15181d" alt="Linux supported">
  <a href="https://github.com/SirSnolte/tuxhub"><img src="https://img.shields.io/badge/Part%20of-tuxhub-5fd08e?style=flat-square&labelColor=15181d" alt="Part of tuxhub"></a>
</p>

<p align="center">
  <b><a href="#installation">Installation</a></b> ·
  <a href="#usage">Usage</a> ·
  <a href="#building">Building</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <img src="assets/readme/window.png" alt="The Autoclicker window" width="640">
</p>

Clicks and macro playback use a virtual input device (`/dev/uinput`), so they
work on Wayland and X11 and in every application.

Autoclicker is part of the [tuxhub](https://github.com/SirSnolte/tuxhub)
family of gaming tools for Linux. It works on its own, with its own window and
from the command line, and integrates with tuxhub, which shows the same
interface and adds global hotkeys.

> Automated input can violate the terms of service of online games, in
> particular games with anti-cheat software. Use it at your own risk.

## Features

- Left, right or middle mouse button; single click, double click or hold
- Interval from 1 ms, random variation, click limit and start delay
- Macros: record keyboard and mouse input, play it back with repetitions and
  adjustable speed, and edit steps and delays
- Global hotkeys in tuxhub: F8 starts or stops clicking, F9 starts or stops a
  recording, F10 stops everything. Each macro and the clicker's stop action
  can have their own hotkey.
- Stopping always releases all pressed keys and buttons.

## Installation

### With tuxhub

Install Autoclicker from the workshop in tuxhub (version 0.7.0 or newer).
tuxhub takes care of updates, starts the background service when needed and
shows the interface on its own page.

### Without tuxhub

Download the archive from the
[latest release](https://github.com/SirSnolte/tuxhub-autoclicker/releases/latest),
extract it and run:

```bash
./tuxhub-autoclicker install
```

This copies the tool to `~/.local/share/tuxhub-autoclicker/app`, adds it to
the application menu and links the command to `~/.local/bin`. tuxhub detects
this installation and updates it in place. `tuxhub-autoclicker uninstall`
removes it again; `--purge` also removes the settings and the macros.

### Requirements

Creating virtual input devices requires write access to `/dev/uinput`. Many
systems grant it already, for example when Steam is installed. Otherwise run:

```bash
tuxhub-autoclicker setup
```

or use **Set up input device access** in the window or in tuxhub. The page
first says what the password is for, then your system asks for it. The setup
installs a udev rule that grants access to the logged-in user
(`/etc/udev/rules.d/60-tuxhub-uinput.rules`, shared with the other tuxhub
tools that use uinput). Cancelling the password dialog changes nothing and is
not an error.

The rule applies to **every program you run**, not only to Autoclicker: each of
them can then click and type through a virtual device.

The first setup also installs two small helper scripts and a polkit policy,
so every later password dialog names its purpose instead of showing a raw
command:

| File | Purpose |
| --- | --- |
| `/usr/share/polkit-1/actions/io.github.sirsnolte.tuxhub.autoclicker.policy` | The texts of the password dialogs |
| `/usr/local/libexec/tuxhub-autoclicker/input-access` | Installs the udev rule and loads `uinput`; takes no arguments |
| `/usr/local/libexec/tuxhub-autoclicker/remove-access` | Removes the policy, both helpers and, unless Always Online needs it, the udev rule; takes no arguments |

`tuxhub-autoclicker uninstall` removes them again with the last installation
(asking for the password once). The shared udev rule goes too, unless Always
Online is installed. If you cancelled that, remove them by hand:

```bash
sudo rm -r /usr/share/polkit-1/actions/io.github.sirsnolte.tuxhub.autoclicker.policy /usr/local/libexec/tuxhub-autoclicker
sudo rm /etc/udev/rules.d/60-tuxhub-uinput.rules   # if no other tuxhub tool needs it
```

Recording macros requires read access to `/dev/input`, which members of the
`input` group have:

```bash
sudo usermod -aG input "$USER"   # log out and in again afterwards
```

Input devices are read only while a recording is active. Every key is stored
during a recording, so do not type passwords while recording.

## Usage

### Window and background service

`tuxhub-autoclicker` without arguments opens the window. It shows the same
interface as tuxhub. Settings, the virtual input devices and the macros
belong to a small background service, which the window and tuxhub start on
demand and share, so both always show the same state. The settings are stored
in `~/.config/tuxhub-autoclicker/config.json`.

When the last window or tuxhub closes, the service stops clicking, playback
and recording at once and exits. Global hotkeys are registered by tuxhub, so
they work while tuxhub is running.

### Command line

```bash
tuxhub-autoclicker click --interval 100 --button left --delay 3
tuxhub-autoclicker click -i 50 -m double -n 200
tuxhub-autoclicker record "Open inventory"        # Ctrl+C ends the recording
tuxhub-autoclicker play "Open inventory" -r 10 -s 1.5
tuxhub-autoclicker macros
tuxhub-autoclicker backup export ~/autoclicker-backup  # save to a new folder
tuxhub-autoclicker backup import ~/autoclicker-backup  # restore from it
```

The commands except `backup` run on their own, without the service. Ctrl+C stops clicking
and playback immediately. Macros are stored as JSON in
`~/.local/share/tuxhub-autoclicker/macros/`.

### Backup

tuxhub 0.15.0 and newer include the Autoclicker in their backups. The `backup`
commands above do the same without tuxhub and use the service if it runs.
Add `--groups settings` or `--groups macros` to save or restore only that
part; the rest stays as it is. Restoring the macros replaces all of them.
The folder has to be accessible only to you (mode 0700), which is how
`export` creates it.

## Building

```bash
cargo build --release
cargo test -- --test-threads=1
```

Building the window needs the WebKitGTK 4.1 and GTK 3 development packages
(`webkit2gtk4.1-devel` on Fedora, `libwebkit2gtk-4.1-dev` on Debian and
Ubuntu).

The device tests create virtual input devices. Playback tests grab their
device exclusively, so no input reaches the desktop. The recording test emits
only F24 on a dedicated test device. Tests are skipped when the required
permissions are missing. The service tests run the service in their own XDG
directories and only let the clicker count down, never click.

## License

MIT
