$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}

$work = Join-Path $env:RUNNER_TEMP ('wallpaper-visual-' + [guid]::NewGuid().ToString('N'))
New-Item -Path $work -ItemType Directory -ErrorAction Stop | Out-Null
$archive = Join-Path $work 'mpv.zip'
$mpvDir = Join-Path $work 'mpv'
$fixture = Join-Path $work 'animation.gif'
$stdoutPath = Join-Path $work 'host-out.txt'
$stderrPath = Join-Path $work 'host-error.txt'
$asset = 'https://github.com/mpv-player/mpv/releases/download/git-release/mpv-v0.42.0-dev-gaf4a2cd74-50751117642-x86_64-pc-windows-msvc.zip'
$expectedHash = 'ad75fc67429a0ec73738e124960364a78f7eff645f8b277e8c7e5b038cb6b06c'

try {
    Invoke-WebRequest -Uri $asset -OutFile $archive -TimeoutSec 90
} catch {
    Write-Output 'INCONCLUSIVE: pinned mpv development build was unavailable.'
    exit 0
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expectedHash) {
    throw 'Downloaded mpv archive did not match the pinned SHA-256.'
}
Expand-Archive -LiteralPath $archive -DestinationPath $mpvDir
$players = @(Get-ChildItem -LiteralPath $mpvDir -Filter 'mpv.exe' -File -Recurse)
if ($players.Count -ne 1) { throw 'Expected exactly one mpv.exe in the verified archive.' }
$mpv = $players[0].FullName

# Two solid synthetic frames, 500 ms each; there is no audio.
$gif = 'R0lGODlhQABAAIEAAPAQwAAAAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQAMgAAACwAAAAAQABAAAAIaQABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJsqXLlzBjypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtKnTp1CjSp1KtarVq1izagUQEAAh+QQBMgABACwAAAAAQABAAIEQ4FAAAAAAAAAAAAAIaQABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJsqXLlzBjypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtKnTp1CjSp1KtarVq1izagUQEAA7'
[System.IO.File]::WriteAllBytes($fixture, [Convert]::FromBase64String($gif))
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WallpaperWindowProbe {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint command);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, UIntPtr wParam, IntPtr lParam, uint flags, uint timeout, out UIntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder name, int size);
    static string ClassName(IntPtr hwnd) {
        if (hwnd == IntPtr.Zero) return "none";
        var name = new StringBuilder(256); return GetClassNameW(hwnd, name, name.Capacity) > 0 ? name.ToString() : "unknown";
    }
    public static string PointChain(int x, int y) {
        var current = WindowFromPoint(new Point { X=x, Y=y }); var result = "";
        for (int i=0; i<8 && current != IntPtr.Zero; i++) { if (i>0) result += " > "; result += ClassName(current); current = GetParent(current); }
        return result;
    }
    public static IntPtr HideTerminalAt(int x, int y) {
        IntPtr hit = WindowFromPoint(new Point { X=x, Y=y });
        IntPtr root = GetAncestor(hit, 2);
        if (ClassName(root) != "CASCADIA_HOSTING_WINDOW_CLASS") return IntPtr.Zero;
        ShowWindow(root, 0);
        return root;
    }
    public static void RestoreTerminal(IntPtr hwnd) { if (hwnd != IntPtr.Zero) ShowWindow(hwnd, 8); }
    public static string DesktopTopology() {
        IntPtr previous = IntPtr.Zero; var rows = new System.Collections.Generic.List<string>();
        for (int i=0; i<512; i++) {
            IntPtr window = FindWindowExW(IntPtr.Zero, previous, null, null);
            if (window == IntPtr.Zero || window == previous) break;
            string cls = ClassName(window);
            if (cls == "Progman" || cls == "WorkerW") {
                uint pid; GetWindowThreadProcessId(window, out pid); Rect rect;
                bool valid = GetWindowRect(window, out rect);
                bool icons = FindWindowExW(window, IntPtr.Zero, "SHELLDLL_DefView", null) != IntPtr.Zero;
                rows.Add(String.Format("{0}:pid={1}:visible={2}:icons={3}:rect={4}:{5},{6},{7},{8}", cls, pid, IsWindowVisible(window), icons, valid, rect.Left, rect.Top, rect.Right, rect.Bottom));
            }
            previous = window;
        }
        return String.Join(" | ", rows);
    }
    public static string RequestExperimentalLayer() {
        IntPtr progman = FindWindowW("Progman", null); UIntPtr result;
        if (progman == IntPtr.Zero) return "Progman unavailable";
        IntPtr sent = SendMessageTimeoutW(progman, 0x052c, new UIntPtr(13), new IntPtr(1), 2, 1000, out result);
        IntPtr childWorker = FindWindowExW(progman, IntPtr.Zero, "WorkerW", null);
        return "messageCompleted=" + (sent != IntPtr.Zero) + "; Progman child WorkerW=" + (childWorker != IntPtr.Zero);
    }
    public static string Describe(uint hostPid) {
        IntPtr parent = FindWindowW("Progman", null), previous = IntPtr.Zero;
        for (int i=0; i<256; i++) {
            IntPtr window = FindWindowExW(parent, previous, null, null);
            if (window == IntPtr.Zero || window == previous) break;
            uint pid; GetWindowThreadProcessId(window, out pid);
            if (pid == hostPid) {
                Rect host, childRect = new Rect(); bool hostRect = GetWindowRect(window, out host);
                IntPtr child = FindWindowExW(window, IntPtr.Zero, null, null);
                bool childValid = child != IntPtr.Zero && GetWindowRect(child, out childRect);
                if (!childValid) childRect = new Rect();
                return String.Format("hostRect={0}:{1},{2},{3},{4} hostVisible={5} childFound={6} childRect={7}:{8},{9},{10},{11} childVisible={12} childClass={13} previous={14} next={15}", hostRect, host.Left, host.Top, host.Right, host.Bottom, IsWindowVisible(window), child != IntPtr.Zero, childValid, childRect.Left, childRect.Top, childRect.Right, childRect.Bottom, child != IntPtr.Zero && IsWindowVisible(child), ClassName(child), ClassName(GetWindow(window, 3)), ClassName(GetWindow(window, 2)));
            }
            previous = window;
        }
        return "Host window not found under Progman.";
    }
}
'@

