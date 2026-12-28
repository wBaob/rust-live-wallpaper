$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}
$work = Join-Path $env:RUNNER_TEMP ('wallpaper-web-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($work) | Out-Null
$archivePath = Join-Path $work 'webview2-sdk.zip'
$url = 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.4443.33/microsoft.web.webview2.1.0.4443.33.nupkg'
Invoke-WebRequest -Uri $url -OutFile $archivePath -TimeoutSec 120
if ((Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash -ne 'A570CB0767DB31C525040C4F889AA32CEDBD71FF92D5FC2E0E98B85F9530D44B') {
    throw 'WebView2 SDK archive did not match its pinned SHA-256.'
}
$exe = (Resolve-Path './target/release/web-experiment.exe').Path
$loader = Join-Path (Split-Path $exe) 'WebView2Loader.dll'
$archive = [IO.Compression.ZipFile]::OpenRead($archivePath)
try {
    $entry = $archive.GetEntry('runtimes/win-x64/native/WebView2Loader.dll')
    if ($null -eq $entry) { throw 'The verified SDK does not contain the x64 loader.' }
    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $loader, $true)
} finally { $archive.Dispose() }
$env:PATH = (Split-Path $exe) + [IO.Path]::PathSeparator + $env:PATH
& cargo test --locked --features web-experiment --bin web-experiment
if ($LASTEXITCODE -ne 0) { throw 'Web preview unit tests failed.' }
$page = Join-Path $work 'scene #1.html'
$profile = Join-Path $work 'profile'
[IO.File]::WriteAllText($page, '<!doctype html><html><head><link rel="stylesheet" href="scene.css"><script defer src="scene.js"></script></head><body></body></html>')
[IO.File]::WriteAllText((Join-Path $work 'scene.css'), 'html,body{margin:0;width:100%;height:100%;background:rgb(240,16,192)} body.green{background:rgb(16,224,80)}')
[IO.File]::WriteAllText((Join-Path $work 'scene.js'), 'setInterval(() => document.body.classList.toggle("green"), 500);')
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WebPreviewProbe {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern uint GetGuiResources(IntPtr process, uint flags);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, System.Text.StringBuilder name, int size);
    public static IntPtr Find(uint expectedPid) {
        var hwnd = FindWindowW(null, "Rust wallpaper web experiment");
        uint pid; GetWindowThreadProcessId(hwnd, out pid);
        return pid == expectedPid ? hwnd : IntPtr.Zero;
    }
    public static int[] Center(IntPtr hwnd) {
        Rect rect; var point = new Point();
        if (!GetClientRect(hwnd, out rect)) return null;
        point.X = rect.Right / 2; point.Y = rect.Bottom / 2;
        if (!ClientToScreen(hwnd, ref point)) return null;
        return new int[] { point.X, point.Y };
    }
    public static bool Activate(IntPtr hwnd) {
        SetForegroundWindow(hwnd);
        if (GetForegroundWindow() == hwnd) return true;
        uint pid; uint thread = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        uint current = GetCurrentThreadId();
        if (thread != 0 && thread != current && AttachThreadInput(current, thread, true)) {
            try { SetForegroundWindow(hwnd); } finally { AttachThreadInput(current, thread, false); }
        }
        return GetForegroundWindow() == hwnd;
    }
    public static bool IsForeground(IntPtr hwnd) { return GetForegroundWindow() == hwnd; }
    public static IntPtr HideTerminalAt(int x, int y) {
        IntPtr root = GetAncestor(WindowFromPoint(new Point { X=x, Y=y }), 2);
        var name = new System.Text.StringBuilder(256);
        if (GetClassNameW(root, name, name.Capacity) <= 0) return IntPtr.Zero;
        string cls = name.ToString();
        if (cls != "CASCADIA_HOSTING_WINDOW_CLASS" && cls != "ConsoleWindowClass") return IntPtr.Zero;
        ShowWindow(root, 0); return root;
    }
    public static void RestoreTerminal(IntPtr hwnd) { if (hwnd != IntPtr.Zero) ShowWindow(hwnd, 8); }
    public static uint GdiCount(IntPtr process) { return GetGuiResources(process, 0); }
}
'@
function Get-TestPixel([int]$x, [int]$y) {
    $bitmap = [System.Drawing.Bitmap]::new(1, 1)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($x, $y, 0, 0, [System.Drawing.Size]::new(1, 1))
        return $bitmap.GetPixel(0, 0)
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
}
function Get-TestFrame($pixel) {
    if ($pixel.R -gt 200 -and $pixel.G -lt 80 -and $pixel.B -gt 150) { return 'M' }
    if ($pixel.R -lt 80 -and $pixel.G -gt 180 -and $pixel.B -lt 120) { return 'G' }
    return ''
}
$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = $exe
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
foreach ($argument in @($page, $profile, '12')) { [void]$start.ArgumentList.Add($argument) }
$process = [System.Diagnostics.Process]::Start($start)
$readyRead = $process.StandardOutput.ReadLineAsync()
$errorRead = $process.StandardError.ReadToEndAsync()
try {
    $window = [IntPtr]::Zero
    for ($i = 0; $i -lt 120 -and $window -eq [IntPtr]::Zero; $i++) {
        if ($process.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $window = [WebPreviewProbe]::Find([uint32]$process.Id)
    }
    if ($window -eq [IntPtr]::Zero) { throw 'Web preview window unavailable.' }
    $ready = $false
    $readyLine = ''
    for ($i = 0; $i -lt 100 -and -not $ready; $i++) {
        if ($readyRead.IsCompleted) {
            $readyLine = $readyRead.GetAwaiter().GetResult()
            $ready = $readyLine -eq 'HTML navigation completed; preview running.'
            break
        }
        if ($process.HasExited) { break }
        if (-not $ready) { Start-Sleep -Milliseconds 250 }
    }
    if (-not $ready) { throw 'Web preview did not report navigation readiness.' }
    $foreground = $false
    for ($i = 0; $i -lt 20 -and -not $foreground; $i++) {
        $foreground = [WebPreviewProbe]::Activate($window)
        if (-not $foreground) { Start-Sleep -Milliseconds 100 }
    }
    if (-not $foreground) { throw 'Could not foreground the web preview on the isolated runner.' }
    $sequence = ''
    $samples = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt 35; $i++) {
        if ($process.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($window)
        if ($null -eq $point) { continue }
        $bitmap = [System.Drawing.Bitmap]::new(1, 1)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CopyFromScreen($point[0], $point[1], 0, 0, [System.Drawing.Size]::new(1, 1))
            $pixel = $bitmap.GetPixel(0, 0)
            if ($samples.Count -lt 6) { $samples.Add(('{0},{1},{2}' -f $pixel.R, $pixel.G, $pixel.B)) }
            $frame = if ($pixel.R -gt 200 -and $pixel.G -lt 80 -and $pixel.B -gt 150) { 'M' }
                elseif ($pixel.R -lt 80 -and $pixel.G -gt 180 -and $pixel.B -lt 120) { 'G' } else { '' }
            if ($frame -and ($sequence.Length -eq 0 -or $sequence[$sequence.Length - 1] -ne $frame[0])) { $sequence += $frame }
        } finally { $graphics.Dispose(); $bitmap.Dispose() }
    }
    if (-not $process.WaitForExit(25000)) { throw 'Web preview did not exit after its time limit.' }
    $errors = if ($errorRead.Wait(5000)) { $errorRead.GetAwaiter().GetResult() } else { 'stderr did not close within five seconds' }
    $navigated = $readyLine -eq 'HTML navigation completed; preview running.'
    $animated = $sequence -match 'MGM|GMG'
    Write-Output ('Web preview check: navigated=' + $navigated + '; localCssAndScriptAnimated=' + $animated + '; sequence=' + $sequence + '; samples=' + ($samples -join '|') + '; exit=' + $process.ExitCode + '; error=' + $errors)
    if ($process.ExitCode -ne 0 -or -not $navigated -or -not $animated) { throw 'Web preview did not load and animate the local fixture.' }
    $profileProcesses = @()
    for ($i = 0; $i -lt 60; $i++) {
        $profileProcesses = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($profile) })
        if ($profileProcesses.Count -eq 0) { break }
        Start-Sleep -Milliseconds 250
    }
    Write-Output ('Web preview cleanup check: profileProcessesRemaining=' + $profileProcesses.Count)
    if ($profileProcesses.Count -ne 0) { throw 'WebView2 processes for the isolated profile remained after preview exit.' }
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    if ($errorRead.IsCompleted) {
        $diagnostic = $errorRead.GetAwaiter().GetResult()
        if ($diagnostic) { Write-Output ('Web preview stderr: ' + $diagnostic) }
    }
    $process.Dispose()
}

