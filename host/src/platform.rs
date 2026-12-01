//! Aiguillage vers l'implémentation de la plateforme courante : capture, injection,
//! dialogues, permissions, lancement automatique. Chaque module (`mac`, `win`) expose
//! exactement la même interface publique.

/// Type d'appareil annoncé au relais (voir `KINDS` côté `relay-worker`).
#[cfg(target_os = "macos")]
pub const DEVICE_KIND: &str = "mac";
#[cfg(windows)]
pub const DEVICE_KIND: &str = "windows";

/// Mot utilisé dans les textes affichés à l'utilisateur ("ce Mac", "ce PC"…).
#[cfg(target_os = "macos")]
pub const DEVICE_WORD: &str = "Mac";
#[cfg(windows)]
pub const DEVICE_WORD: &str = "PC";

#[cfg(target_os = "macos")]
pub use crate::mac::{
    ask, check_permissions, installed, keep_awake, launch_at_login_enabled, notify, open_path, screen_access_available, set_launch_at_login, wake_display,
    Capture, CaptureParams, Injector, ScreenGeometry,
};

#[cfg(windows)]
pub use crate::win::{
    ask, check_permissions, installed, keep_awake, launch_at_login_enabled, notify, open_path, screen_access_available, set_launch_at_login, wake_display,
    Capture, CaptureParams, Injector, ScreenGeometry,
};
