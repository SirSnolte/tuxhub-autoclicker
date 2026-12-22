//! Autoclicker and input macros for Linux, based on uinput.

use tuxhub_tool_kit::{Text, Tool};

pub mod access;
pub mod backup;
pub mod clicker;
pub mod config;
pub mod daemon;
pub mod device;
pub mod live;
pub mod macros;
pub mod player;
pub mod recorder;

pub static TOOL: Tool = Tool {
    id: "autoclicker",
    exe: "tuxhub-autoclicker",
    app_id: "io.github.sirsnolte.TuxhubAutoclicker",
    name: "Autoclicker",
    version: env!("CARGO_PKG_VERSION"),
    source_dir: env!("CARGO_MANIFEST_DIR"),
    generic_name: Text {
        en: "Autoclicker and macros",
        de: "Autoklicker und Makros",
    },
    comment: Text {
        en: "Click automatically and play keyboard and mouse macros",
        de: "Automatisch klicken und Makros für Tastatur und Maus abspielen",
    },
    categories: "Utility;Game;",
    keywords: "autoclicker;clicker;click;macro;mouse;keyboard;",
    // Beside the macros, which an update must not touch.
    install_folder: Some("app"),
};