# The desktop test runs only on this disposable runner and restores its terminal.
$terminal = [WebPreviewProbe]::HideTerminalAt(200, 125)
$desktopProfile = Join-Path $work 'desktop-profile'
$desktopStart = [System.Diagnostics.ProcessStartInfo]::new()
$desktopStart.FileName = $exe
$desktopStart.UseShellExecute = $false
$desktopStart.CreateNoWindow = $true
$desktopStart.RedirectStandardOutput = $true
$desktopStart.RedirectStandardError = $true
$desktopStart.RedirectStandardInput = $true
foreach ($argument in @($page, $desktopProfile, '--stay', '--desktop', '--pause-when-fullscreen')) { [void]$desktopStart.ArgumentList.Add($argument) }
$desktopProcess = $null
$desktopErrorRead = $null
try {
    Start-Sleep -Milliseconds 500
    $baseline = Get-TestFrame (Get-TestPixel 200 125)
    if ($baseline) { throw 'Desktop baseline already matches the test colors; visual result would be ambiguous.' }
    $desktopProcess = [System.Diagnostics.Process]::Start($desktopStart)
    $desktopReadyRead = $desktopProcess.StandardOutput.ReadLineAsync()
    $desktopErrorRead = $desktopProcess.StandardError.ReadToEndAsync()
    $desktopReady = $false
    for ($i = 0; $i -lt 100 -and -not $desktopReady; $i++) {
        if ($desktopReadyRead.IsCompleted) {
            $desktopReady = $desktopReadyRead.GetAwaiter().GetResult() -eq 'HTML navigation completed; desktop host running.'
            break
        }
        if ($desktopProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $desktopReady) { throw 'Desktop web host did not report navigation readiness.' }
    $desktopSequence = ''
    for ($i = 0; $i -lt 35; $i++) {
        if ($desktopProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($desktopSequence.Length -eq 0 -or $desktopSequence[$desktopSequence.Length - 1] -ne $frame[0])) { $desktopSequence += $frame }
    }
    if ($desktopProcess.HasExited) { throw 'Desktop web host exited before the stop request.' }
    $desktopProcess.StandardInput.Write('P')
    $desktopProcess.StandardInput.Flush()
    Start-Sleep -Seconds 2
    $pausedPixel = Get-TestPixel 200 125
    $pausedFrame = Get-TestFrame $pausedPixel
    if (-not $pausedFrame) {
        $status = if ($desktopProcess.HasExited) { $desktopProcess.ExitCode } else { 'running' }
        Write-Output ('Pause diagnostic: pixel=' + ('{0},{1},{2}' -f $pausedPixel.R, $pausedPixel.G, $pausedPixel.B) + '; hostStatus=' + $status)
        throw 'Paused HTML wallpaper did not retain a fixture frame.'
    }
    for ($i = 0; $i -lt 12; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $pausedFrame) { throw 'HTML wallpaper changed while paused.' }
    }
    $desktopProcess.StandardInput.Write('R')
    $desktopProcess.StandardInput.Flush()
    $resumed = ''
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($resumed.Length -eq 0 -or $resumed[$resumed.Length - 1] -ne $frame[0])) { $resumed += $frame }
    }
    if ($resumed -notmatch 'MGM|GMG') { throw ('HTML wallpaper did not resume animation: ' + $resumed) }
    Write-Output ('Web pause check: stable=' + $pausedFrame + '; resumed=' + $resumed)
    $initialGdi = [WebPreviewProbe]::GdiCount($desktopProcess.Handle)
    if ($initialGdi -eq 0) { throw 'Could not measure GDI resources for the web host.' }
    for ($cycle = 0; $cycle -lt 3; $cycle++) {
        $desktopProcess.StandardInput.Write('P')
        $desktopProcess.StandardInput.Flush()
        Start-Sleep -Seconds 2
        $fixed = Get-TestFrame (Get-TestPixel 200 125)
        if (-not $fixed) { throw 'Repeated pause lost the fixture frame.' }
        Start-Sleep -Milliseconds 750
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $fixed) { throw 'Repeated pause did not retain a frame.' }
        $desktopProcess.StandardInput.Write('R')
        $desktopProcess.StandardInput.Flush()
        $afterResume = ''
        for ($i = 0; $i -lt 12; $i++) {
            Start-Sleep -Milliseconds 250
            $frame = Get-TestFrame (Get-TestPixel 200 125)
            if ($frame -and ($afterResume.Length -eq 0 -or $afterResume[$afterResume.Length - 1] -ne $frame[0])) { $afterResume += $frame }
        }
        if ($afterResume -notmatch 'MGM|GMG') { throw 'Repeated resume did not restore animation.' }
    }
    $finalGdi = [WebPreviewProbe]::GdiCount($desktopProcess.Handle)
    Write-Output ('Repeated web pause check: cycles=3; gdiBefore=' + $initialGdi + '; gdiAfter=' + $finalGdi)
    if ($finalGdi -eq 0 -or $finalGdi -gt $initialGdi + 4) { throw 'Web host GDI objects grew after repeated pauses.' }
    for ($i = 0; $i -lt 8; $i++) {
        $desktopProcess.StandardInput.Write('P')
        $desktopProcess.StandardInput.Flush()
        Start-Sleep -Milliseconds 50
        $desktopProcess.StandardInput.Write('R')
        $desktopProcess.StandardInput.Flush()
        Start-Sleep -Milliseconds 50
    }
    $rapidSequence = ''
    for ($i = 0; $i -lt 16; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($rapidSequence.Length -eq 0 -or $rapidSequence[$rapidSequence.Length - 1] -ne $frame[0])) { $rapidSequence += $frame }
    }
    Write-Output ('Rapid web pause check: resumed=' + $rapidSequence)
    if ($rapidSequence -notmatch 'MGM|GMG') { throw 'HTML wallpaper did not converge to running after rapid pause requests.' }
    $cover = [System.Windows.Forms.Form]::new()
    try {
        $cover.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
        $cover.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $cover.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $cover.BackColor = [System.Drawing.Color]::Black
        $cover.Opacity = 0.05
        $cover.TopMost = $true
        $cover.Show()
        $cover.Activate()
        [void][WebPreviewProbe]::Activate($cover.Handle)
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Seconds 3
        if (-not [WebPreviewProbe]::IsForeground($cover.Handle)) { throw 'Fullscreen test window did not gain foreground focus.' }
        $fixed = Get-TestFrame (Get-TestPixel 200 125)
        if (-not $fixed) { throw 'Fullscreen pause did not retain a fixture frame.' }
        for ($i = 0; $i -lt 12; $i++) {
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 250
            if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $fixed) { throw 'HTML wallpaper did not pause under fullscreen.' }
        }
        if (-not [WebPreviewProbe]::IsForeground($cover.Handle)) { throw 'Fullscreen test window lost foreground focus.' }
    } finally {
        $cover.Close()
        $cover.Dispose()
        [System.Windows.Forms.Application]::DoEvents()
    }
    $autoResumed = ''
    for ($i = 0; $i -lt 16; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($autoResumed.Length -eq 0 -or $autoResumed[$autoResumed.Length - 1] -ne $frame[0])) { $autoResumed += $frame }
    }
    Write-Output ('Web fullscreen pause check: paused=' + $fixed + '; resumed=' + $autoResumed)
    if ($autoResumed -notmatch 'MGM|GMG') { throw 'HTML wallpaper did not resume after fullscreen closed.' }
    for ($i = 0; $i -lt 225; $i++) {
        if ($desktopProcess.HasExited) { throw 'Desktop web host exited during sustained playback.' }
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($desktopSequence.Length -eq 0 -or $desktopSequence[$desktopSequence.Length - 1] -ne $frame[0])) { $desktopSequence += $frame }
    }
    $desktopProcess.StandardInput.Write('Q')
    $desktopProcess.StandardInput.Flush()
    if (-not $desktopProcess.WaitForExit(25000)) { throw 'Desktop web host did not stop after its stop request.' }
    Start-Sleep -Milliseconds 500
    $after = Get-TestFrame (Get-TestPixel 200 125)
    $desktopError = if ($desktopErrorRead.Wait(5000)) { $desktopErrorRead.GetAwaiter().GetResult() } else { 'stderr did not close within five seconds' }
    $desktopAnimated = $desktopSequence -match 'MGM|GMG'
    Write-Output ('Desktop web check: ready=' + $desktopReady + '; animated=' + $desktopAnimated + '; sequence=' + $desktopSequence + '; after=' + $after + '; exit=' + $desktopProcess.ExitCode + '; error=' + $desktopError)
    if ($desktopProcess.ExitCode -ne 0 -or -not $desktopAnimated -or $after) { throw 'Desktop web host did not render and clean up the fixture.' }
} finally {
    if ($null -ne $desktopProcess) {
        if (-not $desktopProcess.HasExited) { $desktopProcess.Kill(); $desktopProcess.WaitForExit() }
        if ($null -ne $desktopErrorRead) { [void]$desktopErrorRead.Wait(5000) }
        if ($null -ne $desktopErrorRead -and $desktopErrorRead.IsCompleted) {
            $diagnostic = $desktopErrorRead.GetAwaiter().GetResult()
            if ($diagnostic) { Write-Output ('Desktop web stderr: ' + $diagnostic) }
        }
        $desktopProcess.Dispose()
    }
    [WebPreviewProbe]::RestoreTerminal($terminal)
}

