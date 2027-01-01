$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}
$work = Join-Path $env:RUNNER_TEMP ('wallpaper-web-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($work) | Out-Null
if ($env:WALLPAPER_PACKAGE_DIR) {
    $binaryDirectory = (Resolve-Path -LiteralPath $env:WALLPAPER_PACKAGE_DIR).Path
    $exe = (Resolve-Path -LiteralPath (Join-Path $binaryDirectory 'web-experiment.exe')).Path
    if (-not [IO.File]::Exists((Join-Path $binaryDirectory 'WebView2Loader.dll'))) { throw 'Packaged WebView2 loader is missing.' }
} else {
    $archivePath = Join-Path $work 'webview2-sdk.zip'
    $url = 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.4443.33/microsoft.web.webview2.1.0.4443.33.nupkg'
    Invoke-WebRequest -Uri $url -OutFile $archivePath -TimeoutSec 120
    if ((Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash -ne 'A570CB0767DB31C525040C4F889AA32CEDBD71FF92D5FC2E0E98B85F9530D44B') {
        throw 'WebView2 SDK archive did not match its pinned SHA-256.'
    }
    $exe = (Resolve-Path './target/release/web-experiment.exe').Path
    $binaryDirectory = Split-Path $exe
    $loader = Join-Path $binaryDirectory 'WebView2Loader.dll'
    $archive = [IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        $entry = $archive.GetEntry('runtimes/win-x64/native/WebView2Loader.dll')
        if ($null -eq $entry) { throw 'The verified SDK does not contain the x64 loader.' }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $loader, $true)
    } finally { $archive.Dispose() }
}
$env:PATH = (Split-Path $exe) + [IO.Path]::PathSeparator + $env:PATH
& cargo test --locked --features web-experiment --bin web-experiment
if ($LASTEXITCODE -ne 0) { throw 'Web preview unit tests failed.' }
$page = Join-Path $work 'scene #1.html'
$webProject = Join-Path $work 'scene.rlwp'
$invalidProject = Join-Path $work 'invalid.rlwp'
[IO.File]::WriteAllText($webProject, '{"version":1,"title":"Scene","source":"scene #1.html"}')
[IO.File]::WriteAllText($invalidProject, '{"version":1,"title":"Invalid","source":"../outside.html"}')
$secondPage = Join-Path $work 'scene #2.html'
$slowPage = Join-Path $work 'slow-start.html'
$profile = Join-Path $work 'profile'
[IO.File]::WriteAllText($page, '<!doctype html><html><head><link rel="stylesheet" href="scene.css"><script defer src="scene.js"></script></head><body></body></html>')
[IO.File]::Copy($page, $secondPage)
[IO.File]::WriteAllText($slowPage, '<!doctype html><html><head><script>const deadline=performance.now()+24000; while(performance.now()<deadline) {}</script></head><body>Slow test page</body></html>')
[IO.File]::WriteAllText((Join-Path $work 'scene.css'), 'html,body{margin:0;width:100%;height:100%;background:rgb(240,16,192)} body.green{background:rgb(16,224,80)}')
[IO.File]::WriteAllText((Join-Path $work 'scene.js'), 'const marker=document.createElement("div"); const color=crypto.getRandomValues(new Uint8Array(3)); marker.style.cssText=`position:fixed;left:180px;top:180px;width:160px;height:160px;background:rgb(${32+color[0]%96},${32+color[1]%96},${192+color[2]%64})`; document.body.appendChild(marker); setInterval(() => document.body.classList.toggle("green"), 500);')
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WebPreviewProbe {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct DisplayMode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string Device;
        public ushort Spec, Driver, Size, Extra;
        public uint Fields;
        public int X, Y;
        public uint Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string Form;
        public ushort LogPixels;
        public uint Bits, Width, Height, Flags, Frequency, IcmMethod, IcmIntent, MediaType, DitherType, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int mode, ref DisplayMode value);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DisplayMode value, uint flags);
    static DisplayMode originalMode;
    static bool modeSaved;
    static DisplayMode NewMode() { return new DisplayMode { Size=(ushort)Marshal.SizeOf(typeof(DisplayMode)) }; }
    public static string ChangeResolution() {
        originalMode = NewMode();
        if (!EnumDisplaySettingsW(null, -1, ref originalMode)) return "unavailable: current mode";
        for (int i = 0; i < 1000; i++) {
            var candidate = NewMode();
            if (!EnumDisplaySettingsW(null, i, ref candidate)) break;
            if (candidate.Width < 800 || candidate.Height < 600 || candidate.Bits != originalMode.Bits || candidate.Frequency != originalMode.Frequency ||
                (candidate.Width == originalMode.Width && candidate.Height == originalMode.Height)) continue;
            candidate.Fields = 0x00040000 | 0x00080000 | 0x00100000 | 0x00400000;
            if (ChangeDisplaySettingsW(ref candidate, 2) != 0) continue;
            modeSaved = true;
            int result = ChangeDisplaySettingsW(ref candidate, 0);
            if (result != 0) throw new InvalidOperationException("Could not change isolated display mode: " + result);
            return originalMode.Width + "x" + originalMode.Height + " -> " + candidate.Width + "x" + candidate.Height;
        }
        return "unavailable: no alternative mode";
    }
    public static void RestoreResolution() {
        if (!modeSaved) return;
        originalMode.Fields = 0x00040000 | 0x00080000 | 0x00100000 | 0x00400000;
        int result = ChangeDisplaySettingsW(ref originalMode, 0);
        if (result != 0) throw new InvalidOperationException("Could not restore isolated display mode: " + result);
        modeSaved = false;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern uint GetGuiResources(IntPtr process, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint message, IntPtr wparam, IntPtr lparam, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")]
    static extern IntPtr ReadTextTimeout(IntPtr hwnd, uint message, IntPtr wparam, System.Text.StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")]
    static extern IntPtr WriteTextTimeout(IntPtr hwnd, uint message, IntPtr wparam, string text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint command);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    delegate bool WindowCallback(IntPtr hwnd, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumWindows(WindowCallback callback, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hwnd, WindowCallback callback, IntPtr param);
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
    public static int[] AtFraction(IntPtr hwnd, int xPercent, int yPercent) {
        Rect rect; var point = new Point();
        if (!GetClientRect(hwnd, out rect)) return null;
        point.X = rect.Right * xPercent / 100; point.Y = rect.Bottom * yPercent / 100;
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
    public static IntPtr FindControls(uint expectedPid) {
        var hwnd = FindWindowW("RustLiveWallpaperControl", null);
        uint pid; GetWindowThreadProcessId(hwnd, out pid);
        return pid == expectedPid ? hwnd : IntPtr.Zero;
    }
    public static bool SetControlText(IntPtr hwnd, int id, string text) {
        var item = GetDlgItem(hwnd, id); IntPtr result;
        return item != IntPtr.Zero && WriteTextTimeout(item, 0x000c, IntPtr.Zero, text, 2, 5000, out result) != IntPtr.Zero && result != IntPtr.Zero;
    }
    public static bool ClickControl(IntPtr hwnd, int id) {
        var item = GetDlgItem(hwnd, id); if (item == IntPtr.Zero) return false;
        IntPtr result; return SendMessageTimeoutW(item, 0x00f5, IntPtr.Zero, IntPtr.Zero, 2, 5000, out result) != IntPtr.Zero;
    }
    public static bool SelectCombo(IntPtr hwnd, int id, uint index) {
        var item = GetDlgItem(hwnd, id); IntPtr result;
        return item != IntPtr.Zero && SendMessageTimeoutW(item, 0x014e, new IntPtr(index), IntPtr.Zero, 2, 5000, out result) != IntPtr.Zero && result.ToInt64() >= 0;
    }
    public static int ComboIndex(IntPtr hwnd, int id) {
        var item = GetDlgItem(hwnd, id); IntPtr result;
        return item != IntPtr.Zero && SendMessageTimeoutW(item, 0x0147, IntPtr.Zero, IntPtr.Zero, 2, 5000, out result) != IntPtr.Zero ? result.ToInt32() : -1;
    }
    public static bool PostControlClick(IntPtr hwnd, int id) {
        var item = GetDlgItem(hwnd, id);
        return item != IntPtr.Zero && PostMessageW(item, 0x00f5, IntPtr.Zero, IntPtr.Zero);
    }
    public static IntPtr OwnedDialog(IntPtr owner) {
        uint ownerPid; GetWindowThreadProcessId(owner, out ownerPid);
        IntPtr found = IntPtr.Zero;
        EnumWindows((hwnd, ignored) => {
            uint pid; GetWindowThreadProcessId(hwnd, out pid);
            if (pid == ownerPid && GetWindow(hwnd, 4) == owner && IsWindowVisible(hwnd) && ClassName(hwnd) == "#32770") { found = hwnd; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static bool ChooseFilePickerPath(IntPtr dialog, string path) {
        IntPtr edit = IntPtr.Zero;
        EnumChildWindows(dialog, (item, ignored) => {
            if (GetDlgCtrlID(item) == 0x480 && ClassName(item) == "Edit" && IsWindowEnabled(item)) { edit = item; return false; }
            return true;
        }, IntPtr.Zero);
        if (edit == IntPtr.Zero) {
            EnumChildWindows(dialog, (item, ignored) => {
                if (ClassName(item) == "Edit" && IsWindowVisible(item) && IsWindowEnabled(item)) { edit = item; return false; }
                return true;
            }, IntPtr.Zero);
        }
        IntPtr result; var accept = GetDlgItem(dialog, 1);
        return edit != IntPtr.Zero && accept != IntPtr.Zero &&
            WriteTextTimeout(edit, 0x000c, IntPtr.Zero, path, 2, 5000, out result) != IntPtr.Zero && result != IntPtr.Zero &&
            PostMessageW(accept, 0x00f5, IntPtr.Zero, IntPtr.Zero);
    }
    public static bool HasControl(IntPtr hwnd, int id) { return GetDlgItem(hwnd, id) != IntPtr.Zero; }
    public static bool Responsive(IntPtr hwnd) { IntPtr result; return SendMessageTimeoutW(hwnd, 0, IntPtr.Zero, IntPtr.Zero, 2, 5000, out result) != IntPtr.Zero; }
    public static string ControlText(IntPtr hwnd, int id) {
        var item = GetDlgItem(hwnd, id); var text = new System.Text.StringBuilder(32768);
        IntPtr result;
        if (item != IntPtr.Zero && ReadTextTimeout(item, 0x000d, new IntPtr(text.Capacity), text, 2, 5000, out result) == IntPtr.Zero) return "<unresponsive>";
        return text.ToString();
    }
    public static void Hide(IntPtr hwnd) { ShowWindow(hwnd, 0); }
    public static bool Exists(IntPtr hwnd) { return IsWindow(hwnd); }
    public static uint ShellProcessId() {
        uint pid; var shell = GetShellWindow();
        if (shell == IntPtr.Zero) return 0;
        GetWindowThreadProcessId(shell, out pid); return pid;
    }
    static string ClassName(IntPtr hwnd) {
        var name = new System.Text.StringBuilder(256);
        return GetClassNameW(hwnd, name, name.Capacity) > 0 ? name.ToString() : "?";
    }
    public static string ForegroundClass() { return ClassName(GetForegroundWindow()); }
    public static string WindowAt(int x, int y) {
        IntPtr root = GetAncestor(WindowFromPoint(new Point { X=x, Y=y }), 2);
        uint pid; GetWindowThreadProcessId(root, out pid);
        return ClassName(root) + ":pid=" + pid;
    }
    public static bool CloseExplorerAt(int x, int y, uint shellPid) {
        var root = GetAncestor(WindowFromPoint(new Point { X=x, Y=y }), 2);
        uint pid; GetWindowThreadProcessId(root, out pid);
        return pid == shellPid && ClassName(root) == "CabinetWClass" && PostMessageW(root, 0x0010, IntPtr.Zero, IntPtr.Zero);
    }
    public static string OwnedWindows(uint expectedPid) {
        var items = new System.Collections.Generic.List<string>();
        WindowCallback collect = (hwnd, param) => {
            uint pid; GetWindowThreadProcessId(hwnd, out pid);
            if (pid == expectedPid && items.Count < 30) items.Add(ClassName(hwnd) + ":visible=" + IsWindowVisible(hwnd) + ":parent=" + ClassName(GetParent(hwnd)));
            return true;
        };
        EnumWindows((hwnd, param) => { collect(hwnd, param); EnumChildWindows(hwnd, collect, IntPtr.Zero); return true; }, IntPtr.Zero);
        return string.Join("|", items);
    }
    public static int[] DesktopGeometry(uint expectedPid) {
        IntPtr found = IntPtr.Zero;
        WindowCallback find = (hwnd, param) => {
            uint pid; GetWindowThreadProcessId(hwnd, out pid);
            if (pid != expectedPid || ClassName(hwnd) != "Static") return true;
            var name = new System.Text.StringBuilder(128);
            IntPtr result;
            if (ReadTextTimeout(hwnd, 0x000d, new IntPtr(name.Capacity), name, 2, 1000, out result) != IntPtr.Zero &&
                name.ToString() == "Rust wallpaper web experiment") found = hwnd;
            return true;
        };
        EnumWindows((hwnd, param) => { find(hwnd, param); EnumChildWindows(hwnd, find, IntPtr.Zero); return true; }, IntPtr.Zero);
        Rect host, parent;
        if (found == IntPtr.Zero || !GetWindowRect(found, out host) || !GetWindowRect(GetParent(found), out parent)) return null;
        return new int[] { host.Left, host.Top, host.Right, host.Bottom, parent.Left, parent.Top, parent.Right, parent.Bottom };
    }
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
# A short virtual-runner observation; summed working sets can include shared pages.
function Get-WebProcessSample([int]$hostId, [string]$profilePath) {
    try {
        $processes = @(Get-CimInstance Win32_Process)
        $ids = [System.Collections.Generic.HashSet[int]]::new()
        [void]$ids.Add($hostId)
        $browserFound = $false
        foreach ($process in $processes) {
            if ($process.Name -ieq 'msedgewebview2.exe' -and $process.CommandLine -and $process.CommandLine.Contains($profilePath)) {
                [void]$ids.Add([int]$process.ProcessId)
                $browserFound = $true
            }
        }
        if (-not $browserFound) { return $null }
        do {
            $changed = $false
            foreach ($process in $processes) {
                if ($ids.Contains([int]$process.ParentProcessId) -and $ids.Add([int]$process.ProcessId)) { $changed = $true }
            }
        } while ($changed)
        $identity = [System.Collections.Generic.List[string]]::new()
        $cpu = 0.0
        $memory = 0L
        foreach ($id in @($ids | Sort-Object)) {
            $process = Get-Process -Id $id -ErrorAction Stop
            $identity.Add(('{0}:{1}' -f $id, $process.StartTime.ToUniversalTime().Ticks))
            $cpu += $process.TotalProcessorTime.TotalSeconds
            $memory += $process.WorkingSet64
        }
        return [PSCustomObject]@{ Identity=($identity -join ','); Cpu=$cpu; WorkingSet=$memory; At=[DateTimeOffset]::UtcNow; Count=$ids.Count }
    } catch { return $null }
}
function Write-WebMeasurement([string]$label, $first, $last) {
    if ($null -eq $first -or $null -eq $last -or $first.Identity -ne $last.Identity) {
        Write-Output ('Web resource sample: phase=' + $label + '; comparable=False')
        return
    }
    $seconds = ($last.At - $first.At).TotalSeconds
    if ($seconds -le 0 -or $last.Cpu -lt $first.Cpu) {
        Write-Output ('Web resource sample: phase=' + $label + '; comparable=False')
        return
    }
    $corePercent = [Math]::Round(100 * ($last.Cpu - $first.Cpu) / $seconds, 2)
    $workingMiB = [Math]::Round($last.WorkingSet / 1MB, 2)
    Write-Output ('Web resource sample: phase=' + $label + '; comparable=True; processes=' + $last.Count + '; seconds=' + [Math]::Round($seconds, 2) + '; oneCorePercent=' + $corePercent + '; summedWorkingSetMiB=' + $workingMiB)
}
function Measure-WebIntervals([string]$label, [int]$hostId, $marker) {
    if ($null -eq $marker) {
        Write-Output ('Web resource sample: phase=' + $label + '; comparable=False; reason=profile-unavailable')
        return
    }
    Start-Sleep -Seconds 2
    for ($trial = 1; $trial -le 3; $trial++) {
        $first = Get-WebProcessSample $hostId $marker.DirectoryName
        Start-Sleep -Seconds 5
        $last = Get-WebProcessSample $hostId $marker.DirectoryName
        Write-WebMeasurement ($label + '-' + $trial) $first $last
    }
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
    for ($i = 0; $i -lt 200 -and -not $ready; $i++) {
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

# Build and render a real two-layer project on this disposable runner.
$sceneBuilder = Join-Path $binaryDirectory 'layered-scene.exe'
if (-not [IO.File]::Exists($sceneBuilder)) { throw 'Layered scene builder is missing from the build.' }
$baseImage = Join-Path $work 'layer-base.png'
$overlayImage = Join-Path $work 'layer-overlay.png'
$replacementImage = Join-Path $work 'layer-replacement.png'
foreach ($spec in @(@($baseImage, [Drawing.Color]::Red), @($overlayImage, [Drawing.Color]::Blue), @($replacementImage, [Drawing.Color]::Lime))) {
    $image = [Drawing.Bitmap]::new(4, 4)
    $graphics = [Drawing.Graphics]::FromImage($image)
    try { $graphics.Clear($spec[1]); $image.Save($spec[0], [Drawing.Imaging.ImageFormat]::Png) }
    finally { $graphics.Dispose(); $image.Dispose() }
}
$layerFolder = Join-Path $work 'layered project'
& $sceneBuilder $layerFolder $baseImage $overlayImage 50
if ($LASTEXITCODE -ne 0) { throw 'Could not create layered scene fixture.' }
$layerDescriptor = Get-Content -Raw -LiteralPath (Join-Path $layerFolder 'project.rlwp') | ConvertFrom-Json
if ($layerDescriptor.version -ne 2 -or $layerDescriptor.source -ne 'scene.html' -or @($layerDescriptor.assets).Count -ne 2) { throw 'Layered project descriptor is invalid.' }
$layerStart = [System.Diagnostics.ProcessStartInfo]::new()
$layerStart.FileName = $exe
$layerStart.UseShellExecute = $false
$layerStart.CreateNoWindow = $true
$layerStart.RedirectStandardOutput = $true
$layerStart.RedirectStandardError = $true
$layerProfile = Join-Path $work 'layer-profile'
foreach ($argument in @((Join-Path $layerFolder 'scene.html'), $layerProfile, '25')) { [void]$layerStart.ArgumentList.Add($argument) }
$layerProcess = [System.Diagnostics.Process]::Start($layerStart)
$layerReady = $layerProcess.StandardOutput.ReadLineAsync()
$layerErrors = $layerProcess.StandardError.ReadToEndAsync()
try {
    $layerWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 120 -and $layerWindow -eq [IntPtr]::Zero; $i++) {
        if ($layerProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $layerWindow = [WebPreviewProbe]::Find([uint32]$layerProcess.Id)
    }
    if ($layerWindow -eq [IntPtr]::Zero -or -not $layerReady.Wait(30000) -or $layerReady.GetAwaiter().GetResult() -ne 'HTML navigation completed; preview running.') { throw 'Layered scene preview did not become ready.' }
    if (-not [WebPreviewProbe]::Activate($layerWindow)) { throw 'Could not foreground layered scene preview.' }
    $mixed = $false
    $pixel = $null
    for ($i = 0; $i -lt 30 -and -not $mixed; $i++) {
        Start-Sleep -Milliseconds 200
        $point = [WebPreviewProbe]::Center($layerWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        $mixed = $pixel.R -ge 90 -and $pixel.R -le 170 -and $pixel.G -lt 40 -and $pixel.B -ge 90 -and $pixel.B -le 170
    }
    Write-Output ('Layered scene preview: mixed=' + $mixed + '; pixel=' + $(if ($null -eq $pixel) { 'unavailable' } else { $pixel.ToString() }))
    if (-not $mixed) { throw 'Layered scene did not render both images at the requested opacity.' }
    Start-Sleep -Seconds 2
    $layerSampleStart = Get-WebProcessSample $layerProcess.Id $layerProfile
    Start-Sleep -Seconds 5
    $layerSampleEnd = Get-WebProcessSample $layerProcess.Id $layerProfile
    Write-WebMeasurement 'two-layer-preview' $layerSampleStart $layerSampleEnd
} finally {
    if (-not $layerProcess.HasExited) { $layerProcess.Kill(); $layerProcess.WaitForExit() }
    if ($layerErrors.Wait(5000)) { $diagnostic = $layerErrors.GetAwaiter().GetResult(); if ($diagnostic) { Write-Output ('Layered scene stderr: ' + $diagnostic) } }
    $layerProcess.Dispose()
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
    for ($i = 0; $i -lt 200 -and -not $desktopReady; $i++) {
        if ($desktopReadyRead.IsCompleted) {
            $desktopReady = $desktopReadyRead.GetAwaiter().GetResult() -eq 'HTML navigation completed; desktop host running.'
            break
        }
        if ($desktopProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $desktopReady) { throw 'Desktop web host did not report navigation readiness.' }
    $runningStart = Get-WebProcessSample $desktopProcess.Id $desktopProfile
    $desktopSequence = ''
    for ($i = 0; $i -lt 35; $i++) {
        if ($desktopProcess.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($desktopSequence.Length -eq 0 -or $desktopSequence[$desktopSequence.Length - 1] -ne $frame[0])) { $desktopSequence += $frame }
    }
    $runningEnd = Get-WebProcessSample $desktopProcess.Id $desktopProfile
    Write-WebMeasurement 'running' $runningStart $runningEnd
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
    $pausedStart = Get-WebProcessSample $desktopProcess.Id $desktopProfile
    for ($i = 0; $i -lt 12; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $pausedFrame) { throw 'HTML wallpaper changed while paused.' }
    }
    $pausedEnd = Get-WebProcessSample $desktopProcess.Id $desktopProfile
    Write-WebMeasurement 'paused' $pausedStart $pausedEnd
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
    if (-not $eofReady.Wait(50000) -or $eofReady.GetAwaiter().GetResult() -ne 'HTML navigation completed; preview running.') {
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
    if (-not $monitorReady.Wait(50000) -or $monitorReady.GetAwaiter().GetResult() -ne 1 -or $readyByte[0] -ne [byte][char]'R') {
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
    if ($sequence -notmatch 'MGM|GMG' -and -not $monitorProcess.HasExited) {
        Write-Output ('Selected monitor diagnostics: sequence=' + $sequence + '; pixel=' + (Get-TestPixel $monitorX $monitorY).ToString() + '; window=' + [WebPreviewProbe]::WindowAt($monitorX, $monitorY) + '; hostWindows=' + [WebPreviewProbe]::OwnedWindows([uint32]$monitorProcess.Id))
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

# Exercise the control app with an HTML page and no mpv path on this runner.
$controlExe = (Resolve-Path -LiteralPath (Join-Path $binaryDirectory 'wallpaper-control.exe')).Path
$controlData = Join-Path $work 'control-data'
[IO.Directory]::CreateDirectory($controlData) | Out-Null
$controlStart = [System.Diagnostics.ProcessStartInfo]::new()
$controlStart.FileName = $controlExe
$controlStart.UseShellExecute = $false
$controlStart.Environment['LOCALAPPDATA'] = $controlData
$control = [System.Diagnostics.Process]::Start($controlStart)
$controlWindow = [IntPtr]::Zero
$terminal = [IntPtr]::Zero
try {
    for ($i = 0; $i -lt 100 -and $controlWindow -eq [IntPtr]::Zero; $i++) {
        if ($control.HasExited) { throw 'Control app exited before opening.' }
        Start-Sleep -Milliseconds 250
        $controlWindow = [WebPreviewProbe]::FindControls([uint32]$control.Id)
    }
    if ($controlWindow -eq [IntPtr]::Zero) { throw 'Control app window unavailable.' }
    for ($i = 0; $i -lt 80 -and -not [WebPreviewProbe]::HasControl($controlWindow, 130); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not [WebPreviewProbe]::HasControl($controlWindow, 130) -or -not [WebPreviewProbe]::Responsive($controlWindow)) { throw 'Control app did not finish creating controls.' }
    $layerProject = Join-Path $layerFolder 'project.rlwp'
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $layerProject) -or -not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not request layered project preview.' }
    $layerChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $layerChild; $i++) {
        Start-Sleep -Milliseconds 250
        $layerChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'") | Select-Object -First 1
    }
    if ($null -eq $layerChild) { throw 'Control app did not start layered project preview.' }
    $layerWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $layerWindow -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $layerWindow = [WebPreviewProbe]::Find([uint32]$layerChild.ProcessId)
    }
    if ($layerWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($layerWindow)) { throw 'Could not foreground layered project preview.' }
    $layerMixed = $false
    for ($i = 0; $i -lt 40 -and -not $layerMixed; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($layerWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        $layerMixed = $pixel.R -ge 90 -and $pixel.R -le 170 -and $pixel.G -lt 40 -and $pixel.B -ge 90 -and $pixel.B -le 170
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close layered project preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($layerWindow); $i++) { Start-Sleep -Milliseconds 250 }
    $layerClosed = -not [WebPreviewProbe]::Exists($layerWindow)
    Write-Output ('Layered project control preview: mixed=' + $layerMixed + '; closed=' + $layerClosed)
    if (-not $layerMixed -or -not $layerClosed) { throw 'Layered project preview did not render or close.' }
    $originalLayerHtmlHash = (Get-FileHash -LiteralPath (Join-Path $layerFolder 'scene.html') -Algorithm SHA256).Hash
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 148, '5') -or -not [WebPreviewProbe]::ClickControl($controlWindow, 149)) { throw 'Could not load layered project opacity.' }
    $layerOpacityLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $layerOpacityLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $layerOpacityLoaded = [WebPreviewProbe]::ControlText($controlWindow, 148) -eq '50' -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Layer settings loaded'
    }
    if (-not $layerOpacityLoaded -or -not [WebPreviewProbe]::SetControlText($controlWindow, 148, '70') -or -not [WebPreviewProbe]::ClickControl($controlWindow, 150)) { throw 'Could not edit layered project opacity.' }
    $editedLayerProject = Join-Path $work 'Layered scene 1/project.rlwp'
    $editedLayerHtml = Join-Path $work 'Layered scene 1/scene.html'
    $layerCopyReady = $false
    for ($i = 0; $i -lt 120 -and -not $layerCopyReady; $i++) {
        Start-Sleep -Milliseconds 250
        $layerCopyReady = [IO.File]::Exists($editedLayerProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $layerCopyReady -or (Get-FileHash -LiteralPath (Join-Path $layerFolder 'scene.html') -Algorithm SHA256).Hash -ne $originalLayerHtmlHash) { throw 'Layered project copy failed or changed the original.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not preview edited layered project.' }
    $editedLayerChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $editedLayerChild; $i++) {
        Start-Sleep -Milliseconds 250
        $editedLayerChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($editedLayerHtml) }) | Select-Object -First 1
    }
    if ($null -eq $editedLayerChild) { throw 'Edited layered project did not start preview.' }
    $editedLayerWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $editedLayerWindow -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $editedLayerWindow = [WebPreviewProbe]::Find([uint32]$editedLayerChild.ProcessId) }
    if ($editedLayerWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($editedLayerWindow)) { throw 'Could not foreground edited layered project preview.' }
    $editedLayerMixed = $false
    $editedLayerSamples = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt 40 -and -not $editedLayerMixed; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($editedLayerWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        if ($editedLayerSamples.Count -lt 6) { $editedLayerSamples.Add(('{0},{1},{2}' -f $pixel.R, $pixel.G, $pixel.B)) }
        $editedLayerMixed = $pixel.R -ge 55 -and $pixel.R -le 100 -and $pixel.G -lt 40 -and $pixel.B -ge 155 -and $pixel.B -le 200
    }
    $editedLayerStatus = [WebPreviewProbe]::ControlText($controlWindow, 130)
    if ($editedLayerMixed) {
        $stillMarkers = @(Get-ChildItem -LiteralPath (Join-Path $controlData 'RustLiveWallpaper/WebProfiles') -Filter 'wallpaper-identity.json' -File -Recurse)
        $stillMarker = @($stillMarkers | Where-Object { $editedLayerChild.CommandLine.Contains($_.DirectoryName) } | Select-Object -First 1)
        Measure-WebIntervals 'layer-still' $editedLayerChild.ProcessId $(if ($stillMarker.Count -eq 1) { $stillMarker[0] } else { $null })
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close edited layered project preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($editedLayerWindow); $i++) { Start-Sleep -Milliseconds 250 }
    Write-Output ('Edited layered project preview: loaded=' + $layerOpacityLoaded + '; mixed=' + $editedLayerMixed + '; originalKept=True; samples=' + ($editedLayerSamples -join '|') + '; status=' + $editedLayerStatus)
    if (-not $editedLayerMixed -or [WebPreviewProbe]::Exists($editedLayerWindow)) { throw 'Edited layered project preview did not render or close.' }
    $replacementSourceHash = (Get-FileHash -LiteralPath $editedLayerHtml -Algorithm SHA256).Hash
    $badImage = Join-Path $work 'corrupt-image.png'
    [IO.File]::WriteAllText($badImage, 'not a PNG image')
    if (-not [WebPreviewProbe]::PostControlClick($controlWindow, 152)) { throw 'Could not open corrupt replacement picker.' }
    $badDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $badDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $badDialog = [WebPreviewProbe]::OwnedDialog($controlWindow) }
    if ($badDialog -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::ChooseFilePickerPath($badDialog, $badImage)) { throw 'Could not select corrupt overlay.' }
    $badRejected = $false
    for ($i = 0; $i -lt 80 -and -not $badRejected; $i++) {
        Start-Sleep -Milliseconds 250
        $badRejected = [WebPreviewProbe]::ControlText($controlWindow, 130) -match 'Image could not be decoded'
    }
    if (-not $badRejected -or [IO.Directory]::Exists((Join-Path $work 'Layered scene 2')) -or (Get-FileHash -LiteralPath $editedLayerHtml -Algorithm SHA256).Hash -ne $replacementSourceHash) { throw 'Invalid replacement was not rejected safely.' }
    Write-Output 'Corrupt replacement check: rejected=True; originalKept=True'
    if (-not [WebPreviewProbe]::PostControlClick($controlWindow, 152)) { throw 'Could not open overlay replacement picker.' }
    $replacementDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $replacementDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $replacementDialog = [WebPreviewProbe]::OwnedDialog($controlWindow) }
    if ($replacementDialog -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::ChooseFilePickerPath($replacementDialog, $replacementImage)) { throw 'Could not select replacement overlay.' }
    $replacementProject = Join-Path $work 'Layered scene 2/project.rlwp'
    $replacementHtml = Join-Path $work 'Layered scene 2/scene.html'
    $replacementReady = $false
    for ($i = 0; $i -lt 120 -and -not $replacementReady; $i++) {
        Start-Sleep -Milliseconds 250
        $replacementReady = [IO.File]::Exists($replacementProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $replacementReady -or (Get-FileHash -LiteralPath $editedLayerHtml -Algorithm SHA256).Hash -ne $replacementSourceHash) { throw 'Overlay replacement failed or changed the original.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not preview replacement scene.' }
    $replacementChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $replacementChild; $i++) {
        Start-Sleep -Milliseconds 250
        $replacementChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($replacementHtml) }) | Select-Object -First 1
    }
    if ($null -eq $replacementChild) { throw 'Replacement scene did not start preview.' }
    $replacementWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $replacementWindow -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $replacementWindow = [WebPreviewProbe]::Find([uint32]$replacementChild.ProcessId) }
    if ($replacementWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($replacementWindow)) { throw 'Could not foreground replacement scene preview.' }
    $replacementMixed = $false
    $replacementSamples = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt 40 -and -not $replacementMixed; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($replacementWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        if ($replacementSamples.Count -lt 6) { $replacementSamples.Add(('{0},{1},{2}' -f $pixel.R, $pixel.G, $pixel.B)) }
        $replacementMixed = $pixel.R -ge 55 -and $pixel.R -le 100 -and $pixel.G -ge 155 -and $pixel.G -le 200 -and $pixel.B -lt 40
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close replacement scene preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($replacementWindow); $i++) { Start-Sleep -Milliseconds 250 }
    Write-Output ('Replacement scene preview: mixed=' + $replacementMixed + '; originalKept=True; samples=' + ($replacementSamples -join '|'))
    if (-not $replacementMixed -or [WebPreviewProbe]::Exists($replacementWindow)) { throw 'Replacement scene preview did not render or close.' }
    $swapSourceHash = (Get-FileHash -LiteralPath $replacementHtml -Algorithm SHA256).Hash
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 153)) { throw 'Could not request a swapped layer copy.' }
    $swapProject = Join-Path $work 'Layered scene 3/project.rlwp'
    $swapHtml = Join-Path $work 'Layered scene 3/scene.html'
    $swapReady = $false
    for ($i = 0; $i -lt 120 -and -not $swapReady; $i++) {
        Start-Sleep -Milliseconds 250
        $swapReady = [IO.File]::Exists($swapProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $swapReady -or (Get-FileHash -LiteralPath $replacementHtml -Algorithm SHA256).Hash -ne $swapSourceHash) { throw 'Layer swap failed or changed its source.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not preview swapped scene.' }
    $swapChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $swapChild; $i++) {
        Start-Sleep -Milliseconds 250
        $swapChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($swapHtml) }) | Select-Object -First 1
    }
    if ($null -eq $swapChild) { throw 'Swapped scene did not start preview.' }
    $swapWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $swapWindow -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $swapWindow = [WebPreviewProbe]::Find([uint32]$swapChild.ProcessId) }
    if ($swapWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($swapWindow)) { throw 'Could not foreground swapped scene preview.' }
    $swapMixed = $false
    $swapSamples = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt 40 -and -not $swapMixed; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($swapWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        if ($swapSamples.Count -lt 6) { $swapSamples.Add(('{0},{1},{2}' -f $pixel.R, $pixel.G, $pixel.B)) }
        $swapMixed = $pixel.R -ge 155 -and $pixel.R -le 200 -and $pixel.G -ge 55 -and $pixel.G -le 100 -and $pixel.B -lt 40
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close swapped scene preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($swapWindow); $i++) { Start-Sleep -Milliseconds 250 }
    Write-Output ('Swapped scene preview: mixed=' + $swapMixed + '; originalKept=True; samples=' + ($swapSamples -join '|'))
    if (-not $swapMixed -or [WebPreviewProbe]::Exists($swapWindow)) { throw 'Swapped scene preview did not render or close.' }
    # Reuse the exact still scene's images and opacity for the animated sample.
    $beforeFadeHash = (Get-FileHash -LiteralPath $editedLayerHtml -Algorithm SHA256).Hash
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $editedLayerProject) -or -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 1) -or -not [WebPreviewProbe]::ClickControl($controlWindow, 155)) { throw 'Could not save fade animation copy.' }
    $fadeProject = Join-Path $work 'Layered scene 4/project.rlwp'
    $fadeHtml = Join-Path $work 'Layered scene 4/scene.html'
    $fadeReady = $false
    for ($i = 0; $i -lt 120 -and -not $fadeReady; $i++) {
        Start-Sleep -Milliseconds 250
        $fadeReady = [IO.File]::Exists($fadeProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $fadeReady -or (Get-FileHash -LiteralPath $editedLayerHtml -Algorithm SHA256).Hash -ne $beforeFadeHash) { throw 'Fade animation copy failed or changed its source.' }
    if (-not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 0) -or -not [WebPreviewProbe]::SetControlText($controlWindow, 148, '5') -or -not [WebPreviewProbe]::ClickControl($controlWindow, 149)) { throw 'Could not reload fade animation settings.' }
    $fadeLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $fadeLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $fadeLoaded = [WebPreviewProbe]::ComboIndex($controlWindow, 154) -eq 1 -and [WebPreviewProbe]::ControlText($controlWindow, 148) -eq '70' -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Layer settings loaded'
    }
    if (-not $fadeLoaded -or -not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not preview fade animation.' }
    $fadeChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $fadeChild; $i++) {
        Start-Sleep -Milliseconds 250
        $fadeChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($fadeHtml) }) | Select-Object -First 1
    }
    if ($null -eq $fadeChild) { throw 'Fade scene did not start preview.' }
    $fadeWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $fadeWindow -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $fadeWindow = [WebPreviewProbe]::Find([uint32]$fadeChild.ProcessId) }
    if ($fadeWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($fadeWindow)) { throw 'Could not foreground fade scene preview.' }
    $fadeMarkers = @(Get-ChildItem -LiteralPath (Join-Path $controlData 'RustLiveWallpaper/WebProfiles') -Filter 'wallpaper-identity.json' -File -Recurse)
    $fadeMarker = @($fadeMarkers | Where-Object { $fadeChild.CommandLine.Contains($_.DirectoryName) } | Select-Object -First 1)
    $fadeSequence = ''
    $fadeSamples = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt 80 -and $fadeSequence -notmatch 'HGH|GHG'; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($fadeWindow)
        if ($null -eq $point) { continue }
        $pixel = Get-TestPixel $point[0] $point[1]
        if ($fadeSamples.Count -lt 8) { $fadeSamples.Add(('{0},{1},{2}' -f $pixel.R, $pixel.G, $pixel.B)) }
        $frame = if ($pixel.R -lt 100 -and $pixel.G -lt 40 -and $pixel.B -gt 145) { 'H' } elseif ($pixel.R -gt 220 -and $pixel.G -lt 40 -and $pixel.B -lt 35) { 'G' } else { '' }
        if ($frame -and ($fadeSequence.Length -eq 0 -or $fadeSequence[$fadeSequence.Length - 1] -ne $frame[0])) { $fadeSequence += $frame }
    }
    # Resource samples are taken after pixel probing, without repeated screen reads.
    Measure-WebIntervals 'layer-fade' $fadeChild.ProcessId $(if ($fadeMarker.Count -eq 1) { $fadeMarker[0] } else { $null })
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close fade scene preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($fadeWindow); $i++) { Start-Sleep -Milliseconds 250 }
    Write-Output ('Fade scene preview: loaded=' + $fadeLoaded + '; sequence=' + $fadeSequence + '; originalKept=True; samples=' + ($fadeSamples -join '|'))
    if ($fadeSequence -notmatch 'HGH|GHG' -or [WebPreviewProbe]::Exists($fadeWindow)) { throw 'Fade scene preview did not animate or close.' }
    $fastFadeProject = Join-Path $work 'Layered scene 5/project.rlwp'
    $slowFadeProject = Join-Path $work 'Layered scene 6/project.rlwp'
    foreach ($speed in @(@(2, 2, $fastFadeProject), @(3, 8, $slowFadeProject))) {
        if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $fadeProject) -or
            -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, $speed[0]) -or
            -not [WebPreviewProbe]::ClickControl($controlWindow, 155)) { throw 'Could not save fade speed.' }
        $speedReady = $false
        for ($i = 0; $i -lt 120 -and -not $speedReady; $i++) {
            Start-Sleep -Milliseconds 250
            $speedReady = [IO.File]::Exists($speed[2]) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
        }
        if (-not $speedReady) { throw 'Fade speed copy was not created.' }
        $speedHtml = [IO.File]::ReadAllText((Join-Path (Split-Path $speed[2]) 'scene.html'))
        if (-not $speedHtml.Contains(('animation:rlwp-fade {0}s ease-in-out infinite' -f $speed[1]))) { throw 'Saved fade speed did not match the selection.' }
        if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $speed[2]) -or
            -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 0) -or
            -not [WebPreviewProbe]::ClickControl($controlWindow, 149)) { throw 'Could not load fade speed settings.' }
        $speedLoaded = $false
        for ($i = 0; $i -lt 80 -and -not $speedLoaded; $i++) {
            Start-Sleep -Milliseconds 250
            $speedLoaded = [WebPreviewProbe]::ComboIndex($controlWindow, 154) -eq $speed[0] -and [WebPreviewProbe]::ControlText($controlWindow, 148) -eq '70' -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Layer settings loaded'
        }
        if (-not $speedLoaded) { throw 'Fade speed did not round trip through the controls.' }
        Write-Output ('Fade speed settings: seconds=' + $speed[1] + '; loaded=True')
    }
    $combinedProject = Join-Path $work 'Layered scene 7/project.rlwp'
    $fadeSourceHash = (Get-FileHash -LiteralPath $fadeHtml -Algorithm SHA256).Hash
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $fadeProject) -or
        -not [WebPreviewProbe]::SetControlText($controlWindow, 148, '42') -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 3) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 157, 1) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 158, 1) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 156)) { throw 'Could not save both layer settings.' }
    $combinedReady = $false
    for ($i = 0; $i -lt 120 -and -not $combinedReady; $i++) {
        Start-Sleep -Milliseconds 250
        $combinedReady = [IO.File]::Exists($combinedProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $combinedReady -or (Get-FileHash -LiteralPath $fadeHtml -Algorithm SHA256).Hash -ne $fadeSourceHash) { throw 'Combined settings copy failed or changed its source.' }
    if (-not [IO.File]::ReadAllText((Join-Path (Split-Path $combinedProject) 'scene.html')).Contains('object-fit:contain')) { throw 'Scene fit was not saved.' }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $combinedProject) -or
        -not [WebPreviewProbe]::SetControlText($controlWindow, 148, '5') -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 0) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 157, 0) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 158, 0) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 149)) { throw 'Could not reload combined settings.' }
    $combinedLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $combinedLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $combinedLoaded = [WebPreviewProbe]::ComboIndex($controlWindow, 154) -eq 3 -and [WebPreviewProbe]::ComboIndex($controlWindow, 157) -eq 1 -and [WebPreviewProbe]::ComboIndex($controlWindow, 158) -eq 1 -and [WebPreviewProbe]::ControlText($controlWindow, 148) -eq '42' -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Layer settings loaded'
    }
    if (-not $combinedLoaded) { throw 'Combined layer settings did not round trip.' }
    Write-Output 'Combined layer settings: opacity=42; animation=8s; fit=contain; originalKept=True; loaded=True'
    $independentProject = Join-Path $work 'Layered scene 8/project.rlwp'
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $combinedProject) -or
        -not [WebPreviewProbe]::SetControlText($controlWindow, 148, '100') -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 154, 0) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 157, 0) -or
        -not [WebPreviewProbe]::SelectCombo($controlWindow, 158, 1) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 156)) { throw 'Could not save independent layer fits.' }
    $independentReady = $false
    for ($i = 0; $i -lt 120 -and -not $independentReady; $i++) {
        Start-Sleep -Milliseconds 250
        $independentReady = [IO.File]::Exists($independentProject) -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Created project '
    }
    if (-not $independentReady) { throw 'Independent layer fits were not saved.' }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $independentProject) -or -not [WebPreviewProbe]::SelectCombo($controlWindow, 157, 2) -or -not [WebPreviewProbe]::SelectCombo($controlWindow, 158, 2) -or -not [WebPreviewProbe]::ClickControl($controlWindow, 149)) { throw 'Could not load independent fits.' }
    $independentLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $independentLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $independentLoaded = [WebPreviewProbe]::ComboIndex($controlWindow, 157) -eq 0 -and [WebPreviewProbe]::ComboIndex($controlWindow, 158) -eq 1 -and [WebPreviewProbe]::ControlText($controlWindow, 130) -match '^Layer settings loaded'
    }
    if (-not $independentLoaded) { throw 'Independent layer fits did not round trip.' }
    Write-Output 'Independent layer settings: base=cover; overlay=contain; loaded=True'
    # Compare a compositing hint with the existing animation on the same runner.
    # ABBA order reduces, but cannot eliminate, effects of changing host load.
    # Each trial uses a fresh browser process/profile and the same page and assets.
    $abDirectory = Join-Path $work 'fade-ab'
    [IO.Directory]::CreateDirectory($abDirectory) | Out-Null
    [IO.File]::Copy((Join-Path (Split-Path $fadeHtml) 'base.png'), (Join-Path $abDirectory 'base.png'))
    [IO.File]::Copy((Join-Path (Split-Path $fadeHtml) 'overlay.png'), (Join-Path $abDirectory 'overlay.png'))
    $abPage = Join-Path $abDirectory 'scene.html'
    $unhinted = [IO.File]::ReadAllText($fadeHtml)
    $needle = ';animation:rlwp-fade 4s ease-in-out infinite'
    if (-not $unhinted.Contains($needle) -or $unhinted.Contains('will-change:opacity')) { throw 'Unexpected fade fixture for AB comparison.' }
    $hinted = $unhinted.Replace($needle, ';will-change:opacity' + $needle)
    $variants = @('unhinted', 'hinted', 'hinted', 'unhinted', 'fast', 'slow')
    for ($trial = 0; $trial -lt $variants.Count; $trial++) {
        $variant = $variants[$trial]
        $abContent = switch ($variant) {
            'hinted' { $hinted }
            'fast' { [IO.File]::ReadAllText((Join-Path (Split-Path $fastFadeProject) 'scene.html')) }
            'slow' { [IO.File]::ReadAllText((Join-Path (Split-Path $slowFadeProject) 'scene.html')) }
            default { $unhinted }
        }
        [IO.File]::WriteAllText($abPage, $abContent)
        $abProfile = Join-Path $work ('fade-ab-profile-' + $trial)
        $abStart = [System.Diagnostics.ProcessStartInfo]::new()
        $abStart.FileName = $exe
        $abStart.UseShellExecute = $false
        $abStart.CreateNoWindow = $true
        $abStart.RedirectStandardInput = $true
        $abStart.RedirectStandardOutput = $true
        $abStart.RedirectStandardError = $true
        foreach ($argument in @($abPage, $abProfile, '--stay')) { [void]$abStart.ArgumentList.Add($argument) }
        $abProcess = [System.Diagnostics.Process]::Start($abStart)
        $abReady = $abProcess.StandardOutput.ReadLineAsync()
        $abError = $abProcess.StandardError.ReadToEndAsync()
        try {
            $abWindow = [IntPtr]::Zero
            for ($i = 0; $i -lt 120 -and $abWindow -eq [IntPtr]::Zero -and -not $abProcess.HasExited; $i++) {
                Start-Sleep -Milliseconds 250
                $abWindow = [WebPreviewProbe]::Find([uint32]$abProcess.Id)
            }
            if ($abWindow -eq [IntPtr]::Zero -or -not $abReady.Wait(30000) -or $abReady.GetAwaiter().GetResult() -ne 'HTML navigation completed; preview running.' -or -not [WebPreviewProbe]::Activate($abWindow)) { throw 'AB preview did not become ready.' }
            $abSequence = ''
            for ($i = 0; $i -lt 60 -and $abSequence -notmatch 'HG|GH'; $i++) {
                Start-Sleep -Milliseconds 250
                $point = [WebPreviewProbe]::Center($abWindow)
                if ($null -eq $point) { continue }
                $pixel = Get-TestPixel $point[0] $point[1]
                $frame = if ($pixel.R -lt 100 -and $pixel.G -lt 40 -and $pixel.B -gt 145) { 'H' } elseif ($pixel.R -gt 220 -and $pixel.G -lt 40 -and $pixel.B -lt 35) { 'G' } else { '' }
                if ($frame -and ($abSequence.Length -eq 0 -or $abSequence[$abSequence.Length - 1] -ne $frame[0])) { $abSequence += $frame }
            }
            if ($abSequence -notmatch 'HG|GH') { throw ('AB preview did not animate: ' + $variant) }
            Start-Sleep -Seconds 2
            $abFirst = Get-WebProcessSample $abProcess.Id $abProfile
            Start-Sleep -Seconds 5
            $abLast = Get-WebProcessSample $abProcess.Id $abProfile
            Write-WebMeasurement ('fade-ab-' + ($trial + 1) + '-' + $variant) $abFirst $abLast
            Write-Output ('Fade AB visual: trial=' + ($trial + 1) + '; variant=' + $variant + '; sequence=' + $abSequence)
        } finally {
            $abProcess.StandardInput.Close()
            if (-not $abProcess.WaitForExit(10000)) { $abProcess.Kill(); $abProcess.WaitForExit() }
            if ($abError.IsCompleted) {
                $abDiagnostic = $abError.GetAwaiter().GetResult()
                if ($abDiagnostic) { Write-Output ('Fade AB stderr: ' + $abDiagnostic) }
            }
            $abProcess.Dispose()
        }
        for ($i = 0; $i -lt 60; $i++) {
            $abRemaining = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($abProfile) })
            if ($abRemaining.Count -eq 0) { break }
            Start-Sleep -Milliseconds 250
        }
        if ($abRemaining.Count -ne 0) { throw 'AB preview browser processes did not exit.' }
    }
    # Check fit geometry with identical wide red layers and a contrasting black background.
    $fitDirectory = Join-Path $work 'fit-geometry'
    [IO.Directory]::CreateDirectory($fitDirectory) | Out-Null
    $strip = [Drawing.Bitmap]::new(16, 2)
    $stripGraphics = [Drawing.Graphics]::FromImage($strip)
    try {
        $stripGraphics.Clear([Drawing.Color]::Red)
        $strip.Save((Join-Path $fitDirectory 'base.png'), [Drawing.Imaging.ImageFormat]::Png)
        $strip.Save((Join-Path $fitDirectory 'overlay.png'), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $stripGraphics.Dispose(); $strip.Dispose() }
    $fitHtml = [IO.File]::ReadAllText((Join-Path (Split-Path $combinedProject) 'scene.html'))
    foreach ($mode in @('contain', 'cover', 'fill', 'independent')) {
        $fitPage = Join-Path $fitDirectory 'scene.html'
        if ($mode -eq 'independent') {
            $blueStrip = [Drawing.Bitmap]::new(16, 2)
            $blueGraphics = [Drawing.Graphics]::FromImage($blueStrip)
            try { $blueGraphics.Clear([Drawing.Color]::Blue); [IO.File]::Delete((Join-Path $fitDirectory 'overlay.png')); $blueStrip.Save((Join-Path $fitDirectory 'overlay.png'), [Drawing.Imaging.ImageFormat]::Png) } finally { $blueGraphics.Dispose(); $blueStrip.Dispose() }
            $modeHtml = [IO.File]::ReadAllText((Join-Path (Split-Path $independentProject) 'scene.html'))
        } else { $modeHtml = $fitHtml.Replace('object-fit:contain', ('object-fit:' + $mode)) }
        [IO.File]::WriteAllText($fitPage, $modeHtml)
        $fitStart = [System.Diagnostics.ProcessStartInfo]::new()
        $fitStart.FileName = $exe; $fitStart.UseShellExecute = $false; $fitStart.CreateNoWindow = $true
        $fitStart.RedirectStandardInput = $true; $fitStart.RedirectStandardOutput = $true; $fitStart.RedirectStandardError = $true
        foreach ($argument in @($fitPage, (Join-Path $work ('fit-profile-' + $mode)), '--stay')) { [void]$fitStart.ArgumentList.Add($argument) }
        $fitProcess = [System.Diagnostics.Process]::Start($fitStart)
        $fitReady = $fitProcess.StandardOutput.ReadLineAsync()
        $fitErrors = $fitProcess.StandardError.ReadToEndAsync()
        try {
            $fitWindow = [IntPtr]::Zero
            for ($i = 0; $i -lt 120 -and $fitWindow -eq [IntPtr]::Zero -and -not $fitProcess.HasExited; $i++) { Start-Sleep -Milliseconds 250; $fitWindow = [WebPreviewProbe]::Find([uint32]$fitProcess.Id) }
            if ($fitWindow -eq [IntPtr]::Zero -or -not $fitReady.Wait(30000) -or $fitReady.GetAwaiter().GetResult() -ne 'HTML navigation completed; preview running.' -or -not [WebPreviewProbe]::Activate($fitWindow)) { throw 'Fit geometry preview did not become ready.' }
            $fitMatches = $false
            for ($i = 0; $i -lt 40 -and -not $fitMatches; $i++) {
                Start-Sleep -Milliseconds 250
                $centerPoint = [WebPreviewProbe]::AtFraction($fitWindow, 50, 50)
                $edgePoint = [WebPreviewProbe]::AtFraction($fitWindow, 50, 10)
                if ($null -eq $centerPoint -or $null -eq $edgePoint) { continue }
                $centerPixel = Get-TestPixel $centerPoint[0] $centerPoint[1]
                $edgePixel = Get-TestPixel $edgePoint[0] $edgePoint[1]
                $centerRed = $centerPixel.R -gt 220 -and $centerPixel.G -lt 40 -and $centerPixel.B -lt 40
                $edgeRed = $edgePixel.R -gt 220 -and $edgePixel.G -lt 40 -and $edgePixel.B -lt 40
                $edgeBlack = $edgePixel.R -lt 30 -and $edgePixel.G -lt 30 -and $edgePixel.B -lt 30
                $centerBlue = $centerPixel.R -lt 40 -and $centerPixel.G -lt 40 -and $centerPixel.B -gt 220
                $fitMatches = if ($mode -eq 'independent') { $centerBlue -and $edgeRed } else { $centerRed -and $(if ($mode -eq 'contain') { $edgeBlack } else { $edgeRed }) }
            }
            Write-Output ('Scene fit geometry: mode=' + $mode + '; matched=' + $fitMatches)
            if (-not $fitMatches) { throw ('Scene fit geometry did not match: ' + $mode) }
        } finally {
            $fitProcess.StandardInput.Close()
            if (-not $fitProcess.WaitForExit(10000)) { $fitProcess.Kill(); $fitProcess.WaitForExit() }
            if ($fitErrors.IsCompleted -and $fitErrors.GetAwaiter().GetResult()) { Write-Output ('Fit geometry stderr: ' + $fitErrors.GetAwaiter().GetResult()) }
            $fitProcess.Dispose()
        }
    }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $page) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 116)) { throw 'Could not add HTML page to the library.' }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $webProject)) { throw 'Could not select HTML project.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not request HTML preview.' }
    $previewChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $previewChild; $i++) {
        Start-Sleep -Milliseconds 250
        $previewChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'") | Select-Object -First 1
    }
    if ($null -eq $previewChild) { throw 'Control app did not start HTML preview.' }
    $previewWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 100 -and $previewWindow -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $previewWindow = [WebPreviewProbe]::Find([uint32]$previewChild.ProcessId)
    }
    if ($previewWindow -eq [IntPtr]::Zero) { throw 'HTML preview window did not appear.' }
    if (-not [WebPreviewProbe]::Activate($previewWindow)) { throw 'Could not foreground HTML preview.' }
    $previewSequence = ''
    for ($i = 0; $i -lt 240 -and $previewSequence -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($previewWindow)
        if ($null -eq $point) { continue }
        $frame = Get-TestFrame (Get-TestPixel $point[0] $point[1])
        if ($frame -and ($previewSequence.Length -eq 0 -or $previewSequence[$previewSequence.Length - 1] -ne $frame[0])) { $previewSequence += $frame }
    }
    if ($previewSequence -notmatch 'MGM|GMG') { throw 'HTML preview did not animate through the control app.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close HTML preview.' }
    for ($i = 0; $i -lt 80 -and [WebPreviewProbe]::Exists($previewWindow); $i++) { Start-Sleep -Milliseconds 250 }
    if ([WebPreviewProbe]::Exists($previewWindow)) { throw 'HTML preview window remained open.' }
    [WebPreviewProbe]::Hide($controlWindow)
    $terminal = [WebPreviewProbe]::HideTerminalAt(200, 125)
    Start-Sleep -Milliseconds 500
    if (Get-TestFrame (Get-TestPixel 200 125)) { throw 'Control desktop baseline matches fixture colors.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not start HTML wallpaper.' }
    $sequence = ''
    for ($i = 0; $i -lt 240 -and $sequence -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($sequence.Length -eq 0 -or $sequence[$sequence.Length - 1] -ne $frame[0])) { $sequence += $frame }
    }
    if ($sequence -notmatch 'MGM|GMG') { throw 'Control app did not display animated HTML wallpaper.' }
    $settingsPath = Join-Path $controlData 'RustLiveWallpaper/settings.json'
    $savedPage = ''
    $emptyMpv = $false
    for ($i = 0; $i -lt 80 -and ($savedPage -ne $webProject -or -not $emptyMpv); $i++) {
        if ([IO.File]::Exists($settingsPath)) {
            $saved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $savedPage = if ($saved.assignments.Count -eq 1) { -join ($saved.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
            $emptyMpv = $saved.mpv.Count -eq 0
        }
        if ($savedPage -ne $webProject -or -not $emptyMpv) { Start-Sleep -Milliseconds 250 }
    }
    if ($savedPage -ne $webProject -or -not $emptyMpv) { throw 'HTML project assignment or empty mpv path was not saved.' }
    $projectHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    $projectHash = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    $descriptorHash = (Get-FileHash -LiteralPath $webProject -Algorithm SHA256).Hash
    if ($projectHosts.Count -ne 1 -or -not [WebPreviewProbe]::ClickControl($controlWindow, 137)) { throw 'Could not load the active HTML project in the editor.' }
    $editorLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $editorLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $editorLoaded = [WebPreviewProbe]::ControlText($controlWindow, 139) -eq 'scene #1.html'
    }
    if (-not $editorLoaded -or -not [WebPreviewProbe]::SetControlText($controlWindow, 139, 'scene #2.html') -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 146)) { throw 'Could not request an unsaved HTML project preview.' }
    $editedWebPreview = $null
    for ($i = 0; $i -lt 120 -and $null -eq $editedWebPreview; $i++) {
        Start-Sleep -Milliseconds 250
        $editedWebPreview = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" |
            Where-Object { $_.ProcessId -ne $projectHosts[0].ProcessId -and $_.CommandLine.Contains($secondPage) }) | Select-Object -First 1
    }
    if ($null -eq $editedWebPreview -or [WebPreviewProbe]::ControlText($controlWindow, 130) -notmatch '^Previewing trusted unsaved HTML') {
        throw 'Unsaved HTML preview did not start with the edited source.'
    }
    $editedPreviewWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 120 -and $editedPreviewWindow -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $editedPreviewWindow = [WebPreviewProbe]::Find([uint32]$editedWebPreview.ProcessId)
    }
    if ($editedPreviewWindow -eq [IntPtr]::Zero -or -not [WebPreviewProbe]::Activate($editedPreviewWindow)) {
        throw 'Unsaved HTML preview window was unavailable.'
    }
    $editedPreviewFrames = ''
    for ($i = 0; $i -lt 60 -and $editedPreviewFrames -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $point = [WebPreviewProbe]::Center($editedPreviewWindow)
        if ($null -eq $point) { continue }
        $frame = Get-TestFrame (Get-TestPixel $point[0] $point[1])
        if ($frame -and ($editedPreviewFrames.Length -eq 0 -or $editedPreviewFrames[$editedPreviewFrames.Length - 1] -ne $frame[0])) { $editedPreviewFrames += $frame }
    }
    $duringEditedPreview = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($editedPreviewFrames -notmatch 'MGM|GMG' -or $duringEditedPreview.Count -ne 2 -or
        @($duringEditedPreview | Where-Object { $_.ProcessId -eq $projectHosts[0].ProcessId }).Count -ne 1 -or
        [WebPreviewProbe]::ControlText($controlWindow, 102) -ne $webProject -or
        [WebPreviewProbe]::ControlText($controlWindow, 139) -ne 'scene #2.html' -or
        (Get-FileHash -LiteralPath $webProject -Algorithm SHA256).Hash -ne $descriptorHash -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $projectHash) {
        throw 'Unsaved HTML preview did not animate or changed the wallpaper, project, or settings.'
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 128)) { throw 'Could not close unsaved HTML preview.' }
    $editedPreviewClosed = $false
    for ($i = 0; $i -lt 80 -and -not $editedPreviewClosed; $i++) {
        Start-Sleep -Milliseconds 250
        $remainingHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        $editedPreviewClosed = -not [WebPreviewProbe]::Exists($editedPreviewWindow) -and $remainingHosts.Count -eq 1 -and
            $remainingHosts[0].ProcessId -eq $projectHosts[0].ProcessId
    }
    if (-not $editedPreviewClosed) { throw 'Unsaved HTML preview did not close while preserving the wallpaper.' }
    Write-Output ('Unsaved HTML project preview: animated=True; wallpaperAndSettingsKept=True; sourceKept=True; sequence=' + $editedPreviewFrames)
    if ($projectHosts.Count -ne 1 -or -not [WebPreviewProbe]::SetControlText($controlWindow, 102, $invalidProject) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not test an invalid project replacement.' }
    $afterInvalid = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($afterInvalid.Count -ne 1 -or $afterInvalid[0].ProcessId -ne $projectHosts[0].ProcessId -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $projectHash -or
        [WebPreviewProbe]::ControlText($controlWindow, 130) -notmatch 'Project source') { throw 'Invalid project changed the active wallpaper or saved settings.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 108)) { throw 'Could not stop HTML project.' }
    for ($i = 0; $i -lt 80 -and @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'").Count -ne 0; $i++) { Start-Sleep -Milliseconds 100 }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 109)) { throw 'Could not restore HTML project.' }
    $restoredProject = $false
    $restoredFrames = ''
    for ($i = 0; $i -lt 120 -and -not $restoredProject; $i++) {
        Start-Sleep -Milliseconds 250
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($restoredFrames.Length -eq 0 -or $restoredFrames[$restoredFrames.Length - 1] -ne $frame[0])) { $restoredFrames += $frame }
        $restoredProject = $hosts.Count -eq 1 -and $restoredFrames -match 'MGM|GMG'
    }
    if (-not $restoredProject -or -not [WebPreviewProbe]::SetControlText($controlWindow, 102, $page)) { throw 'HTML project was not restored.' }
    Write-Output 'HTML project check: preview=True; started=True; saved=True; invalidPreserved=True; restored=True'
    $beforeForget = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($beforeForget.Count -ne 1 -or -not [WebPreviewProbe]::ClickControl($controlWindow, 133)) { throw 'Could not forget the saved HTML assignment.' }
    $forgotten = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $afterForget = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($forgotten.assignments.Count -ne 0 -or $afterForget.Count -ne 1 -or $beforeForget[0].ProcessId -ne $afterForget[0].ProcessId -or
        [WebPreviewProbe]::ControlText($controlWindow, 130) -notmatch '^Saved wallpaper forgotten') { throw 'Forgetting the saved assignment changed playback or did not save.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 109) -or
        [WebPreviewProbe]::ControlText($controlWindow, 130) -ne 'No saved wallpaper assignments.') { throw 'A forgotten assignment could still be restored.' }
    $afterForgetSequence = ''
    for ($i = 0; $i -lt 40 -and $afterForgetSequence -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($afterForgetSequence.Length -eq 0 -or $afterForgetSequence[$afterForgetSequence.Length - 1] -ne $frame[0])) { $afterForgetSequence += $frame }
    }
    if ($afterForgetSequence -notmatch 'MGM|GMG') { throw 'HTML animation stopped after forgetting its assignment.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not save the HTML assignment again.' }
    $savedPage = ''
    for ($i = 0; $i -lt 120 -and $savedPage -ne $page; $i++) {
        Start-Sleep -Milliseconds 250
        $saved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $savedPage = if ($saved.assignments.Count -eq 1) { -join ($saved.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
    }
    if ($savedPage -ne $page) { throw 'HTML assignment was not saved after restarting.' }
    $newHost = $null
    $restartFrames = ''
    for ($i = 0; $i -lt 120 -and ($null -eq $newHost -or $restartFrames -notmatch 'MGM|GMG'); $i++) {
        Start-Sleep -Milliseconds 250
        $replacement = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        if ($replacement.Count -eq 1 -and $replacement[0].ProcessId -ne $beforeForget[0].ProcessId) { $newHost = $replacement[0] }
        if ($null -ne $newHost) {
            $frame = Get-TestFrame (Get-TestPixel 200 125)
            if ($frame -and ($restartFrames.Length -eq 0 -or $restartFrames[$restartFrames.Length - 1] -ne $frame[0])) { $restartFrames += $frame }
        }
    }
    if ($null -eq $newHost -or $restartFrames -notmatch 'MGM|GMG') { throw 'Restarted HTML did not become visibly animated.' }
    Write-Output ('Forget saved HTML check: assignmentRemoved=True; sameHost=True; animated=' + $afterForgetSequence + '; restoreEmpty=True; savedAgain=True')
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not pause HTML wallpaper.' }
    Start-Sleep -Seconds 3
    $controlPaused = Get-TestFrame (Get-TestPixel 200 125)
    if (-not $controlPaused) { throw 'Control pause did not retain an HTML frame.' }
    for ($i = 0; $i -lt 8; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $controlPaused) { throw 'Control pause did not stop HTML animation.' }
    }
    $report = [WebPreviewProbe]::ControlText($controlWindow, 134)
    if ($report -notmatch '1 paused, 0 active, 0 waiting') { throw "HTML pause report did not match the paused host: $report" }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not resume HTML wallpaper.' }
    $controlResumed = ''
    for ($i = 0; $i -lt 24 -and $controlResumed -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($controlResumed.Length -eq 0 -or $controlResumed[$controlResumed.Length - 1] -ne $frame[0])) { $controlResumed += $frame }
    }
    if ($controlResumed -notmatch 'MGM|GMG') { throw 'Control app did not resume HTML animation.' }
    $report = ''
    for ($i = 0; $i -lt 20 -and $report -notmatch '0 paused, 1 active, 0 waiting'; $i++) {
        Start-Sleep -Milliseconds 250
        $report = [WebPreviewProbe]::ControlText($controlWindow, 134)
    }
    if ($report -notmatch '0 paused, 1 active, 0 waiting') { throw "HTML resume report did not match the active host: $report" }
    $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($hosts.Count -ne 1) { throw 'Expected one HTML host before Explorer restart.' }
    $webHostId = $hosts[0].ProcessId
    Write-Output 'HTML display resize check: finding the desktop host.'
    $beforeGeometry = [WebPreviewProbe]::DesktopGeometry([uint32]$webHostId)
    if ($null -eq $beforeGeometry) { throw 'Could not inspect HTML desktop geometry.' }
    try {
        Write-Output 'HTML display resize check: selecting an alternative display mode.'
        $resolutionChange = [WebPreviewProbe]::ChangeResolution()
        Write-Output ('HTML display resize check: mode result=' + $resolutionChange)
        if ($resolutionChange -like 'unavailable:*') {
            Write-Output ('HTML display resize check skipped: ' + $resolutionChange)
        } else {
            $resized = $false
            for ($i = 0; $i -lt 80; $i++) {
                Start-Sleep -Milliseconds 250
                $geometry = [WebPreviewProbe]::DesktopGeometry([uint32]$webHostId)
                if ($null -ne $geometry -and ($geometry[0..3] -join ',') -eq ($geometry[4..7] -join ',') -and
                    ($geometry[4..7] -join ',') -ne ($beforeGeometry[4..7] -join ',')) { $resized = $true; break }
            }
            if (-not $resized) { throw 'HTML wallpaper did not follow the changed display geometry.' }
            if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not pause before restoring display size.' }
            Start-Sleep -Seconds 4
            $markerBefore = $null
            $markerX = 0
            $markerY = 0
            for ($y = 240; $y -le 320 -and $null -eq $markerBefore; $y += 10) {
                for ($x = 240; $x -le 320; $x += 10) {
                    $pixel = Get-TestPixel $x $y
                    if ($pixel.R -ge 32 -and $pixel.R -le 127 -and $pixel.G -ge 32 -and $pixel.G -le 127 -and $pixel.B -ge 192 -and
                        $pixel.ToArgb() -eq (Get-TestPixel ($x + 3) $y).ToArgb() -and
                        $pixel.ToArgb() -eq (Get-TestPixel $x ($y + 3)).ToArgb()) {
                        $markerBefore = $pixel
                        $markerX = $x
                        $markerY = $y
                        break
                    }
                }
            }
            if ($null -eq $markerBefore) {
                Write-Output ('HTML marker diagnostics: window250=' + [WebPreviewProbe]::WindowAt(250, 250) + '; window300=' + [WebPreviewProbe]::WindowAt(300, 300) + '; hostWindows=' + [WebPreviewProbe]::OwnedWindows([uint32]$webHostId))
                throw 'HTML page state marker is not visible before resize.'
            }
            $stateBeforeResize = $markerBefore.ToArgb()
            [WebPreviewProbe]::RestoreResolution()
            $restoredGeometry = $false
            for ($i = 0; $i -lt 100; $i++) {
                Start-Sleep -Milliseconds 250
                $geometry = [WebPreviewProbe]::DesktopGeometry([uint32]$webHostId)
                if ($null -ne $geometry -and ($geometry[0..3] -join ',') -eq ($beforeGeometry[0..3] -join ',')) { $restoredGeometry = $true; break }
            }
            if (-not $restoredGeometry) { throw 'Paused HTML wallpaper did not recover the original display geometry.' }
            Start-Sleep -Seconds 5
            $after = Get-TestPixel $markerX $markerY
            $stateAfterResize = $after.ToArgb()
            if ($stateAfterResize -ne $stateBeforeResize -or (Get-TestPixel ($markerX + 3) $markerY).ToArgb() -ne $stateBeforeResize -or
                (Get-TestPixel $markerX ($markerY + 3)).ToArgb() -ne $stateBeforeResize) {
                Write-Output ('HTML state diagnostics: before=' + $markerBefore.ToString() + '; after=' + $after.ToString() + '; position=' + $markerX + ',' + $markerY + '; window=' + [WebPreviewProbe]::WindowAt($markerX, $markerY) + '; hostWindows=' + [WebPreviewProbe]::OwnedWindows([uint32]$webHostId))
                throw 'HTML page state changed during paused display resize.'
            }
            $displayPaused = Get-TestFrame (Get-TestPixel 200 125)
            if (-not $displayPaused) { throw 'Paused HTML frame was not visible after display resize.' }
            for ($i = 0; $i -lt 6; $i++) {
                Start-Sleep -Milliseconds 400
                if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $displayPaused) { throw 'HTML animation resumed unexpectedly after display resize.' }
            }
            if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not resume after display resize.' }
            $displayResumed = ''
            for ($i = 0; $i -lt 40 -and $displayResumed -notmatch 'MGM|GMG'; $i++) {
                Start-Sleep -Milliseconds 250
                $frame = Get-TestFrame (Get-TestPixel 200 125)
                if ($frame -and ($displayResumed.Length -eq 0 -or $displayResumed[$displayResumed.Length - 1] -ne $frame[0])) { $displayResumed += $frame }
            }
            if ($displayResumed -notmatch 'MGM|GMG') { throw 'HTML animation did not resume after display resize.' }
            if ((Get-TestPixel $markerX $markerY).ToArgb() -ne $stateBeforeResize) { throw 'HTML page state changed after resuming.' }
            Write-Output ('HTML display resize check: ' + $resolutionChange + '; paused=' + $displayPaused + '; resumed=' + $displayResumed + '; pageStatePreserved=True')
        }
    } finally {
        [WebPreviewProbe]::RestoreResolution()
    }
    $oldShellId = [WebPreviewProbe]::ShellProcessId()
    $shell = if ($oldShellId -ne 0) { Get-Process -Id $oldShellId -ErrorAction SilentlyContinue } else { $null }
    $expectedExplorer = Join-Path $env:WINDIR 'explorer.exe'
    if ($null -eq $shell -or $shell.SessionId -ne (Get-Process -Id $PID).SessionId -or $shell.Path -ine $expectedExplorer) {
        throw 'Isolated runner shell could not be verified for restart.'
    }
    try {
        $shell.Kill()
        if (-not $shell.WaitForExit(10000)) { throw 'Isolated Explorer did not exit.' }
        if ([WebPreviewProbe]::ShellProcessId() -eq 0) { Start-Process -FilePath $expectedExplorer -WindowStyle Hidden | Out-Null }
        $newShellId = 0
        for ($i = 0; $i -lt 80; $i++) {
            Start-Sleep -Milliseconds 250
            $newShellId = [WebPreviewProbe]::ShellProcessId()
            if ($newShellId -ne 0 -and $newShellId -ne $oldShellId) { break }
        }
        if ($newShellId -eq 0 -or $newShellId -eq $oldShellId) { throw 'Isolated Explorer did not restart.' }
        $newShell = Get-Process -Id $newShellId -ErrorAction Stop
        if ($newShell.SessionId -ne (Get-Process -Id $PID).SessionId -or $newShell.Path -ine $expectedExplorer) {
            throw 'Restarted isolated runner shell could not be verified.'
        }
        [WebPreviewProbe]::Hide($controlWindow)
        [void][WebPreviewProbe]::HideTerminalAt(200, 125)
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $recovered = ''
        for ($i = 0; $i -lt 160 -and $recovered -notmatch 'MGM|GMG'; $i++) {
            Start-Sleep -Milliseconds 250
            [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
            $frame = Get-TestFrame (Get-TestPixel 200 125)
            if ($frame -and ($recovered.Length -eq 0 -or $recovered[$recovered.Length - 1] -ne $frame[0])) { $recovered += $frame }
        }
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        $sameHost = $hosts.Count -eq 1 -and $hosts[0].ProcessId -eq $webHostId
        Write-Output ('HTML Explorer recovery check: sameHost=' + $sameHost + '; animated=' + $recovered + '; foreground=' + [WebPreviewProbe]::ForegroundClass() + '; hostWindows=' + [WebPreviewProbe]::OwnedWindows([uint32]$webHostId))
        if (-not $sameHost -or $recovered -notmatch 'MGM|GMG') { throw 'HTML wallpaper did not recover after Explorer restarted.' }
    } finally {
        if ([WebPreviewProbe]::ShellProcessId() -eq 0) { Start-Process -FilePath $expectedExplorer -WindowStyle Hidden | Out-Null }
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 108)) { throw 'Could not stop HTML wallpaper.' }
    for ($i = 0; $i -lt 80; $i++) {
        $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        if ($children.Count -eq 0) { break }
        Start-Sleep -Milliseconds 250
    }
    if ($children.Count -ne 0) { throw 'HTML wallpaper host remained after Stop all.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 109)) { throw 'Could not restore HTML wallpaper.' }
    $restored = ''
    for ($i = 0; $i -lt 240 -and $restored -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($restored.Length -eq 0 -or $restored[$restored.Length - 1] -ne $frame[0])) { $restored += $frame }
    }
    if ($restored -notmatch 'MGM|GMG') {
        $restoreHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        $restoreWindows = @($restoreHosts | ForEach-Object { [WebPreviewProbe]::OwnedWindows([uint32]$_.ProcessId) }) -join '|'
        Write-Output ('HTML restore diagnostics: sequence=' + $restored + '; windowAt=' + [WebPreviewProbe]::WindowAt(200, 125) + '; hostWindows=' + $restoreWindows)
        throw 'Saved HTML wallpaper did not restore.'
    }
    $markers = @(Get-ChildItem -LiteralPath (Join-Path $controlData 'RustLiveWallpaper/WebProfiles') -Filter 'wallpaper-identity.json' -File -Recurse)
    $layerPreviewProfile = $null
    $editedLayerProfile = $null
    $replacementLayerProfile = $null
    $swapLayerProfile = $null
    $fadeLayerProfile = $null
    $previewProfile = $null
    $editedPreviewProfile = $null
    $assignmentProfile = $null
    foreach ($marker in $markers) {
        $identity = Get-Content -Raw -LiteralPath $marker.FullName | ConvertFrom-Json
        if ($identity.preview -eq $true -and $layerChild.CommandLine.Contains($marker.DirectoryName)) {
            $layerPreviewProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $editedLayerChild.CommandLine.Contains($marker.DirectoryName)) {
            $editedLayerProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $replacementChild.CommandLine.Contains($marker.DirectoryName)) {
            $replacementLayerProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $swapChild.CommandLine.Contains($marker.DirectoryName)) {
            $swapLayerProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $fadeChild.CommandLine.Contains($marker.DirectoryName)) {
            $fadeLayerProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $previewChild.CommandLine.Contains($marker.DirectoryName)) {
            $previewProfile = $marker.DirectoryName
        } elseif ($identity.preview -eq $true -and $editedWebPreview.CommandLine.Contains($marker.DirectoryName)) {
            $editedPreviewProfile = $marker.DirectoryName
        } elseif ($identity.preview -ne $true -and $beforeForget[0].CommandLine.Contains($marker.DirectoryName)) {
            $assignmentProfile = $marker.DirectoryName
        }
    }
    $restoreHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($markers.Count -ne 8 -or $null -eq $layerPreviewProfile -or $null -eq $editedLayerProfile -or $null -eq $replacementLayerProfile -or $null -eq $swapLayerProfile -or $null -eq $fadeLayerProfile -or $null -eq $previewProfile -or $null -eq $editedPreviewProfile -or $null -eq $assignmentProfile -or
        $restoreHosts.Count -ne 1 -or -not $previewChild.CommandLine.Contains($previewProfile) -or
        -not $editedWebPreview.CommandLine.Contains($editedPreviewProfile) -or
        -not $beforeForget[0].CommandLine.Contains($assignmentProfile) -or
        -not $newHost.CommandLine.Contains($assignmentProfile) -or
        -not $restoreHosts[0].CommandLine.Contains($assignmentProfile)) {
        throw 'Preview isolation or assignment profile reuse failed.'
    }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $secondPage) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 116) -or
        -not [WebPreviewProbe]::SetControlText($controlWindow, 102, $page) -or
        -not [WebPreviewProbe]::SetControlText($controlWindow, 123, '5') -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 122)) { throw 'Could not start HTML auto-change.' }
    $rotated = ''
    for ($i = 0; $i -lt 160 -and $rotated -ne $secondPage; $i++) {
        Start-Sleep -Milliseconds 250
        $saved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        if ($saved.assignments.Count -eq 1) { $rotated = -join ($saved.assignments[0].media | ForEach-Object { [char]$_ }) }
    }
    if ($rotated -ne $secondPage) { throw 'HTML auto-change did not select the second page.' }
    $markers = @(Get-ChildItem -LiteralPath (Join-Path $controlData 'RustLiveWallpaper/WebProfiles') -Filter 'wallpaper-identity.json' -File -Recurse)
    if ($markers.Count -ne 9) { throw 'Distinct HTML pages and previews did not receive separate profiles.' }
    $otherProfiles = @($markers | Where-Object { $_.DirectoryName -ne $layerPreviewProfile -and $_.DirectoryName -ne $editedLayerProfile -and $_.DirectoryName -ne $replacementLayerProfile -and $_.DirectoryName -ne $swapLayerProfile -and $_.DirectoryName -ne $fadeLayerProfile -and $_.DirectoryName -ne $previewProfile -and $_.DirectoryName -ne $editedPreviewProfile -and $_.DirectoryName -ne $assignmentProfile })
    if ($otherProfiles.Count -ne 1) { throw 'The rotated HTML profile could not be identified.' }
    $rotatedProfileReady = $false
    for ($i = 0; $i -lt 80 -and -not $rotatedProfileReady; $i++) {
        $rotatedHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        $rotatedProfileReady = $rotatedHosts.Count -eq 1 -and $rotatedHosts[0].CommandLine.Contains($otherProfiles[0].DirectoryName)
        if (-not $rotatedProfileReady) { Start-Sleep -Milliseconds 250 }
    }
    if (-not $rotatedProfileReady) { throw 'Rotated HTML did not use its own assignment profile.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 108)) { throw 'Could not stop rotated HTML wallpaper.' }
    $control.Kill()
    $control.WaitForExit()
    $control.Dispose()
    $control = $null
    $controlWindow = [IntPtr]::Zero
    $remaining = ''
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        $remaining = Get-TestFrame (Get-TestPixel 200 125)
        if (-not $remaining) { break }
    }
    if ($remaining) { throw 'HTML fixture remained visible after stopping the control app.' }
    $control = [System.Diagnostics.Process]::Start($controlStart)
    for ($i = 0; $i -lt 100 -and $controlWindow -eq [IntPtr]::Zero; $i++) {
        if ($control.HasExited) { throw 'Control app exited during restart.' }
        Start-Sleep -Milliseconds 250
        $controlWindow = [WebPreviewProbe]::FindControls([uint32]$control.Id)
    }
    if ($controlWindow -eq [IntPtr]::Zero) { throw 'Control app did not reopen.' }
    for ($i = 0; $i -lt 80 -and -not [WebPreviewProbe]::HasControl($controlWindow, 130); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not [WebPreviewProbe]::HasControl($controlWindow, 130) -or -not [WebPreviewProbe]::Responsive($controlWindow)) { throw 'Reopened control app did not finish creating controls.' }
    [WebPreviewProbe]::Hide($controlWindow)
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 109)) { throw 'Could not restore HTML after restart.' }
    $restartSequence = ''
    for ($i = 0; $i -lt 240 -and $restartSequence -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($restartSequence.Length -eq 0 -or $restartSequence[$restartSequence.Length - 1] -ne $frame[0])) { $restartSequence += $frame }
    }
    if ($restartSequence -notmatch 'MGM|GMG') { throw 'HTML wallpaper did not restore after control app restart.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not pause before HTML replacement.' }
    Start-Sleep -Seconds 3
    $beforePausedReplacement = Get-TestFrame (Get-TestPixel 200 125)
    if (-not $beforePausedReplacement) { throw 'Previous HTML frame was not visible while paused.' }
    for ($i = 0; $i -lt 8; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $beforePausedReplacement) { throw 'Previous HTML wallpaper did not pause.' }
    }
    $oldPausedHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($oldPausedHosts.Count -ne 1) { throw 'Expected one paused HTML host before replacement.' }
    $oldPausedId = [int]$oldPausedHosts[0].ProcessId
    $oldPausedSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $oldPausedPage = if ($oldPausedSettings.assignments.Count -eq 1) { -join ($oldPausedSettings.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
    if (-not $oldPausedPage -or $oldPausedPage -eq $page) { throw 'Paused replacement requires a different saved HTML page.' }
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $page) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not request HTML replacement while paused.' }
    $pausedReplacementPage = ''
    $pausedTransitionFrames = $beforePausedReplacement
    for ($i = 0; $i -lt 480 -and $pausedReplacementPage -ne $page; $i++) {
        Start-Sleep -Milliseconds 125
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and $pausedTransitionFrames[$pausedTransitionFrames.Length - 1] -ne $frame[0]) { $pausedTransitionFrames += $frame }
        if ($pausedTransitionFrames.Length -gt 2) { throw 'HTML animation was observed while replacing a paused wallpaper.' }
        if ([IO.File]::Exists($settingsPath)) {
            $replacementSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            if ($replacementSettings.assignments.Count -eq 1) { $pausedReplacementPage = -join ($replacementSettings.assignments[0].media | ForEach-Object { [char]$_ }) }
        }
    }
    if ($pausedReplacementPage -ne $page) { throw 'HTML replacement did not become ready while paused.' }
    for ($i = 0; $i -lt 24; $i++) {
        Start-Sleep -Milliseconds 125
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and $pausedTransitionFrames[$pausedTransitionFrames.Length - 1] -ne $frame[0]) { $pausedTransitionFrames += $frame }
        if ($pausedTransitionFrames.Length -gt 2) { throw 'HTML animation was observed after replacing a paused wallpaper.' }
    }
    $pausedReplacementHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($pausedReplacementHosts.Count -ne 1 -or $pausedReplacementHosts[0].ProcessId -eq $oldPausedId) { throw 'Paused HTML replacement did not replace the old host.' }
    $replacementFrame = Get-TestFrame (Get-TestPixel 200 125)
    if (-not $replacementFrame) { throw 'Replacement HTML frame was not visible while paused.' }
    for ($i = 0; $i -lt 12; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Get-TestFrame (Get-TestPixel 200 125)) -ne $replacementFrame) { throw 'New HTML wallpaper animated while the control app was paused.' }
    }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 112)) { throw 'Could not resume after paused HTML replacement.' }
    $pausedReplacementResumed = ''
    for ($i = 0; $i -lt 60 -and $pausedReplacementResumed -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($pausedReplacementResumed.Length -eq 0 -or $pausedReplacementResumed[$pausedReplacementResumed.Length - 1] -ne $frame[0])) { $pausedReplacementResumed += $frame }
    }
    if ($pausedReplacementResumed -notmatch 'MGM|GMG') { throw 'New HTML wallpaper did not resume after paused replacement.' }
    Write-Output ('HTML paused replacement check: transition=' + $pausedTransitionFrames + '; paused=' + $replacementFrame + '; resumed=' + $pausedReplacementResumed)
    $stableHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($stableHosts.Count -ne 1) { throw 'Expected one active HTML host before replacement.' }
    $stableHostId = [int]$stableHosts[0].ProcessId
    $beforeFailure = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    if ($beforeFailure.assignments.Count -ne 1) { throw 'Expected one saved HTML assignment before replacement.' }
    $stablePage = -join ($beforeFailure.assignments[0].media | ForEach-Object { [char]$_ })
    if (-not [WebPreviewProbe]::SetControlText($controlWindow, 102, $slowPage) -or
        -not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not request slow HTML replacement.' }
    $failedCandidate = $null
    for ($i = 0; $i -lt 80 -and $null -eq $failedCandidate; $i++) {
        Start-Sleep -Milliseconds 250
        $failedCandidate = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" |
            Where-Object { $_.ProcessId -ne $stableHostId -and $_.CommandLine.Contains($slowPage) }) | Select-Object -First 1
    }
    if ($null -eq $failedCandidate) { throw 'Slow replacement host did not start.' }
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 133) -or
        [WebPreviewProbe]::ControlText($controlWindow, 130) -notmatch '^Wait for the pending wallpaper') { throw 'Forgetting was not blocked during a pending start.' }
    $duringForget = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $duringForgetPage = if ($duringForget.assignments.Count -eq 1) { -join ($duringForget.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
    if ($duringForgetPage -ne $stablePage -or $null -eq (Get-Process -Id $failedCandidate.ProcessId -ErrorAction SilentlyContinue)) { throw 'Forgetting changed a pending start or its saved assignment.' }
    $candidateGeometry = $null
    for ($i = 0; $i -lt 60 -and $null -eq $candidateGeometry; $i++) {
        Start-Sleep -Milliseconds 250
        $candidateGeometry = [WebPreviewProbe]::DesktopGeometry([uint32]$failedCandidate.ProcessId)
    }
    if ($null -eq $candidateGeometry) { throw 'Slow replacement host window did not appear.' }
    $oldDuringLoad = ''
    for ($i = 0; $i -lt 36 -and $oldDuringLoad -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($oldDuringLoad.Length -eq 0 -or $oldDuringLoad[$oldDuringLoad.Length - 1] -ne $frame[0])) { $oldDuringLoad += $frame }
    }
    if ($oldDuringLoad -notmatch 'MGM|GMG') { throw 'Active HTML wallpaper was not visible while its replacement loaded.' }
    $loadingHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    $duringLoadSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $duringLoadPage = if ($duringLoadSettings.assignments.Count -eq 1) { -join ($duringLoadSettings.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
    if (@($loadingHosts | Where-Object { $_.ProcessId -eq $stableHostId }).Count -ne 1 -or
        @($loadingHosts | Where-Object { $_.ProcessId -eq $failedCandidate.ProcessId }).Count -ne 1 -or
        $duringLoadPage -ne $stablePage) { throw 'HTML replacement was not pending while the previous wallpaper was observed.' }
    $candidateProcess = Get-Process -Id $failedCandidate.ProcessId -ErrorAction Stop
    if ($candidateProcess.Path -ine $exe -or $candidateProcess.SessionId -ne $control.SessionId) { throw 'Replacement host could not be verified for isolated failure test.' }
    $candidateProcess.Kill()
    if (-not $candidateProcess.WaitForExit(10000)) { throw 'Failed replacement host did not exit.' }
    $candidateProcess.Dispose()
    for ($i = 0; $i -lt 80; $i++) {
        $afterFailure = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        if ($afterFailure.Count -eq 1 -and $afterFailure[0].ProcessId -eq $stableHostId) { break }
        Start-Sleep -Milliseconds 250
    }
    $afterFailureSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $afterFailurePage = if ($afterFailureSettings.assignments.Count -eq 1) { -join ($afterFailureSettings.assignments[0].media | ForEach-Object { [char]$_ }) } else { '' }
    if ($afterFailure.Count -ne 1 -or $afterFailure[0].ProcessId -ne $stableHostId -or $afterFailurePage -ne $stablePage) { throw 'Failed HTML replacement changed the active host or saved assignment.' }
    $afterFailureSequence = ''
    for ($i = 0; $i -lt 40 -and $afterFailureSequence -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        [void][WebPreviewProbe]::CloseExplorerAt(200, 125, $newShellId)
        $frame = Get-TestFrame (Get-TestPixel 200 125)
        if ($frame -and ($afterFailureSequence.Length -eq 0 -or $afterFailureSequence[$afterFailureSequence.Length - 1] -ne $frame[0])) { $afterFailureSequence += $frame }
    }
    if ($afterFailureSequence -notmatch 'MGM|GMG') { throw 'Previous HTML wallpaper did not remain visible after replacement failed.' }
    Write-Output ('HTML failed replacement check: previousVisible=' + $afterFailureSequence + '; assignmentPreserved=True')
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 105)) { throw 'Could not retry slow HTML replacement.' }
    $slowChild = $null
    for ($i = 0; $i -lt 100 -and $null -eq $slowChild; $i++) {
        Start-Sleep -Milliseconds 250
        $slowChild = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'" |
            Where-Object { $_.ProcessId -ne $stableHostId -and $_.CommandLine.Contains($slowPage) }) | Select-Object -First 1
    }
    if ($null -eq $slowChild) { throw 'Retried slow HTML host did not start.' }
    Start-Sleep -Seconds 22
    $slowChildStillRunning = $null -ne (Get-Process -Id $slowChild.ProcessId -ErrorAction SilentlyContinue)
    $slowSettingsPath = Join-Path $controlData 'RustLiveWallpaper/settings.json'
    $savedSlowPage = ''
    if ([IO.File]::Exists($slowSettingsPath)) {
        $slowSettings = Get-Content -Raw -LiteralPath $slowSettingsPath | ConvertFrom-Json
        if ($slowSettings.assignments.Count -eq 1) { $savedSlowPage = -join ($slowSettings.assignments[0].media | ForEach-Object { [char]$_ }) }
    }
    if (-not $slowChildStillRunning -or $savedSlowPage -ne $stablePage -or $null -eq (Get-Process -Id $stableHostId -ErrorAction SilentlyContinue)) { throw 'Slow HTML replacement did not retain the previous assignment while pending.' }
    for ($i = 0; $i -lt 200 -and $savedSlowPage -ne $slowPage; $i++) {
        Start-Sleep -Milliseconds 250
        if ([IO.File]::Exists($slowSettingsPath)) {
            $slowSettings = Get-Content -Raw -LiteralPath $slowSettingsPath | ConvertFrom-Json
            if ($slowSettings.assignments.Count -eq 1) { $savedSlowPage = -join ($slowSettings.assignments[0].media | ForEach-Object { [char]$_ }) }
        }
    }
    if ($savedSlowPage -ne $slowPage) { throw 'Slow HTML wallpaper did not report readiness.' }
    for ($i = 0; $i -lt 80 -and $null -ne (Get-Process -Id $stableHostId -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
    if ($null -ne (Get-Process -Id $stableHostId -ErrorAction SilentlyContinue)) { throw 'Previous HTML host remained after replacement became ready.' }
    Write-Output 'HTML slow startup check: pendingAfter22Seconds=True; ready=True'
    if (-not [WebPreviewProbe]::ClickControl($controlWindow, 108)) { throw 'Could not stop slow HTML wallpaper.' }
    for ($i = 0; $i -lt 80; $i++) {
        $remainingSlow = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
        if ($remainingSlow.Count -eq 0) { break }
        Start-Sleep -Milliseconds 250
    }
    if ($remainingSlow.Count -ne 0) { throw 'Slow HTML host remained after Stop all.' }
    Write-Output ('Control HTML check: preview=' + $previewSequence + '; animated=' + $sequence + '; paused=' + $controlPaused + '; resumed=' + $controlResumed + '; restored=' + $restored + '; rotated=True; restart=' + $restartSequence + '; profiles=' + $markers.Count)
} finally {
    if ($controlWindow -ne [IntPtr]::Zero -and [WebPreviewProbe]::Exists($controlWindow)) {
        Write-Output ('Control status at cleanup: ' + [WebPreviewProbe]::ControlText($controlWindow, 130))
    }
    if ($null -ne $control) {
        if (-not $control.HasExited) {
            $control.Kill()
            if (-not $control.WaitForExit(10000)) { Write-Warning 'Control process did not exit within 10 seconds after termination.' }
        }
        $control.Dispose()
    }
    [WebPreviewProbe]::RestoreTerminal($terminal)
}
