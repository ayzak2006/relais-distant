//! Tout ce qui est spécifique à macOS : capture d'écran, injection, dialogues natifs.

mod capture;
mod ffi;
mod input;
mod ui;

pub use capture::{Capture, CaptureParams, ScreenGeometry};
pub use input::Injector;
pub use ui::*;