function Get-SampledColors {
    $bitmap = [System.Drawing.Bitmap]::new(400, 250)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen(0, 0, 0, 0, $bitmap.Size)
        $magenta = 0
        $green = 0
        for ($y = 4; $y -lt 250; $y += 8) {
            for ($x = 4; $x -lt 400; $x += 8) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -ge 205 -and $pixel.G -le 60 -and $pixel.B -ge 155) { $magenta++ }
                if ($pixel.R -le 60 -and $pixel.G -ge 185 -and $pixel.B -ge 35 -and $pixel.B -le 125) { $green++ }
            }
        }
        $center = $bitmap.GetPixel(200, 125)
        return @{ Magenta = $magenta; Green = $green; Center = ("{0},{1},{2}" -f $center.R, $center.G, $center.B) }
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

$baseline = Get-SampledColors
$calibration = [System.Windows.Forms.Form]::new()
try {
    $calibration.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
    $calibration.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
    $calibration.Location = [System.Drawing.Point]::new(0, 0)
    $calibration.ClientSize = [System.Drawing.Size]::new(400, 250)
    $calibration.BackColor = [System.Drawing.Color]::FromArgb(240, 16, 192)
    $calibration.TopMost = $true
    $calibration.Show()
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 500
    $controlColors = Get-SampledColors
    $captureWorks = $controlColors.Magenta -gt ($baseline.Magenta + 100)
    Write-Output ("Capture calibration: baseline=" + $baseline.Magenta + '; control=' + $controlColors.Magenta + '; works=' + $captureWorks)
} finally {
    $calibration.Close()
    $calibration.Dispose()
    [System.Windows.Forms.Application]::DoEvents()
}
Start-Sleep -Milliseconds 500
$control = [System.Windows.Forms.Form]::new()
$controlPlayer = $null
try {
    $control.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
    $control.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
    $control.Location = [System.Drawing.Point]::new(0, 0)
    $control.ClientSize = [System.Drawing.Size]::new(400, 250)
    $control.BackColor = [System.Drawing.Color]::FromArgb(10, 20, 60)
    $control.TopMost = $true
    $control.Show()
    [System.Windows.Forms.Application]::DoEvents()
    $windowId = $control.Handle.ToInt64()
    $playerArgs = @('--no-config', '--audio=no', '--loop-file=inf', '--image-display-duration=inf', '--force-window=yes', '--hwdec=auto-safe', "--wid=$windowId", '--', ('"' + $fixture + '"'))
    $controlPlayer = Start-Process -FilePath $mpv -ArgumentList $playerArgs -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $work 'control-out.txt') -RedirectStandardError (Join-Path $work 'control-error.txt')
    $controlSequence = ''
    for ($i = 0; $i -lt 10; $i++) {
        [System.Windows.Forms.Application]::DoEvents()
        if ($controlPlayer.HasExited) { break }
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt 100 -and $colors.Green -lt 100) { 'M' }
            elseif ($colors.Green -gt 100 -and $colors.Magenta -lt 100) { 'G' }
            else { '' }
        if ($frame -and ($controlSequence.Length -eq 0 -or $controlSequence[$controlSequence.Length - 1] -ne $frame[0])) {
            $controlSequence += $frame
        }
    }
    Write-Output ("Control mpv embedded in ordinary window: sequence=" + $controlSequence + '; exited=' + $controlPlayer.HasExited)
    if ($controlPlayer.HasExited) {
        $controlPlayer.WaitForExit()
        $controlError = [System.IO.File]::ReadAllText((Join-Path $work 'control-error.txt'))
        $controlOutput = [System.IO.File]::ReadAllText((Join-Path $work 'control-out.txt'))
        Write-Output ("Control mpv exit=" + $controlPlayer.ExitCode + '; output=' + $controlOutput + '; error=' + $controlError)
    }
} finally {
    if ($null -ne $controlPlayer -and -not $controlPlayer.HasExited) {
        $controlPlayer.Kill()
        $controlPlayer.WaitForExit()
    }
    $control.Close()
    $control.Dispose()
    [System.Windows.Forms.Application]::DoEvents()
}
Start-Sleep -Milliseconds 500
$terminal = [WallpaperWindowProbe]::HideTerminalAt(200, 125)
Write-Output ('Temporarily hid isolated runner terminal: ' + ($terminal -ne [IntPtr]::Zero))
try {
Start-Sleep -Milliseconds 500
Write-Output ('Isolated shell topology before request: ' + [WallpaperWindowProbe]::DesktopTopology())
Write-Output ('Isolated experimental shell request: ' + [WallpaperWindowProbe]::RequestExperimentalLayer())
Start-Sleep -Milliseconds 500
Write-Output ('Isolated shell topology after request: ' + [WallpaperWindowProbe]::DesktopTopology())
$baseline = Get-SampledColors
$hostExe = (Resolve-Path -LiteralPath './target/release/video-experiment.exe').Path
$arguments = @('"' + $mpv + '"', '"' + $fixture + '"', '--seconds', '18', '--notify-ready', '--fit', 'fill')
$process = Start-Process -FilePath $hostExe -ArgumentList $arguments -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
$sequence = ''
try {
    Start-Sleep -Seconds 2
    Write-Output ('Desktop window probe: ' + [WallpaperWindowProbe]::Describe([uint32]$process.Id))
    Write-Output ('Window at sample center: ' + [WallpaperWindowProbe]::PointChain(200, 125))
    for ($i = 0; $i -lt 10; $i++) {
        if ($process.HasExited) { break }
        $colors = Get-SampledColors
        if ($i -eq 0) { Write-Output ('Sample center RGB: baseline=' + $baseline.Center + '; desktop=' + $colors.Center) }
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) {
            'M'
        } elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) {
            'G'
        } else { '' }
        if ($frame -and ($sequence.Length -eq 0 -or $sequence[$sequence.Length - 1] -ne $frame[0])) {
            $sequence += $frame
        }
        Start-Sleep -Milliseconds 700
    }
    if (-not $process.WaitForExit(30000)) { throw 'Desktop host did not finish in time.' }
    $output = [System.IO.File]::ReadAllText($stdoutPath)
    $errorOutput = [System.IO.File]::ReadAllText($stderrPath)
    Start-Sleep -Milliseconds 500
    $afterExit = Get-SampledColors
    Write-Output ('After host exit: baselineRGB=' + $baseline.Center + '; centerRGB=' + $afterExit.Center + '; magenta=' + $afterExit.Magenta + '; green=' + $afterExit.Green + '; point=' + [WallpaperWindowProbe]::PointChain(200, 125))
    if ($process.ExitCode -ne 0 -or -not $output.StartsWith('R')) {
        Write-Output ("INCONCLUSIVE: host exit=" + $process.ExitCode + '; output=' + $output + '; error=' + $errorOutput)
    } elseif ($sequence -match 'MGM|GMG') {
        Write-Output ("OBSERVED: alternating synthetic frame colors on isolated desktop; sequence=" + $sequence)
    } elseif (-not $captureWorks) {
        Write-Output 'INCONCLUSIVE: the capture did not detect the independent calibration window.'
    } else {
        Write-Output ("INCONCLUSIVE: ready host but alternating colors not established; sequence=" + $sequence)
    }
} finally {
    if (-not $process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
}
} finally {
    [WallpaperWindowProbe]::RestoreTerminal($terminal)
}
