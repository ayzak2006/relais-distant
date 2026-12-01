//! Tout ce qui est spécifique à Windows : capture d'écran, injection, dialogues.

mod capture;
mod input;
mod ui;

pub use capture::{Capture, CaptureParams, ScreenGeometry};
pub use input::Injector;
pub use ui::*;
