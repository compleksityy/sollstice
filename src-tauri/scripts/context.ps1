# Sollstice context helper: list the visible interface elements of the window the
# user was last working in. Read-only UI Automation; never clicks or types.
# Output: a JSON array of { role, name, enabled, bounds }.
param(
  [int]$MaxElements = 25,
  [int]$ExcludePid = 0
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class SollsticeNative {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  public static IntPtr FindTarget(uint exclude) {
    IntPtr fg = GetForegroundWindow();
    uint pid;
    GetWindowThreadProcessId(fg, out pid);
    if (fg != IntPtr.Zero && pid != exclude) return fg;
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (!IsWindowVisible(h)) return true;
      uint p;
      GetWindowThreadProcessId(h, out p);
      if (p == 0 || p == exclude) return true;
      StringBuilder sb = new StringBuilder(256);
      GetWindowText(h, sb, 256);
      if (sb.Length == 0) return true;
      found = h;
      return false;
    }, IntPtr.Zero);
    return found;
  }
}
"@
$target = [SollsticeNative]::FindTarget([uint32]$ExcludePid)
if ($target -eq [IntPtr]::Zero) {
  Write-Output '[]'
  exit 0
}
$window = [System.Windows.Automation.AutomationElement]::FromHandle($target)
if ($null -eq $window) {
  Write-Output '[]'
  exit 0
}
$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
$script:items = New-Object System.Collections.ArrayList
function Walk([System.Windows.Automation.AutomationElement]$el, [int]$depth) {
  if ($depth -gt 4 -or $script:items.Count -ge $MaxElements) { return }
  $child = $null
  try { $child = $walker.GetFirstChild($el) } catch { return }
  while ($null -ne $child -and $script:items.Count -lt $MaxElements) {
    try {
      $c = $child.Current
      $name = [string]$c.Name
      if ($name.Length -gt 120) { $name = $name.Substring(0, 120) }
      $rect = $c.BoundingRectangle
      $bounds = ''
      if (-not [double]::IsInfinity($rect.X) -and -not [double]::IsInfinity($rect.Y) -and $rect.Width -gt 0 -and $rect.Height -gt 0) {
        $bounds = "{0},{1} {2}x{3}" -f [int]$rect.X, [int]$rect.Y, [int]$rect.Width, [int]$rect.Height
      }
      $role = ($c.ControlType.ProgrammaticName -replace '^ControlType\.', '')
      $script:items.Add([ordered]@{ role = $role; name = $name; enabled = [bool]$c.IsEnabled; bounds = $bounds }) | Out-Null
    } catch {}
    Walk $child ($depth + 1)
    if ($script:items.Count -ge $MaxElements) { return }
    try { $child = $walker.GetNextSibling($child) } catch { break }
  }
}
Walk $window 0
ConvertTo-Json -InputObject @($script:items) -Compress -Depth 3
