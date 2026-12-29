param([ValidateSet('corrupt', 'timeout', 'late')][string]$Fault = 'corrupt')
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}
$work = Join-Path $env:RUNNER_TEMP ('wallpaper-web-failure-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($work) | Out-Null
$package = (Resolve-Path -LiteralPath $env:WALLPAPER_PACKAGE_DIR).Path
Copy-Item -LiteralPath (Join-Path $package 'wallpaper-control.exe') -Destination $work
Copy-Item -LiteralPath (Join-Path $package 'WebView2Loader.dll') -Destination $work
Copy-Item -LiteralPath (Resolve-Path './target/release/web-experiment.exe').Path -Destination $work
$page = Join-Path $work 'scene.html'
[IO.File]::WriteAllText($page, '<!doctype html><style>html,body{margin:0;width:100%;height:100%;background:rgb(240,16,192)}body.green{background:rgb(16,224,80)}</style><script>setInterval(()=>document.body.classList.toggle("green"),500)</script><body></body>')
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WebFailureProbe {
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")] static extern IntPtr SendText(IntPtr window, uint msg, IntPtr w, string text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")] static extern IntPtr ReadText(IntPtr window, uint msg, IntPtr w, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW")] static extern IntPtr Send(IntPtr window, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint flags);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder name, int count);
    public static IntPtr Find(uint expected) { var w = FindWindowW("RustLiveWallpaperControl", null); uint pid; GetWindowThreadProcessId(w, out pid); return pid == expected ? w : IntPtr.Zero; }
    public static bool Set(IntPtr w, int id, string text) { var c=GetDlgItem(w,id); IntPtr r; return c != IntPtr.Zero && SendText(c,12,IntPtr.Zero,text,2,5000,out r) != IntPtr.Zero && r != IntPtr.Zero; }
    public static bool Click(IntPtr w, int id) { var c=GetDlgItem(w,id); IntPtr r; return c != IntPtr.Zero && Send(c,0xf5,IntPtr.Zero,IntPtr.Zero,2,5000,out r) != IntPtr.Zero; }
    public static string Text(IntPtr w, int id) { var c=GetDlgItem(w,id); var b=new StringBuilder(4096); IntPtr r; return c != IntPtr.Zero && ReadText(c,13,new IntPtr(b.Capacity),b,2,5000,out r) != IntPtr.Zero ? b.ToString() : ""; }
    public static void Hide(IntPtr w) { ShowWindow(w,0); }
    public static IntPtr HideTerminal(int x,int y) { var w=GetAncestor(WindowFromPoint(new Point{X=x,Y=y}),2); var n=new StringBuilder(256); GetClassNameW(w,n,n.Capacity); if(n.ToString()!="CASCADIA_HOSTING_WINDOW_CLASS" && n.ToString()!="ConsoleWindowClass") return IntPtr.Zero; ShowWindow(w,0); return w; }
    public static void Restore(IntPtr w) { if(w != IntPtr.Zero) ShowWindow(w,8); }
}
'@
function Get-Frame {
    $bitmap = [System.Drawing.Bitmap]::new(1,1)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen(200,125,0,0,[System.Drawing.Size]::new(1,1))
        $pixel = $bitmap.GetPixel(0,0)
        if ($pixel.R -gt 200 -and $pixel.G -lt 80 -and $pixel.B -gt 150) { return 'M' }
        if ($pixel.R -lt 80 -and $pixel.G -gt 180 -and $pixel.B -lt 120) { return 'G' }
        return ''
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
}
function Wait-Animation {
    $frames = ''
    for ($i=0; $i -lt 240 -and $frames -notmatch 'MGM|GMG'; $i++) {
        Start-Sleep -Milliseconds 250
        $frame = Get-Frame
        if ($frame -and ($frames.Length -eq 0 -or $frames[$frames.Length-1] -ne $frame[0])) { $frames += $frame }
    }
    return $frames
}
$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = Join-Path $work 'wallpaper-control.exe'
$start.UseShellExecute = $false
$start.Environment['LOCALAPPDATA'] = Join-Path $work 'data'
$start.Environment['WALLPAPER_TEST_BAD_SNAPSHOT'] = if ($Fault -eq 'timeout' -or $Fault -eq 'late') { $Fault } else { '1' }
$control = [System.Diagnostics.Process]::Start($start)
$window = [IntPtr]::Zero
$terminal = [IntPtr]::Zero
try {
    for ($i=0; $i -lt 120 -and $window -eq [IntPtr]::Zero; $i++) {
        if ($control.HasExited) { throw 'Control process exited before opening.' }
        Start-Sleep -Milliseconds 250
        $window = [WebFailureProbe]::Find([uint32]$control.Id)
    }
    if ($window -eq [IntPtr]::Zero) { throw 'Control window unavailable.' }
    for ($i=0; $i -lt 80 -and -not [WebFailureProbe]::Set($window,102,$page); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not [WebFailureProbe]::Set($window,102,$page)) { throw 'Could not set the HTML page.' }
    [WebFailureProbe]::Hide($window)
    $terminal = [WebFailureProbe]::HideTerminal(200,125)
    if (-not [WebFailureProbe]::Click($window,105)) { throw 'Could not start HTML wallpaper.' }
    $before = Wait-Animation
    if ($before -notmatch 'MGM|GMG') { throw "HTML wallpaper did not animate before fault injection; frames=$before; status=$([WebFailureProbe]::Text($window,130))" }
    $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($hosts.Count -ne 1) { throw 'Expected one running HTML host.' }
    $hostId = $hosts[0].ProcessId
    if (-not [WebFailureProbe]::Click($window,112)) { throw 'Could not request pause.' }
    $status = ''
    for ($i=0; $i -lt 120 -and $status -notmatch 'Could not pause web wallpaper'; $i++) {
        Start-Sleep -Milliseconds 250
        $status = [WebFailureProbe]::Text($window,130)
    }
    if ($status -notmatch 'Could not pause web wallpaper.*playback continues') { throw "Pause failure was not reported: $status" }
    if ($Fault -ne 'corrupt' -and $status -notmatch 'timed out') { throw "Expected a capture timeout: $status" }
    $after = Wait-Animation
    if ($after -notmatch 'MGM|GMG') { throw "HTML wallpaper did not continue animating after the failed pause; frames=$after; status=$([WebFailureProbe]::Text($window,130))" }
    $remaining = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($control.Id) AND Name='web-experiment.exe'")
    if ($remaining.Count -ne 1 -or $remaining[0].ProcessId -ne $hostId) { throw 'HTML host was replaced or stopped after the failed pause.' }
    if ($Fault -eq 'late') {
        Start-Sleep -Seconds 20
        if ((Wait-Animation) -notmatch 'MGM|GMG') { throw 'A late capture unexpectedly paused the wallpaper.' }
    }
    if (-not [WebFailureProbe]::Click($window,112)) { throw 'Could not resume after failed pause.' }
    if ((Wait-Animation) -notmatch 'MGM|GMG') { throw 'HTML wallpaper did not animate after resume.' }
    if ($Fault -eq 'timeout') {
        if (-not [WebFailureProbe]::Click($window,112)) { throw 'Could not request a second pause.' }
        $status = ''
        for ($i=0; $i -lt 80 -and $status -notmatch 'timed out'; $i++) {
            Start-Sleep -Milliseconds 250
            $status = [WebFailureProbe]::Text($window,130)
        }
        if ($status -notmatch 'timed out') { throw "Pending capture was not reported on the second pause: $status" }
        if ((Wait-Animation) -notmatch 'MGM|GMG') { throw 'Playback did not continue while the previous capture remained pending.' }
    }
    if ($Fault -eq 'late') {
        if (-not [WebFailureProbe]::Click($window,112)) { throw 'Could not retry pause after the late capture.' }
        Start-Sleep -Seconds 3
        $fixed = Get-Frame
        if (-not $fixed) { throw 'No frame was visible after retrying pause.' }
        for ($i=0; $i -lt 8; $i++) {
            Start-Sleep -Milliseconds 250
            if ((Get-Frame) -ne $fixed) { throw 'Wallpaper did not pause after the late capture was discarded.' }
        }
        if (-not [WebFailureProbe]::Click($window,112)) { throw 'Could not resume after retrying pause.' }
        if ((Wait-Animation) -notmatch 'MGM|GMG') { throw 'Wallpaper did not resume after the successful retry.' }
    }
    Write-Output "Injected snapshot $Fault failure: warning shown, original host retained, animation continued, resume accepted."
} finally {
    if (-not $control.HasExited) { $control.Kill(); [void]$control.WaitForExit(10000) }
    $control.Dispose()
    [WebFailureProbe]::Restore($terminal)
}
