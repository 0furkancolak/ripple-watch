use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

#[cfg(test)]
mod tests;

pub const PROGRAM: &str = "powershell.exe";

const TITLE_VARIABLE: &str = "RIPPLE_WATCH_NOTIFICATION_TITLE";
const TEXT_VARIABLE: &str = "RIPPLE_WATCH_NOTIFICATION_TEXT";

/// The texts are variables and never part of the code. The icon has to stay for a while, because the
/// notification disappears with it.
const SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$icon = New-Object System.Windows.Forms.NotifyIcon
$icon.Icon = [System.Drawing.SystemIcons]::Information
$icon.Visible = $true
$icon.ShowBalloonTip(5000, $env:RIPPLE_WATCH_NOTIFICATION_TITLE, $env:RIPPLE_WATCH_NOTIFICATION_TEXT, 'None')
Start-Sleep -Seconds 6
$icon.Dispose()";

pub fn command(title: &str, text: &str) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env(TITLE_VARIABLE, title)
        .env(TEXT_VARIABLE, text)
        .creation_flags(CREATE_NO_WINDOW);
    command
}
