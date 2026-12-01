//! Dialogues (via PowerShell, présent sur tout Windows pris en charge), lancement à
//! l'ouverture de session (registre), anti-veille. Pas de permission à demander sous Windows.

use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "RelaisDistantAgent";

fn ps(script: &str) -> Option<String> {
    let out = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

pub fn notify(title: &str, body: &str) {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $n = New-Object System.Windows.Forms.NotifyIcon; \
         $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; \
         $n.BalloonTipTitle = '{}'; $n.BalloonTipText = '{}'; $n.ShowBalloonTip(6000); Start-Sleep -Seconds 6; $n.Dispose()",
        ps_escape(title), ps_escape(body)
    );
    let _ = Command::new("powershell.exe").creation_flags(CREATE_NO_WINDOW).args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script]).spawn();
}

/// Boîte de dialogue texte (`hidden` = champ mot de passe). `None` si annulée.
pub fn ask(prompt: &str, default: &str, hidden: bool) -> Option<String> {
    let field = if hidden {
        "$tb = New-Object System.Windows.Forms.MaskedTextBox; $tb.PasswordChar = '•';"
    } else {
        "$tb = New-Object System.Windows.Forms.TextBox; $tb.Text = '__DEFAULT__';"
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
         $f = New-Object System.Windows.Forms.Form; $f.Text = 'Relais Distant'; $f.StartPosition = 'CenterScreen'; \
         $f.Width = 420; $f.Height = 170; $f.TopMost = $true; $f.FormBorderStyle = 'FixedDialog'; $f.MaximizeBox = $false; $f.MinimizeBox = $false; \
         $l = New-Object System.Windows.Forms.Label; $l.Text = '{}'; $l.AutoSize = $false; $l.Width = 380; $l.Height = 40; $l.Left = 15; $l.Top = 15; $f.Controls.Add($l); \
         {} $tb.Left = 15; $tb.Top = 60; $tb.Width = 380; $f.Controls.Add($tb); \
         $ok = New-Object System.Windows.Forms.Button; $ok.Text = 'OK'; $ok.Left = 220; $ok.Top = 95; $ok.DialogResult = 'OK'; $f.Controls.Add($ok); \
         $cancel = New-Object System.Windows.Forms.Button; $cancel.Text = 'Annuler'; $cancel.Left = 305; $cancel.Top = 95; $cancel.DialogResult = 'Cancel'; $f.Controls.Add($cancel); \
         $f.AcceptButton = $ok; $f.CancelButton = $cancel; $f.Add_Shown({{$tb.Focus()}}); \
         if ($f.ShowDialog() -eq 'OK') {{ Write-Output $tb.Text }} else {{ exit 1 }}",
        ps_escape(prompt),
        field.replace("__DEFAULT__", &ps_escape(default))
    );
    ps(&script)
}

/// Empêche la mise en veille système et l'extinction de l'écran tant que l'agent tourne.
pub fn keep_awake() {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe {
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
    }
}

/// Rallume l'écran à l'arrivée d'une connexion (simule un mouvement de souris minime, sans effet visible).
pub fn wake_display() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
}

/// L'agent est-il lancé depuis un dossier Program Files (installation, pas un essai depuis le bureau) ?
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|p| {
        let s = p.to_string_lossy().to_lowercase();
        s.contains(r"\program files\") || s.contains(r"\program files (x86)\")
    })
}

/// Ouvre un fichier ou une URL avec l'application par défaut.
pub fn open_path(path: &std::path::Path) {
    let _ = Command::new("cmd").creation_flags(CREATE_NO_WINDOW).args(["/C", "start", "", &path.display().to_string()]).spawn();
}

/// Rien à demander : Windows n'exige pas d'autorisation pour capturer l'écran ou injecter des entrées.
pub fn check_permissions(_prompt: bool) {}

/// Windows ne demande pas d'autorisation pour capturer l'écran : toujours vrai.
pub fn screen_access_available() -> bool {
    true
}

fn run_key(write: bool) -> std::io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, if write { KEY_WRITE } else { KEY_READ })
}

pub fn launch_at_login_enabled() -> bool {
    run_key(false).and_then(|k| k.get_value::<String, _>(RUN_NAME)).is_ok()
}

pub fn set_launch_at_login(on: bool) {
    let Ok(key) = run_key(true) else { return };
    if on {
        if let Ok(exe) = std::env::current_exe() {
            let _ = key.set_value(RUN_NAME, &exe.display().to_string());
        }
    } else {
        let _ = key.delete_value(RUN_NAME);
    }
}
