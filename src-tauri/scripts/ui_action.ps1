# Sollstice UI Automation action helper: find one visible control in the
# foreground window (or a window matched by -Window) and act on it.
# "invoke" prefers UI Automation patterns (Invoke, Toggle, SelectionItem,
# Expand, Legacy default action) and falls back to a real mouse click at the
# control centre. "click", "double_click" and "right_click" always click the
# control centre with the real pointer. "set_text" uses ValuePattern and
# refuses password fields. Password fields are never written or read.
# Output: one JSON object; "ok" is false with a message when the action failed.
param(
  [string]$Action = "invoke",
  [string]$Name = "",
  [string]$Role = "",
  [string]$AutomationId = "",
  [string]$Value = "",
  [int]$Index = 0,
  [string]$Window = "",
  [int]$ExcludePid = 0
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class SollsticeUiAction {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT pt);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT pt);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hWnd, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
  public static string ProcessName(uint pid) {
    try { return System.Diagnostics.Process.GetProcessById((int)pid).ProcessName.ToLowerInvariant() + ".exe"; } catch { return ""; }
  }
  public static string TitleOf(IntPtr h) {
    StringBuilder sb = new StringBuilder(512);
    GetWindowText(h, sb, 512);
    return sb.ToString();
  }
  public static IntPtr[] VisibleWindows(uint exclude) {
    var list = new System.Collections.Generic.List<IntPtr>();
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (!IsWindowVisible(h) || IsIconic(h)) return true;
      uint p;
      GetWindowThreadProcessId(h, out p);
      if (p == 0 || p == exclude) return true;
      if (TitleOf(h).Length == 0) return true;
      list.Add(h);
      return true;
    }, IntPtr.Zero);
    return list.ToArray();
  }
  public static IntPtr FindForegroundOther(uint exclude) {
    IntPtr fg = GetForegroundWindow();
    uint pid;
    GetWindowThreadProcessId(fg, out pid);
    if (fg != IntPtr.Zero && pid != exclude && TitleOf(fg).Length > 0) return fg;
    IntPtr[] all = VisibleWindows(exclude);
    return all.Length > 0 ? all[0] : IntPtr.Zero;
  }
  public static uint PidOf(IntPtr h) {
    uint pid;
    GetWindowThreadProcessId(h, out pid);
    return pid;
  }
  public static IntPtr RootAt(int x, int y) {
    POINT pt;
    pt.X = x;
    pt.Y = y;
    IntPtr h = WindowFromPoint(pt);
    if (h == IntPtr.Zero) return IntPtr.Zero;
    IntPtr root = GetAncestor(h, 2);
    return root != IntPtr.Zero ? root : h;
  }
  public static void ClickOn(IntPtr target, int x, int y, int which, int count) {
    // Never click blindly: the target (or another window of the same app, such
    // as its pop-up menu) must be in front and must own the window under the point.
    uint targetPid = PidOf(target);
    IntPtr fg = GetForegroundWindow();
    if (fg == IntPtr.Zero || (fg != target && PidOf(fg) != targetPid)) {
      throw new Exception("The target window is not in front, so Sollstice will not click blindly. Focus the window first (for example with manage_window focus).");
    }
    POINT pt;
    if (!SetCursorPos(x, y)) throw new Exception("Windows refused to move the pointer.");
    System.Threading.Thread.Sleep(80);
    GetCursorPos(out pt);
    if (Math.Abs(pt.X - x) > 2 || Math.Abs(pt.Y - y) > 2) {
      throw new Exception("The pointer did not reach (" + x + ", " + y + "); it is at (" + pt.X + ", " + pt.Y + ").");
    }
    IntPtr under = RootAt(x, y);
    if (under == IntPtr.Zero || PidOf(under) != targetPid) {
      throw new Exception("Another window is in front at (" + x + ", " + y + "), so Sollstice did not click there.");
    }
    uint down = 2, up = 4;
    if (which == 1) { down = 8; up = 16; }
    if (which == 2) { down = 32; up = 64; }
    for (int i = 0; i < count; i++) {
      mouse_event(down, 0, 0, 0, UIntPtr.Zero);
      System.Threading.Thread.Sleep(28);
      mouse_event(up, 0, 0, 0, UIntPtr.Zero);
      if (i + 1 < count) System.Threading.Thread.Sleep(95);
    }
  }
}
"@
[void][SollsticeUiAction]::SetProcessDpiAwarenessContext([IntPtr](-4))

