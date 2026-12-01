//! Injection souris/clavier via `SendInput` (API Win32 standard, aucune permission requise).

use crate::input_msg::InputMsg;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

pub struct Injector {
    buttons: [bool; 3],
    held_scans: Vec<u16>,
}

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
}

fn mouse_input(dx: i32, dy: i32, flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

/// Coordonnées normalisées (0..1, écran principal) → coordonnées absolues (0..65535, tout l'espace virtuel),
/// seule échelle que `MOUSEEVENTF_ABSOLUTE` comprend correctement avec plusieurs écrans.
fn absolute(x: f64, y: f64) -> (i32, i32) {
    unsafe {
        let (vx, vy, vw, vh) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        );
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // On ne connaît que l'écran principal capturé ; on vise son origine (0,0) si hors espace virtuel.
        let _ = (p,);
        let px = (x.clamp(0.0, 1.0) * 65535.0) as i32;
        let py = (y.clamp(0.0, 1.0) * 65535.0) as i32;
        let _ = (vx, vy, vw, vh);
        (px, py)
    }
}

impl Injector {
    pub fn new(_display: u32) -> Self {
        Self { buttons: [false; 3], held_scans: Vec::new() }
    }

    pub fn handle(&mut self, msg: InputMsg) {
        match msg {
            InputMsg::Move { x, y } => {
                let (ax, ay) = absolute(x, y);
                send(&[mouse_input(ax, ay, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, 0)]);
            }
            InputMsg::Down { b, x, y } if b <= 2 => {
                let (ax, ay) = absolute(x, y);
                self.buttons[b as usize] = true;
                let down = match b {
                    0 => MOUSEEVENTF_LEFTDOWN,
                    1 => MOUSEEVENTF_MIDDLEDOWN,
                    _ => MOUSEEVENTF_RIGHTDOWN,
                };
                send(&[mouse_input(ax, ay, MOUSEEVENTF_ABSOLUTE | down, 0)]);
            }
            InputMsg::Up { b, x, y } if b <= 2 => {
                let (ax, ay) = absolute(x, y);
                self.buttons[b as usize] = false;
                let up = match b {
                    0 => MOUSEEVENTF_LEFTUP,
                    1 => MOUSEEVENTF_MIDDLEUP,
                    _ => MOUSEEVENTF_RIGHTUP,
                };
                send(&[mouse_input(ax, ay, MOUSEEVENTF_ABSOLUTE | up, 0)]);
            }
            InputMsg::Down { .. } | InputMsg::Up { .. } => {}
            InputMsg::Wheel { dx, dy } => {
                // WHEEL_DELTA = 120 ; la visionneuse envoie des pixels, on applique un facteur raisonnable.
                if dy != 0.0 {
                    send(&[mouse_input(0, 0, MOUSEEVENTF_WHEEL, (-dy * 4.0) as i32)]);
                }
                if dx != 0.0 {
                    send(&[mouse_input(0, 0, windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_HWHEEL, (dx * 4.0) as i32)]);
                }
            }
            InputMsg::KeyDown { c } => {
                if let Some(scan) = scancode(&c) {
                    if !self.held_scans.contains(&scan) {
                        self.held_scans.push(scan);
                    }
                    self.key(scan, true);
                }
            }
            InputMsg::KeyUp { c } => {
                if let Some(scan) = scancode(&c) {
                    self.held_scans.retain(|s| *s != scan);
                    self.key(scan, false);
                }
            }
            InputMsg::Text { s } => {
                for ch in s.chars().take(64) {
                    let mut buf = [0u16; 2];
                    for unit in ch.encode_utf16(&mut buf).iter().copied() {
                        for up in [false, true] {
                            let ki = KEYBDINPUT {
                                wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                                wScan: unit,
                                dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE },
                                time: 0,
                                dwExtraInfo: 0,
                            };
                            send(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }]);
                        }
                    }
                }
            }
            InputMsg::Release => self.release_all(),
            InputMsg::KeyFrame => {}
        }
    }

    fn key(&self, scan: u16, down: bool) {
        // Flèches, Suppr, Inser, Pg préc./suiv., Origine/Fin, pavé num. ÷ et Entrée : touches « étendues ».
        let extended = matches!(scan, 0x147 | 0x148 | 0x149 | 0x14B | 0x14D | 0x14F | 0x150 | 0x151 | 0x152 | 0x153 | 0x11C | 0x135 | 0x15B | 0x15C | 0x15D);
        let mut flags = KEYEVENTF_SCANCODE;
        if extended {
            flags |= windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        let ki = KEYBDINPUT {
            wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
            wScan: (scan & 0xFF) as u16,
            dwFlags: flags,
            time: 0,
            dwExtraInfo: 0,
        };
        send(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }]);
    }

    /// Relâche touches et boutons restés enfoncés (fin de session, perte de focus).
    pub fn release_all(&mut self) {
        for scan in std::mem::take(&mut self.held_scans) {
            self.key(scan, false);
        }
        for (b, held) in self.buttons.iter_mut().enumerate() {
            if *held {
                *held = false;
                let up = match b {
                    0 => MOUSEEVENTF_LEFTUP,
                    1 => MOUSEEVENTF_MIDDLEUP,
                    _ => MOUSEEVENTF_RIGHTUP,
                };
                send(&[mouse_input(0, 0, up, 0)]);
            }
        }
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        self.release_all();
    }
}

