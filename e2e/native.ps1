# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

# Talks to the app's own native windows. Never moves the mouse.
param([int]$AppPid)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class N {
  public delegate bool D(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(D d, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  public static IntPtr Find(uint pid, string cls) {
    IntPtr f = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) { var s = new StringBuilder(99); GetClassName(h, s, 99); if (s.ToString() == cls) f = h; } return f == IntPtr.Zero; }, IntPtr.Zero);
    return f;
  }
}
"@
$top = [N]::Find($AppPid, "Tauri Window")
$b = [N]::FindWindowEx($top, [IntPtr]::Zero, "DaytraceMaximizeArea", [NullString]::Value)
# Above the page: walking down from it must reach the page.
$below = $b; $first = $false
$page = [N]::FindWindowEx($top, [IntPtr]::Zero, "WRY_WEBVIEW", [NullString]::Value)
while (($below = [N]::GetWindow($below, 2)) -ne [IntPtr]::Zero) { if ($below -eq $page) { $first = $true } }
$hit = [N]::SendMessage($b, 0x84, [IntPtr]::Zero, [IntPtr]::Zero)
$was = [N]::IsZoomed($top)
[void][N]::SendMessage($b, 0xA2, [IntPtr]9, [IntPtr]::Zero); Start-Sleep -Milliseconds 700
$now = [N]::IsZoomed($top)
[void][N]::SendMessage($b, 0xA2, [IntPtr]9, [IntPtr]::Zero); Start-Sleep -Milliseconds 500
"$first $hit $was $now $([N]::IsZoomed($top))"