$Action = $Action.Trim().ToLowerInvariant()
$script:result = [ordered]@{
  ok = $false; action = $Action; method = ""; window = ""; matched = $null;
  count = 0; index = 0; message = ""; candidates = @()
}
function Finish([bool]$ok, [string]$method, [string]$message) {
  $script:result.ok = $ok
  $script:result.method = $method
  $script:result.message = $message
  ConvertTo-Json -InputObject $script:result -Compress -Depth 5
  exit 0
}
function Normalize([string]$s) {
  if ($null -eq $s) { return "" }
  return (($s -replace '\s+', ' ').Trim().ToLowerInvariant())
}

# Find the target window.
$target = [IntPtr]::Zero
if ($Window.Trim().Length -gt 0) {
  $needle = $Window.Trim().ToLowerInvariant()
  $hits = New-Object System.Collections.ArrayList
  foreach ($h in [SollsticeUiAction]::VisibleWindows([uint32]$ExcludePid)) {
    $title = [SollsticeUiAction]::TitleOf($h)
    $p = [uint32]0
    [void][SollsticeUiAction]::GetWindowThreadProcessId($h, [ref]$p)
    $app = [SollsticeUiAction]::ProcessName($p)
    if ($title.ToLowerInvariant().Contains($needle) -or $app -eq $needle -or $app -eq ($needle + ".exe") -or $app.Replace(".exe", "") -eq $needle) {
      [void]$hits.Add($h)
    }
  }
  if ($hits.Count -eq 0) { Finish $false "" ("No open window matches '" + $Window + "'.") }
  if ($hits.Count -gt 1) {
    $names = @()
    foreach ($h in $hits) { $names += [SollsticeUiAction]::TitleOf($h) }
    $script:result.candidates = @($names)
    Finish $false "" ("Several windows match '" + $Window + "': " + ($names -join "; ") + ". Use more of the title.")
  }
  $target = $hits[0]
} else {
  $target = [SollsticeUiAction]::FindForegroundOther([uint32]$ExcludePid)
}
if ($target -eq [IntPtr]::Zero) { Finish $false "" "No other application window is open to act on." }
$script:result.window = [SollsticeUiAction]::TitleOf($target)
$root = $null
try { $root = [System.Windows.Automation.AutomationElement]::FromHandle($target) } catch { $root = $null }
if ($null -eq $root) { Finish $false "" "Windows UI Automation could not read the target window." }

$roleMap = @{
  'textbox' = 'edit'; 'input' = 'edit'; 'textfield' = 'edit'; 'link' = 'hyperlink';
  'radio' = 'radiobutton'; 'menu' = 'menuitem'; 'tab' = 'tabitem'; 'dropdown' = 'combobox';
  'select' = 'combobox'; 'label' = 'text'; 'dialog' = 'window'; 'check' = 'checkbox';
  'option' = 'listitem'; 'toggle' = 'checkbox'
}
$wantRole = Normalize $Role
if ($roleMap.ContainsKey($wantRole)) { $wantRole = $roleMap[$wantRole] }
$wantName = Normalize $Name
$wantId = Normalize $AutomationId
if ($wantName.Length -eq 0 -and $wantId.Length -eq 0) {
  Finish $false "" "Pass the control's accessible name or its automation id."
}