# A closed parent input must also stop a long-running host.
$eofStart = [System.Diagnostics.ProcessStartInfo]::new()
$eofStart.FileName = $exe
$eofStart.UseShellExecute = $false
$eofStart.CreateNoWindow = $true
$eofStart.RedirectStandardInput = $true
$eofStart.RedirectStandardOutput = $true
$eofStart.RedirectStandardError = $true
foreach ($argument in @($page, (Join-Path $work 'eof-profile'), '--stay')) { [void]$eofStart.ArgumentList.Add($argument) }
$eofProcess = [System.Diagnostics.Process]::Start($eofStart)
$eofReady = $eofProcess.StandardOutput.ReadLineAsync()
$eofError = $eofProcess.StandardError.ReadToEndAsync()
try {
    if (-not $eofReady.Wait(30000) -or $eofReady.GetAwaiter().GetResult() -ne 'HTML navigation completed; preview running.') {
        throw 'EOF test preview did not become ready.'
    }
    $eofProcess.StandardInput.Close()
    if (-not $eofProcess.WaitForExit(10000)) { throw 'HTML host did not stop when its input closed.' }
    if ($eofProcess.ExitCode -ne 0) {
        $detail = if ($eofError.Wait(5000)) { $eofError.GetAwaiter().GetResult() } else { 'stderr remained open' }
        throw ('HTML host failed after input closed: ' + $detail)
    }
    Write-Output 'Web host input-close check: exited successfully.'
} finally {
    if (-not $eofProcess.HasExited) { $eofProcess.Kill(); $eofProcess.WaitForExit() }
    $eofProcess.Dispose()
}

