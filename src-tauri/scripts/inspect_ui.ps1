# Sollstice screen inspector: read the visible controls, their text and state
# from the foreground window (or a window matched by -Window) with Windows UI
# Automation. Read-only: it never clicks, types or changes anything. Password
# fields are marked and their value is never read.
# Output: one JSON object { window, process, elements: [ { role, name, value,
# enabled, bounds, x, y, password, focused } ] }.
param(
  [int]$MaxElements = 60,
  [int]$ExcludePid = 0,
  [string]$Window = ""
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class SollsticeInspect {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  public static string ProcessName(uint pid) {
    try { return System.Diagnostics.Process.GetProcessById((int)pid).ProcessName.ToLowerInvariant() + ".exe"; } catch { return ""; }
  }
  public static string TitleOf(IntPtr h) {
    StringBuilder sb = new StringBuilder(512);
    GetWindowText(h, sb, 512);
    return sb.ToString();
  }
  public static IntPtr FindTarget(uint exclude, string filter) {
    IntPtr fg = GetForegroundWindow();
    uint pid;
    GetWindowThreadProcessId(fg, out pid);
    if (filter.Length == 0 && fg != IntPtr.Zero && pid != exclude) return fg;
    string needle = filter.Trim().ToLowerInvariant();
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (!IsWindowVisible(h) || IsIconic(h)) return true;
      uint p;
      GetWindowThreadProcessId(h, out p);
      if (p == 0 || p == exclude) return true;
      string title = TitleOf(h);
      if (title.Length == 0) return true;
      if (needle.Length == 0) { found = h; return false; }
      string app = ProcessName(p);
      if (title.ToLowerInvariant().Contains(needle) || app == needle || app == needle + ".exe" || app.Replace(".exe", "") == needle) {
        found = h;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
[void][SollsticeInspect]::SetProcessDpiAwarenessContext([IntPtr](-4))
$result = [ordered]@{ window = ""; process = ""; elements = @() }
$target = [SollsticeInspect]::FindTarget([uint32]$ExcludePid, $Window)
if ($target -ne [IntPtr]::Zero) {
  $result.window = [SollsticeInspect]::TitleOf($target)
  $targetPid = [uint32]0
  [void][SollsticeInspect]::GetWindowThreadProcessId($target, [ref]$targetPid)
  $result.process = [SollsticeInspect]::ProcessName($targetPid)
  try {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($target)
    if ($null -ne $root) {
      $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      $items = New-Object System.Collections.ArrayList
      $textRoles = @('Edit', 'Document', 'ComboBox')
      $visited = 0
      foreach ($el in $all) {
        if ($items.Count -ge $MaxElements -or $visited -ge 4000) { break }
        $visited++
        try {
          $c = $el.Current
          $role = ($c.ControlType.ProgrammaticName -replace '^ControlType\.', '')
          $name = [string]$c.Name
          if ($name.Length -gt 140) { $name = $name.Substring(0, 140) }
          $name = ($name -replace '\s+', ' ').Trim()
          $password = [bool]$c.IsPassword
          $value = ''
          if (-not $password -and $textRoles -contains $role) {
            $vp = $null
            if ($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
              try { $value = [string]$vp.Current.Value } catch { $value = '' }
              if ($value.Length -gt 160) { $value = $value.Substring(0, 160) }
              $value = ($value -replace '\s+', ' ').Trim()
            }
          }
          $enabled = [bool]$c.IsEnabled
          $focused = [bool]$c.HasKeyboardFocus
          $rect = $c.BoundingRectangle
          $bounds = ''
          $bx = 0
          $by = 0
          if (-not [double]::IsInfinity($rect.X) -and -not [double]::IsInfinity($rect.Y) -and $rect.Width -gt 0 -and $rect.Height -gt 0) {
            $bx = [int]$rect.X
            $by = [int]$rect.Y
            $bounds = "{0},{1} {2}x{3}" -f $bx, $by, [int]$rect.Width, [int]$rect.Height
          }
          $offscreen = [bool]$c.IsOffscreen
          if ($name.Length -eq 0 -and $value.Length -eq 0 -and -not $password -and -not $focused) { continue }
          if ($offscreen -and $bounds.Length -eq 0) { continue }
          $items.Add([ordered]@{
            role = $role; name = $name; value = $value; enabled = $enabled; bounds = $bounds;
            x = $bx; y = $by; password = $password; focused = $focused
          }) | Out-Null
        } catch {}
      }
      $result.elements = @($items)
    }
  } catch {}
}
ConvertTo-Json -InputObject $result -Compress -Depth 4