$filterParts = @()
if ($Name.Trim().Length -gt 0) { $filterParts += ("name containing '" + $Name.Trim() + "'") }
if ($wantRole.Length -gt 0) { $filterParts += ("role " + $wantRole) }
if ($AutomationId.Trim().Length -gt 0) { $filterParts += ("automation id '" + $AutomationId.Trim() + "'") }
$filterText = $filterParts -join ", "

$all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$found = New-Object System.Collections.ArrayList
$sample = New-Object System.Collections.ArrayList
$visited = 0
foreach ($candidate in $all) {
  if ($visited -ge 4000) { break }
  $visited++
  try {
    $c = $candidate.Current
    $crole = ($c.ControlType.ProgrammaticName -replace '^ControlType\.', '')
    $cname = [string]$c.Name
    $nname = Normalize $cname
    $naid = Normalize ([string]$c.AutomationId)
    if ($crole -notin @('Pane', 'Window', 'Group', 'Custom', 'ScrollBar', 'Thumb') -and $cname.Trim().Length -gt 0 -and $sample.Count -lt 40) {
      $short = $cname.Trim()
      if ($short.Length -gt 40) { $short = $short.Substring(0, 40) }
      [void]$sample.Add($crole + ' "' + $short + '"')
    }
    if ($wantId.Length -gt 0 -and $naid -ne $wantId) { continue }
    if ($wantRole.Length -gt 0 -and $crole.ToLowerInvariant() -ne $wantRole) { continue }
    if ($wantName.Length -gt 0 -and -not $nname.Contains($wantName)) { continue }
    $exact = ($wantName.Length -gt 0 -and $nname -eq $wantName) -or ($wantId.Length -gt 0 -and $naid -eq $wantId)
    $rect = $c.BoundingRectangle
    $hasRect = (-not [double]::IsInfinity($rect.X)) -and (-not [double]::IsInfinity($rect.Y)) -and $rect.Width -gt 0 -and $rect.Height -gt 0
    $bx = 0; $by = 0; $bw = 0; $bh = 0; $bounds = ""
    if ($hasRect) {
      $bx = [int]$rect.X; $by = [int]$rect.Y; $bw = [int]$rect.Width; $bh = [int]$rect.Height
      $bounds = "{0},{1} {2}x{3}" -f $bx, $by, $bw, $bh
    }
    [void]$found.Add([pscustomobject]@{
      el = $candidate; role = $crole; name = $cname.Trim(); exact = $exact; enabled = [bool]$c.IsEnabled;
      offscreen = [bool]$c.IsOffscreen; hasRect = $hasRect; x = [int]($bx + $bw / 2); y = [int]($by + $bh / 2);
      bounds = $bounds; left = $bx; top = $by
    })
  } catch {}
}

if ($found.Count -eq 0) {
  $hint = ""
  if ($sample.Count -gt 0) { $hint = " Some controls in this window: " + (($sample | Select-Object -First 12) -join ", ") + "." }
  Finish $false "" ("No control in '" + $script:result.window + "' matches " + $filterText + "." + $hint)
}
$candidates = @($found)
$exactOnes = @($found | Where-Object { $_.exact })
if ($exactOnes.Count -gt 0) { $candidates = $exactOnes }
$script:result.count = $candidates.Count

