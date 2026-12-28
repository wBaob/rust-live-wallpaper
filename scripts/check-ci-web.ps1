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
}
'@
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