# Exercise monitor selection on the runner's primary virtual display.
$screen = [System.Windows.Forms.Screen]::PrimaryScreen
if ($null -eq $screen -or $screen.Bounds.Width -le 200 -or $screen.Bounds.Height -le 125) { throw 'Primary screen is unavailable for monitor selection.' }
$monitorX = $screen.Bounds.Left + 200
$monitorY = $screen.Bounds.Top + 125
$terminal = [WebPreviewProbe]::HideTerminalAt($monitorX, $monitorY)
$monitorProcess = $null
try {
    Start-Sleep -Milliseconds 500
    if (Get-TestFrame (Get-TestPixel $monitorX $monitorY)) { throw 'Monitor baseline matches the fixture colors.' }
    $monitorStart = [System.Diagnostics.ProcessStartInfo]::new()
    $monitorStart.FileName = $exe
    $monitorStart.UseShellExecute = $false
    $monitorStart.CreateNoWindow = $true
    $monitorStart.RedirectStandardOutput = $true
    $monitorStart.RedirectStandardError = $true
    foreach ($argument in @($page, (Join-Path $work 'monitor-profile'), '9', '--monitor', $screen.DeviceName, '--notify-ready')) { [void]$monitorStart.ArgumentList.Add($argument) }
    $monitorProcess = [System.Diagnostics.Process]::Start($monitorStart)
    $readyByte = [byte[]]::new(1)
    $monitorReady = $monitorProcess.StandardOutput.BaseStream.ReadAsync($readyByte, 0, 1)
    $monitorError = $monitorProcess.StandardError.ReadToEndAsync()
    if (-not $monitorReady.Wait(30000) -or $monitorReady.GetAwaiter().GetResult() -ne 1 -or $readyByte[0] -ne [byte][char]'R') {
        $detail = if ($monitorError.Wait(3000)) { $monitorError.GetAwaiter().GetResult() } else { 'stderr remained open' }
        throw ('Selected monitor host did not become ready: ' + $detail)
    }
    $sequence = ''
    for ($i = 0; $i -lt 24; $i++) {
        if ($monitorProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel $monitorX $monitorY)
        if ($frame -and ($sequence.Length -eq 0 -or $sequence[$sequence.Length - 1] -ne $frame[0])) { $sequence += $frame }
    }
    if (-not $monitorProcess.WaitForExit(20000)) { throw 'Selected monitor host did not stop.' }
    Start-Sleep -Milliseconds 500
    $after = Get-TestFrame (Get-TestPixel $monitorX $monitorY)
    $animated = $sequence -match 'MGM|GMG'
    Write-Output ('Selected monitor check: animated=' + $animated + '; after=' + $after + '; exit=' + $monitorProcess.ExitCode)
    if ($monitorProcess.ExitCode -ne 0 -or -not $animated -or $after) { throw 'Selected monitor did not render or clean up the fixture.' }
} finally {
    if ($null -ne $monitorProcess) {
        if (-not $monitorProcess.HasExited) { $monitorProcess.Kill(); $monitorProcess.WaitForExit() }
        $monitorProcess.Dispose()
    }
    [WebPreviewProbe]::RestoreTerminal($terminal)
}