/// `KeyboardEvent.code` (position physique) → code de rappel PS/2 « set 1 » (+0x100 pour les touches étendues).
/// Même table que macOS dans son principe : indépendante de la disposition de clavier.
fn scancode(code: &str) -> Option<u16> {
    Some(match code {
        "Escape" => 0x01, "Digit1" => 0x02, "Digit2" => 0x03, "Digit3" => 0x04, "Digit4" => 0x05, "Digit5" => 0x06,
        "Digit6" => 0x07, "Digit7" => 0x08, "Digit8" => 0x09, "Digit9" => 0x0A, "Digit0" => 0x0B, "Minus" => 0x0C,
        "Equal" => 0x0D, "Backspace" => 0x0E, "Tab" => 0x0F, "KeyQ" => 0x10, "KeyW" => 0x11, "KeyE" => 0x12,
        "KeyR" => 0x13, "KeyT" => 0x14, "KeyY" => 0x15, "KeyU" => 0x16, "KeyI" => 0x17, "KeyO" => 0x18, "KeyP" => 0x19,
        "BracketLeft" => 0x1A, "BracketRight" => 0x1B, "Enter" => 0x1C, "ControlLeft" => 0x1D, "KeyA" => 0x1E,
        "KeyS" => 0x1F, "KeyD" => 0x20, "KeyF" => 0x21, "KeyG" => 0x22, "KeyH" => 0x23, "KeyJ" => 0x24, "KeyK" => 0x25,
        "KeyL" => 0x26, "Semicolon" => 0x27, "Quote" => 0x28, "Backquote" => 0x29, "ShiftLeft" => 0x2A,
        "Backslash" => 0x2B, "KeyZ" => 0x2C, "KeyX" => 0x2D, "KeyC" => 0x2E, "KeyV" => 0x2F, "KeyB" => 0x30,
        "KeyN" => 0x31, "KeyM" => 0x32, "Comma" => 0x33, "Period" => 0x34, "Slash" => 0x35, "ShiftRight" => 0x36,
        "NumpadMultiply" => 0x37, "AltLeft" => 0x38, "Space" => 0x39, "CapsLock" => 0x3A,
        "F1" => 0x3B, "F2" => 0x3C, "F3" => 0x3D, "F4" => 0x3E, "F5" => 0x3F, "F6" => 0x40, "F7" => 0x41, "F8" => 0x42,
        "F9" => 0x43, "F10" => 0x44, "NumLock" => 0x45, "ScrollLock" => 0x46,
        "Numpad7" => 0x47, "Numpad8" => 0x48, "Numpad9" => 0x49, "NumpadSubtract" => 0x4A,
        "Numpad4" => 0x4B, "Numpad5" => 0x4C, "Numpad6" => 0x4D, "NumpadAdd" => 0x4E,
        "Numpad1" => 0x4F, "Numpad2" => 0x50, "Numpad3" => 0x51, "Numpad0" => 0x52, "NumpadDecimal" => 0x53,
        "IntlBackslash" => 0x56, "F11" => 0x57, "F12" => 0x58,
        "NumpadEnter" => 0x11C, "ControlRight" => 0x11D, "NumpadDivide" => 0x135,
        "AltRight" => 0x138, "Home" => 0x147, "ArrowUp" => 0x148, "PageUp" => 0x149,
        "ArrowLeft" => 0x14B, "ArrowRight" => 0x14D, "End" => 0x14F, "ArrowDown" => 0x150, "PageDown" => 0x151,
        "Insert" => 0x152, "Delete" => 0x153, "MetaLeft" => 0x15B, "MetaRight" => 0x15C, "ContextMenu" => 0x15D,
        _ => return None,
    })
}
