//! Dialogues, notifications, autorisations macOS, lancement à l'ouverture de session.

use super::ffi::*;
use std::process::Command;

/// Échappe une chaîne pour AppleScript.
fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn notify(title: &str, body: &str) {
    let script = format!("display notification \"{}\" with title \"{}\"", esc(body), esc(title));
    let _ = Command::new("osascript").args(["-e", &script]).spawn();
}

/// Boîte de dialogue texte. `None` si annulée.
pub fn ask(prompt: &str, default: &str, hidden: bool) -> Option<String> {
    let script = format!(
        "text returned of (display dialog \"{}\" default answer \"{}\"{} with title \"Relais Distant\" buttons {{\"Annuler\", \"OK\"}} default button \"OK\")",
        esc(prompt),
        esc(default),
        if hidden { " with hidden answer" } else { "" }
    );
    let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string())
}

/// Empêche la mise en veille système tant que l'app tourne (l'écran peut s'éteindre).
pub fn keep_awake() {
    let pid = std::process::id().to_string();
    // -i : pas de veille par inactivité ; -s : pas de veille système sur secteur.
    let _ = Command::new("caffeinate").args(["-i", "-s", "-w", &pid]).spawn();
}

/// Rallume l'écran à l'arrivée d'une connexion : écran éteint, il n'y a rien à capturer.
pub fn wake_display() {
    let _ = Command::new("caffeinate").args(["-u", "-t", "10"]).spawn();
}

/// L'agent est-il lancé depuis une app placée dans un dossier Applications ?
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("/Applications/"))
}

/// Ouvre un fichier ou une URL avec l'application par défaut.
pub fn open_path(path: &std::path::Path) {
    let _ = Command::new("open").arg(path).spawn();
}

/// L'autorisation d'enregistrement de l'écran est-elle déjà accordée (sans la redemander) ?
pub fn screen_access_available() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Vérifie (et demande si `prompt`) l'enregistrement d'écran et l'accessibilité.
pub fn check_permissions(prompt: bool) {
    unsafe {
        let screen = CGPreflightScreenCaptureAccess();
        if !screen && prompt {
            CGRequestScreenCaptureAccess();
        }
        let opts = cf_dict(&[(kAXTrustedCheckOptionPrompt, if prompt { kCFBooleanTrue } else { kCFBooleanFalse })]);
        let ax = AXIsProcessTrustedWithOptions(opts);
        CFRelease(opts);
        if !screen || !ax {
            let mut missing = vec![];
            if !screen {
                missing.push("Enregistrement de l'écran");
            }
            if !ax {
                missing.push("Accessibilité");
            }
            notify("Autorisations nécessaires", &format!("Réglages système › Confidentialité : {}", missing.join(" + ")));
        }
    }
}

fn launch_agent_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/LaunchAgents/com.relaisdistant.host.plist")
}

pub fn launch_at_login_enabled() -> bool {
    launch_agent_path().exists()
}

pub fn set_launch_at_login(on: bool) {
    let path = launch_agent_path();
    if !on {
        let _ = std::fs::remove_file(path);
        return;
    }
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.relaisdistant.host</string>
<key>ProgramArguments</key><array><string>{}</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>"#,
        exe.replace('&', "&amp;").replace('<', "&lt;")
    );
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, plist);
}
