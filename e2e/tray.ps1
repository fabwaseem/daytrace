# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

# Opens the real tray menu through the app's own hidden window, reads it, and
# picks items. The mouse is not touched. Prints one line per step.
param([int]$AppPid)
$src = Get-Content "$PSScriptRoot/native.ps1" -Raw
Invoke-Expression $src.Substring($src.IndexOf('Add-Type'), $src.IndexOf('$top =') - $src.IndexOf('Add-Type'))
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class T {
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll")] public static extern uint GetMenuItemID(IntPtr m, int i);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetMenuString(IntPtr m, uint i, StringBuilder s, int n, uint f);
  [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr m, uint i, uint f);
}
"@
$w = [N]::Find($AppPid, "tray_icon_app")
function Open-TrayMenu {
  foreach ($b in 0x204, 0x205) { [void][T]::PostMessage($w, 6002, [IntPtr]1, [IntPtr]$b) }
  for ($i = 0; $i -lt 40; $i++) {
    Start-Sleep -Milliseconds 50
    $p = [N]::Find($AppPid, "#32768")
    if ($p -ne [IntPtr]::Zero) { $m = [N]::SendMessage($p, 0x1E1, [IntPtr]::Zero, [IntPtr]::Zero); if ($m -ne [IntPtr]::Zero) { return $m } }
  }
  throw "The tray menu did not open."
}
function Read-TrayMenu($m) {
  0..([T]::GetMenuItemCount($m) - 1) | ForEach-Object {
    $s = [Text.StringBuilder]::new(200); [void][T]::GetMenuString($m, $_, $s, 200, 0x400)
    if ($s.Length) { [pscustomobject]@{ Text = "$s"; Id = [T]::GetMenuItemID($m, $_); Off = [bool]([T]::GetMenuState($m, $_, 0x400) -band 3) } }
  }
}
function Close-TrayMenu { [void][T]::PostMessage($w, 0x1F, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Milliseconds 200 }
function Use-TrayItem($text) {
  $item = Read-TrayMenu (Open-TrayMenu) | Where-Object Text -eq $text
  Close-TrayMenu
  if (-not $item) { throw "No item '$text'." }
  [void][T]::PostMessage($w, 0x111, [IntPtr][int64]$item.Id, [IntPtr]::Zero); Start-Sleep -Milliseconds 1500
}
$m = Open-TrayMenu; $list = Read-TrayMenu $m; Close-TrayMenu
"menu: " + (($list | ForEach-Object { $_.Text + $(if ($_.Off) { " (off)" }) }) -join " | ")
Use-TrayItem "Pause until I resume"
$m = Open-TrayMenu; $list = Read-TrayMenu $m; Close-TrayMenu
"paused: " + (($list | ForEach-Object { $_.Text + $(if ($_.Off) { " (off)" }) }) -join " | ")
Use-TrayItem "Resume recording"
$m = Open-TrayMenu; $list = Read-TrayMenu $m; Close-TrayMenu
"resumed: " + $list[0].Text
Use-TrayItem "Review today"
"window: " + ([N]::Find($AppPid, "Tauri Window") -ne [IntPtr]::Zero)
Use-TrayItem "Quit and stop recording"
"stopped: " + (-not (Get-Process -Id $AppPid -ErrorAction SilentlyContinue))