if ($Index -gt 0) {
  if ($Index -gt $candidates.Count) {
    Finish $false "" ("Only " + $candidates.Count + " control(s) match " + $filterText + "; index " + $Index + " is out of range.")
  }
  $chosen = $candidates[$Index - 1]
  $script:result.index = $Index
} elseif ($candidates.Count -gt 1) {
  $lines = @()
  $n = 0
  foreach ($m in ($candidates | Select-Object -First 8)) {
    $n++
    $stateText = ""
    if (-not $m.enabled) { $stateText = " (disabled)" }
    $lines += ("[{0}] {1} `"{2}`" at ({3}, {4}){5}" -f $n, $m.role, $m.name, $m.left, $m.top, $stateText)
  }
  $script:result.candidates = @($lines)
  Finish $false "" ("" + $candidates.Count + " controls match " + $filterText + ". Pass index (1-based) or a more exact name: " + ($lines -join "; "))
} else {
  $chosen = $candidates[0]
  $script:result.index = 1
}

$el = $chosen.el
$desc = "{0} `"{1}`"" -f $chosen.role, $chosen.name
$script:result.matched = [ordered]@{
  role = $chosen.role; name = $chosen.name; bounds = $chosen.bounds; x = $chosen.x; y = $chosen.y
}

# Bring the target window forward before actions that need real input.
if ($Action -in @('invoke', 'click', 'double_click', 'right_click', 'focus')) {
  try {
    [void][SollsticeUiAction]::SetForegroundWindow($target)
    Start-Sleep -Milliseconds 140
  } catch {}
}

$method = ""
$message = ""
switch ($Action) {
  'focus' {
    try { $el.SetFocus(); Start-Sleep -Milliseconds 120 } catch { Finish $false "" ("Windows refused to focus " + $desc + ": " + $_.Exception.Message) }
    $method = "SetFocus"
    $message = "Focused " + $desc + "."
  }
  'set_text' {
    $isPassword = $false
    try { $isPassword = [bool]$el.Current.IsPassword } catch {}
    if ($isPassword) {
      Finish $false "" ("The control " + $desc + " is a password field. Sollstice does not fill or read password fields; ask the user to type it.")
    }
    $vp = $null
    if (-not $el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
      Finish $false "" ("The control " + $desc + " does not support setting text through UI Automation. Click it, select its text and use type_text instead.")
    }
    try {
      if ($vp.Current.IsReadOnly) { Finish $false "" ("The control " + $desc + " is read-only.") }
      $vp.SetValue($Value)
      Start-Sleep -Milliseconds 90
      $now = [string]$vp.Current.Value
      if ($now -ne $Value) {
        Finish $false "" ("The control " + $desc + " did not accept the text; it now reads '" + $now + "'.")
      }
    } catch {
      Finish $false "" ("Windows refused to set the text of " + $desc + ": " + $_.Exception.Message)
    }
    $method = "ValuePattern"
    $message = "Set the text of " + $desc + " to '" + $Value + "'."
  }
  'invoke' {
    $done = $false
    $patterns = @(
      @([System.Windows.Automation.InvokePattern]::Pattern, 'Invoke'),
      @([System.Windows.Automation.TogglePattern]::Pattern, 'Toggle'),
      @([System.Windows.Automation.SelectionItemPattern]::Pattern, 'Select'),
      @([System.Windows.Automation.ExpandCollapsePattern]::Pattern, 'Expand'),
      @([System.Windows.Automation.LegacyIAccessiblePattern]::Pattern, 'DefaultAction')
    )
    foreach ($entry in $patterns) {
      $pattern = $null
      try {
        if (-not $el.TryGetCurrentPattern($entry[0], [ref]$pattern)) { continue }
        switch ($entry[1]) {
          'Invoke' { $pattern.Invoke() }
          'Toggle' { $pattern.Toggle() }
          'Select' { $pattern.Select() }
          'Expand' { $pattern.Expand() }
          'DefaultAction' { $pattern.DoDefaultAction() }
        }
        $method = $entry[1] + "Pattern"
        $done = $true
        break
      } catch {
        if ($entry[1] -eq 'Invoke') { continue }
        Finish $false "" ("Windows refused to " + $entry[1] + " " + $desc + ": " + $_.Exception.Message)
      }
    }
    if (-not $done) {
      if (-not $chosen.hasRect) {
        Finish $false "" ("The control " + $desc + " has no UI Automation action and no visible position to click.")
      }
      if ($chosen.offscreen) { Finish $false "" ("The control " + $desc + " is off screen. Scroll it into view first.") }
      try { [SollsticeUiAction]::ClickOn($target, $chosen.x, $chosen.y, 0, 1) } catch { Finish $false "" ("Could not click " + $desc + ": " + $_.Exception.Message) }
      $method = "mouse click at the control centre"
    }
    $message = "Invoked " + $desc + "."
  }
  'click' {
    if (-not $chosen.hasRect) { Finish $false "" ("The control " + $desc + " has no visible position on screen.") }
    if ($chosen.offscreen) { Finish $false "" ("The control " + $desc + " is off screen. Scroll it into view first.") }
    try { [SollsticeUiAction]::ClickOn($target, $chosen.x, $chosen.y, 0, 1) } catch { Finish $false "" ("Could not click " + $desc + ": " + $_.Exception.Message) }
    $method = "mouse click at the control centre"
    $message = "Clicked " + $desc + "."
  }
  'double_click' {
    if (-not $chosen.hasRect) { Finish $false "" ("The control " + $desc + " has no visible position on screen.") }
    if ($chosen.offscreen) { Finish $false "" ("The control " + $desc + " is off screen. Scroll it into view first.") }
    try { [SollsticeUiAction]::ClickOn($target, $chosen.x, $chosen.y, 0, 2) } catch { Finish $false "" ("Could not double-click " + $desc + ": " + $_.Exception.Message) }
    $method = "mouse double-click at the control centre"
    $message = "Double-clicked " + $desc + "."
  }
  'right_click' {
    if (-not $chosen.hasRect) { Finish $false "" ("The control " + $desc + " has no visible position on screen.") }
    if ($chosen.offscreen) { Finish $false "" ("The control " + $desc + " is off screen. Scroll it into view first.") }
    try { [SollsticeUiAction]::ClickOn($target, $chosen.x, $chosen.y, 1, 1) } catch { Finish $false "" ("Could not right-click " + $desc + ": " + $_.Exception.Message) }
    $method = "mouse right-click at the control centre"
    $message = "Right-clicked " + $desc + "."
  }
  'select' {
    $p = $null
    if (-not $el.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) {
      Finish $false "" ("The control " + $desc + " does not support selection. Try action click or invoke.")
    }
    try { $p.Select() } catch { Finish $false "" ("Windows refused to select " + $desc + ": " + $_.Exception.Message) }
    $method = "SelectionItemPattern"
    $message = "Selected " + $desc + "."
  }
  'toggle' {
    $p = $null
    if (-not $el.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) {
      Finish $false "" ("The control " + $desc + " does not support toggling. Try action click or invoke.")
    }
    try { $p.Toggle() } catch { Finish $false "" ("Windows refused to toggle " + $desc + ": " + $_.Exception.Message) }
    $method = "TogglePattern"
    $message = "Toggled " + $desc + "."
  }
  'expand' {
    $p = $null
    if (-not $el.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) {
      Finish $false "" ("The control " + $desc + " does not support expanding. Try action click or invoke.")
    }
    try { $p.Expand() } catch { Finish $false "" ("Windows refused to expand " + $desc + ": " + $_.Exception.Message) }
    $method = "ExpandCollapsePattern"
    $message = "Expanded " + $desc + "."
  }
  'collapse' {
    $p = $null
    if (-not $el.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) {
      Finish $false "" ("The control " + $desc + " does not support collapsing. Try action click or invoke.")
    }
    try { $p.Collapse() } catch { Finish $false "" ("Windows refused to collapse " + $desc + ": " + $_.Exception.Message) }
    $method = "ExpandCollapsePattern"
    $message = "Collapsed " + $desc + "."
  }
  default {
    Finish $false "" ("Unknown action '" + $Action + "'. Use invoke, click, double_click, right_click, set_text, focus, select, toggle, expand or collapse.")
  }
}
Start-Sleep -Milliseconds 80
Finish $true $method $message
