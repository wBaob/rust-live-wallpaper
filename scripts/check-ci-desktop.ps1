$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}

$work = Join-Path $env:RUNNER_TEMP ('wallpaper-visual-' + [guid]::NewGuid().ToString('N'))
New-Item -Path $work -ItemType Directory -ErrorAction Stop | Out-Null
$archive = Join-Path $work 'mpv.zip'
$mpvDir = Join-Path $work 'mpv'
$fixture = Join-Path $work 'animation.gif'
$videoFixture = (Resolve-Path -LiteralPath './tests/fixtures/alternating-silent.mp4').Path
$videoFixture1080 = (Resolve-Path -LiteralPath './tests/fixtures/alternating-1080p-silent.mp4').Path
$audioFixture = Join-Path $work 'test-tone.wav'
$scalingFixture = Join-Path $work 'scaling.png'
$secondFixture = Join-Path $work 'animation-second.gif'
$videoProject = Join-Path $work 'animation.gif.rlwp'
$badProject = Join-Path $work 'bad-project.rlwp'
$exportParent = Join-Path $work 'project-exports'
$exportExtra = Join-Path $work 'export-extra.txt'
$exportSecret = Join-Path $work 'export-secret.txt'
$warningProjectFolder = Join-Path $work 'warning-project'
$warningProject = Join-Path $warningProjectFolder 'project.rlwp'
$cancelProjectFolder = Join-Path $work 'cancel-project'
$cancelProject = Join-Path $cancelProjectFolder 'project.rlwp'
[IO.Directory]::CreateDirectory($cancelProjectFolder) | Out-Null
[IO.File]::WriteAllText($cancelProject, '{"version":1,"title":"Cancel","source":"scene.gif"}')
[IO.Directory]::CreateDirectory($warningProjectFolder) | Out-Null
[IO.File]::WriteAllText($warningProject, '{"version":2,"title":"Warning","source":"scene.gif","assets":["missing.css"]}')
[IO.Directory]::CreateDirectory($exportParent) | Out-Null
[IO.File]::WriteAllText($exportExtra, 'explicit extra')
[IO.File]::WriteAllText($exportSecret, 'unselected private fixture')
[IO.File]::WriteAllText($badProject, '{"version":1,"title":"Broken","source":"missing.gif"}')
$unicodeFixture = Join-Path $work 'ДОЖДЬ.gif'
$unicodeCaseVariant = Join-Path $work 'дождь.gif'
$missingFixture = Join-Path $work 'animation-missing.gif'
$invalidFixture = Join-Path $work 'animation-invalid.gif'
$importFolder = Join-Path $work 'import-folder'
$cancelFolder = Join-Path $work 'cancel-folder'
$importNested = Join-Path $importFolder 'nested'
$importFirst = Join-Path $importFolder 'first.gif'
$importSecond = Join-Path $importFolder 'second.MP4'
$importIgnored = Join-Path $importFolder 'ignored.txt'
$importNestedFile = Join-Path $importNested 'nested.gif'
$pickerFolder = Join-Path $work 'picker-folder'
$pickerFile = Join-Path $pickerFolder 'picked.gif'
$mediaPickerFolder = Join-Path $work 'media-picker'
$mediaPickerWebp = Join-Path $mediaPickerFolder 'picker-webp.webp'
$mediaPickerBmp = Join-Path $mediaPickerFolder 'picker-bmp.bmp'
$mediaPickerM4v = Join-Path $mediaPickerFolder 'picker-m4v.m4v'
$mediaPickerIgnored = Join-Path $mediaPickerFolder 'picker-ignored.txt'
$stdoutPath = Join-Path $work 'host-out.txt'
$stderrPath = Join-Path $work 'host-error.txt'
$asset = 'https://github.com/mpv-player/mpv/releases/download/v0.42.0/mpv-v0.42.0-x86_64-pc-windows-msvc.zip'
$expectedHash = '8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef'

try {
    Invoke-WebRequest -Uri $asset -OutFile $archive -TimeoutSec 90
} catch {
    throw 'Pinned mpv release build was unavailable; playback checks did not run.'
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
[System.IO.File]::Copy($fixture, (Join-Path $warningProjectFolder 'scene.gif'))
[System.IO.File]::Copy($fixture, (Join-Path $cancelProjectFolder 'scene.gif'))
[System.IO.File]::Copy($fixture, $secondFixture)
[System.IO.File]::Copy($fixture, $unicodeFixture)
[System.IO.File]::Copy($fixture, $missingFixture)
[System.IO.File]::WriteAllBytes($invalidFixture, [byte[]]@())
# A synthetic test tone is used only with mpv's null audio output below.
$sampleRate = 16000
$samples = $sampleRate * 2
$writer = [System.IO.BinaryWriter]::new([System.IO.File]::Create($audioFixture))
try {
    $writer.Write([System.Text.Encoding]::ASCII.GetBytes('RIFF'))
    $writer.Write([int](36 + $samples * 2))
    $writer.Write([System.Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
    $writer.Write([int]16)
    $writer.Write([int16]1)
    $writer.Write([int16]1)
    $writer.Write([int]$sampleRate)
    $writer.Write([int]($sampleRate * 2))
    $writer.Write([int16]2)
    $writer.Write([int16]16)
    $writer.Write([System.Text.Encoding]::ASCII.GetBytes('data'))
    $writer.Write([int]($samples * 2))
    for ($i = 0; $i -lt $samples; $i++) {
        $writer.Write([int16](4000 * [Math]::Sin(2 * [Math]::PI * 440 * $i / $sampleRate)))
    }
} finally { $writer.Dispose() }
[System.IO.Directory]::CreateDirectory($importNested) | Out-Null
[System.IO.Directory]::CreateDirectory($cancelFolder) | Out-Null
for ($i = 0; $i -lt 400; $i++) { [System.IO.File]::WriteAllBytes((Join-Path $cancelFolder ('fixture-' + $i + '.gif')), [byte[]]@()) }
[System.IO.File]::Copy($fixture, $importFirst)
[System.IO.File]::Copy($fixture, $importSecond)
[System.IO.File]::WriteAllText($importIgnored, 'not media')
[System.IO.File]::Copy($fixture, $importNestedFile)
[System.IO.Directory]::CreateDirectory($pickerFolder) | Out-Null
[System.IO.File]::Copy($fixture, $pickerFile)
[System.IO.Directory]::CreateDirectory($mediaPickerFolder) | Out-Null
foreach ($path in @($mediaPickerWebp, $mediaPickerBmp, $mediaPickerM4v, $mediaPickerIgnored)) {
    [System.IO.File]::WriteAllBytes($path, [byte[]]@())
}
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
$scalingImage = [System.Drawing.Bitmap]::new(400, 100)
$scalingGraphics = [System.Drawing.Graphics]::FromImage($scalingImage)
try {
    $scalingGraphics.Clear([System.Drawing.Color]::FromArgb(20, 230, 20))
    $redBrush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(230, 20, 20))
    $blueBrush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(20, 20, 230))
    try {
        $scalingGraphics.FillRectangle($redBrush, 0, 0, 145, 100)
        $scalingGraphics.FillRectangle($blueBrush, 255, 0, 145, 100)
        $scalingImage.Save($scalingFixture, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $redBrush.Dispose(); $blueBrush.Dispose() }
} finally { $scalingGraphics.Dispose(); $scalingImage.Dispose() }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WallpaperWindowProbe {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct PowerStatus {
        public byte ACLineStatus, BatteryFlag, BatteryLifePercent, SystemStatusFlag;
        public uint BatteryLifeTime, BatteryFullLifeTime;
    }
    [StructLayout(LayoutKind.Sequential)] public struct NotifyIconIdentifier {
        public uint Size; public IntPtr Window; public uint Id; public Guid Guid;
    }
    [StructLayout(LayoutKind.Sequential)] public struct GuiThreadInfo {
        public uint Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public Rect CaretRect;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint exStyle, string cls, string name, uint style, int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
    [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiThreadInfo info);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] static extern int GetScrollPos(IntPtr hwnd, int bar);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr hwnd);
    delegate bool EnumChildProc(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumChildProc callback, IntPtr data);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr ChildWindowFromPointEx(IntPtr parent, Point point, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint command);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll", EntryPoint="GetWindowLongW")] static extern int GetWindowLongW(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr hwnd, uint msg, UIntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint msg, UIntPtr wParam, IntPtr lParam);
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref NotifyIconIdentifier identifier, out Rect rect);
    [DllImport("kernel32.dll")] static extern bool GetSystemPowerStatus(out PowerStatus status);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] static extern IntPtr SendText(IntPtr hwnd, uint msg, UIntPtr wParam, string text);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] static extern IntPtr ReadText(IntPtr hwnd, uint msg, UIntPtr wParam, StringBuilder text);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder name, int size);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hwnd, StringBuilder text, int size);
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
        string cls = ClassName(root);
        if (cls != "CASCADIA_HOSTING_WINDOW_CLASS" && cls != "ConsoleWindowClass") return IntPtr.Zero;
        ShowWindow(root, 0);
        return root;
    }
    public static void RestoreTerminal(IntPtr hwnd) { if (hwnd != IntPtr.Zero) ShowWindow(hwnd, 8); }
    public static IntPtr CreateLegacyHost() {
        uint shellPid; GetWindowThreadProcessId(GetShellWindow(), out shellPid);
        if (shellPid == 0) return IntPtr.Zero;
        IntPtr previous = IntPtr.Zero;
        for (int i=0; i<256; i++) {
            IntPtr iconParent = FindWindowExW(IntPtr.Zero, previous, "WorkerW", null);
            if (iconParent == IntPtr.Zero || iconParent == previous) break;
            IntPtr icons = FindWindowExW(iconParent, IntPtr.Zero, "SHELLDLL_DefView", null);
            uint iconPid; GetWindowThreadProcessId(iconParent, out iconPid);
            if (icons != IntPtr.Zero && iconPid == shellPid && IsWindowVisible(iconParent)) {
                IntPtr background = FindWindowExW(IntPtr.Zero, iconParent, "WorkerW", null);
                uint backgroundPid; GetWindowThreadProcessId(background, out backgroundPid);
                Rect bounds;
                if (background == IntPtr.Zero || backgroundPid != shellPid || !IsWindowVisible(background) ||
                    !GetWindowRect(background, out bounds) || bounds.Right-bounds.Left < 400 || bounds.Bottom-bounds.Top < 250) return IntPtr.Zero;
                IntPtr host = CreateWindowExW(0x20, "STATIC", null, 0x48000004, 0, 0, 400, 250, background, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
                if (host != IntPtr.Zero && !SetWindowPos(host, IntPtr.Zero, 0, 0, 400, 250, 0x0050)) { DestroyWindow(host); return IntPtr.Zero; }
                return host;
            }
            previous = iconParent;
        }
        return IntPtr.Zero;
    }
    public static void DestroyLegacyHost(IntPtr hwnd) { if (hwnd != IntPtr.Zero) DestroyWindow(hwnd); }
    public static IntPtr ControlWindow() { return FindWindowW("RustLiveWallpaperControl", null); }
    public static IntPtr PreviewWindow() { return FindWindowW(null, "Rust Live Wallpaper Preview"); }
    public static int[] ClientCenter(IntPtr hwnd) {
        Rect client; var point = new Point();
        if (!GetClientRect(hwnd, out client)) return null;
        point.X = client.Right / 2; point.Y = client.Bottom / 2;
        if (!ClientToScreen(hwnd, ref point)) return null;
        return new int[] { point.X, point.Y };
    }
    public static int[] ClientBounds(IntPtr hwnd) {
        Rect client; var point = new Point();
        if (!GetClientRect(hwnd, out client) || !ClientToScreen(hwnd, ref point)) return null;
        return new int[] { point.X, point.Y, client.Right, client.Bottom };
    }
    public static uint WindowProcessId(IntPtr hwnd) { uint pid; GetWindowThreadProcessId(hwnd, out pid); return pid; }
    public static bool TrayRegistered(IntPtr hwnd) {
        var id = new NotifyIconIdentifier { Size = (uint)Marshal.SizeOf(typeof(NotifyIconIdentifier)), Window = hwnd, Id = 1 };
        Rect rect; return Shell_NotifyIconGetRect(ref id, out rect) == 0;
    }
    public static bool CloseControl(IntPtr hwnd) { return PostMessageW(hwnd, 0x0010, UIntPtr.Zero, IntPtr.Zero); }
    public static bool OpenFromTrayCallback(IntPtr hwnd) { return PostMessageW(hwnd, 0x8000 + 10, new UIntPtr(1), new IntPtr(0x0202)); }
    public static bool ControlVisible(IntPtr hwnd) { return IsWindowVisible(hwnd); }
    public static bool IsMaximized(IntPtr hwnd) { return IsZoomed(hwnd); }
    public static int ACStatus() { PowerStatus status; return GetSystemPowerStatus(out status) ? status.ACLineStatus : -1; }
    public static bool Activate(IntPtr hwnd) { return SetForegroundWindow(hwnd); }
    public static bool ActivateWithForegroundInput(IntPtr hwnd) {
        if (SetForegroundWindow(hwnd) && GetForegroundWindow() == hwnd) return true;
        IntPtr foreground = GetForegroundWindow();
        uint pid; uint foregroundThread = GetWindowThreadProcessId(foreground, out pid);
        uint current = GetCurrentThreadId();
        if (foregroundThread != 0 && foregroundThread != current && AttachThreadInput(current, foregroundThread, true)) {
            try { SetForegroundWindow(hwnd); } finally { AttachThreadInput(current, foregroundThread, false); }
            if (GetForegroundWindow() == hwnd) return true;
        }
        // This helper runs only on the disposable CI desktop. An Alt key event
        // releases the foreground lock when a preview has just closed.
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        for (int i = 0; i < 5; i++) {
            SetForegroundWindow(hwnd);
            if (GetForegroundWindow() == hwnd) return true;
            System.Threading.Thread.Sleep(100);
        }
        return false;
    }
    public static bool IsForeground(IntPtr hwnd) { return hwnd != IntPtr.Zero && GetForegroundWindow() == hwnd; }
    public static uint ShellProcessId() {
        uint pid; IntPtr hwnd = GetShellWindow();
        if (hwnd == IntPtr.Zero) return 0;
        GetWindowThreadProcessId(hwnd, out pid); return pid;
    }
    public static bool SetControlText(IntPtr hwnd, int id, string text) {
        IntPtr item = GetDlgItem(hwnd, id); return item != IntPtr.Zero && SendText(item, 0x000c, UIntPtr.Zero, text) != IntPtr.Zero;
    }
    public static bool ClickControl(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id); if (item == IntPtr.Zero) return false;
        SendMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero); return true;
    }
    public static bool StartAndCancelImport(IntPtr hwnd) {
        IntPtr item = GetDlgItem(hwnd, 124); if (item == IntPtr.Zero) return false;
        SendMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
        var text = new StringBuilder(128);
        ReadText(item, 0x000d, new UIntPtr((uint)text.Capacity), text);
        if (text.ToString() != "Cancel import") return false;
        SendMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
        return true;
    }
    public static bool StartAndCancelProjectPreview(IntPtr hwnd) {
        IntPtr item = GetDlgItem(hwnd, 146); if (item == IntPtr.Zero) return false;
        SendMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
        var text = new StringBuilder(128);
        ReadText(item, 0x000d, new UIntPtr((uint)text.Capacity), text);
        if (text.ToString() != "Cancel preview") return false;
        SendMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
        return true;
    }
    public static bool ControlEnabled(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id); return item != IntPtr.Zero && IsWindowEnabled(item);
    }
    public static bool PostControlClick(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id); return item != IntPtr.Zero && PostMessageW(item, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
    }
    public static IntPtr OwnedDialog(IntPtr owner) {
        uint ownerPid; GetWindowThreadProcessId(owner, out ownerPid); IntPtr previous = IntPtr.Zero;
        for (int i=0; i<256; i++) {
            IntPtr window = FindWindowExW(IntPtr.Zero, previous, "#32770", null);
            if (window == IntPtr.Zero || window == previous) break;
            uint pid; GetWindowThreadProcessId(window, out pid);
            if (pid == ownerPid && GetWindow(window, 4) == owner && IsWindowVisible(window)) return window;
            previous = window;
        }
        return IntPtr.Zero;
    }
    public static bool CloseDialog(IntPtr hwnd) { return PostMessageW(hwnd, 0x0010, UIntPtr.Zero, IntPtr.Zero); }
    public static bool WindowExists(IntPtr hwnd) { return hwnd != IntPtr.Zero && IsWindow(hwnd); }
    public static bool ChoosePickerPath(IntPtr dialog, string path) {
        IntPtr edit = IntPtr.Zero, accept = IntPtr.Zero;
        for (int attempt = 0; attempt < 40 && IsWindow(dialog); attempt++) {
            edit = IntPtr.Zero;
            EnumChildWindows(dialog, (item, unused) => {
                if (ClassName(item) == "Edit" && IsWindowVisible(item) && IsWindowEnabled(item)) { edit = item; return false; }
                return true;
            }, IntPtr.Zero);
            accept = GetDlgItem(dialog, 1);
            if (edit != IntPtr.Zero && accept != IntPtr.Zero &&
                SendText(edit, 0x000c, UIntPtr.Zero, path) != IntPtr.Zero &&
                PostMessageW(accept, 0x00f5, UIntPtr.Zero, IntPtr.Zero)) return true;
            System.Threading.Thread.Sleep(50);
        }
        Console.WriteLine("Folder picker unavailable: window=" + IsWindow(dialog) + "; edit=" + (edit != IntPtr.Zero) + "; accept=" + (accept != IntPtr.Zero));
        return false;
    }
    public static bool ChooseFilePickerPath(IntPtr dialog, string path) {
        IntPtr edit = IntPtr.Zero;
        EnumChildWindows(dialog, (item, unused) => {
            if (GetDlgCtrlID(item) == 0x480 && ClassName(item) == "Edit" && IsWindowEnabled(item)) { edit = item; return false; }
            return true;
        }, IntPtr.Zero);
        if (edit == IntPtr.Zero) {
            EnumChildWindows(dialog, (item, unused) => {
                if (ClassName(item) == "Edit" && IsWindowVisible(item) && IsWindowEnabled(item)) { edit = item; return false; }
                return true;
            }, IntPtr.Zero);
        }
        IntPtr accept = GetDlgItem(dialog, 1);
        if (edit == IntPtr.Zero || accept == IntPtr.Zero || SendText(edit, 0x000c, UIntPtr.Zero, path) == IntPtr.Zero) return false;
        return PostMessageW(accept, 0x00f5, UIntPtr.Zero, IntPtr.Zero);
    }
    public static bool HideControl(IntPtr hwnd) { return ShowWindow(hwnd, 0); }
    public static bool ShowAndActivate(IntPtr hwnd) { ShowWindow(hwnd, 5); return ActivateWithForegroundInput(hwnd); }
    public static bool IsChecked(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id); return item != IntPtr.Zero && SendMessageW(item, 0x00f0, UIntPtr.Zero, IntPtr.Zero) == new IntPtr(1);
    }
    public static string ControlText(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id); var value = new StringBuilder(32768);
        if (item == IntPtr.Zero) return "";
        ReadText(item, 0x000d, new UIntPtr((uint)value.Capacity), value); return value.ToString();
    }
    public static int MonitorCount(IntPtr hwnd) {
        IntPtr item = GetDlgItem(hwnd, 107); return item == IntPtr.Zero ? 0 : SendMessageW(item, 0x0146, UIntPtr.Zero, IntPtr.Zero).ToInt32();
    }
    public static bool SelectFit(IntPtr hwnd, uint index) {
        IntPtr item = GetDlgItem(hwnd, 111);
        return item != IntPtr.Zero && SendMessageW(item, 0x014e, new UIntPtr(index), IntPtr.Zero).ToInt64() >= 0;
    }
    public static bool SelectCombo(IntPtr hwnd, int id, uint index) {
        IntPtr item = GetDlgItem(hwnd, id);
        return item != IntPtr.Zero && SendMessageW(item, 0x014e, new UIntPtr(index), IntPtr.Zero).ToInt64() >= 0;
    }
    public static int ComboIndex(IntPtr hwnd, int id) {
        IntPtr item = GetDlgItem(hwnd, id);
        return item == IntPtr.Zero ? -1 : SendMessageW(item, 0x0147, UIntPtr.Zero, IntPtr.Zero).ToInt32();
    }
    public static bool SelectMonitor(IntPtr hwnd, uint index) {
        IntPtr item = GetDlgItem(hwnd, 107); if (item == IntPtr.Zero) return false;
        if (SendMessageW(item, 0x014e, new UIntPtr(index), IntPtr.Zero).ToInt64() < 0) return false;
        SendMessageW(hwnd, 0x0111, new UIntPtr((1u << 16) | 107u), item); return true;
    }
    public static bool SelectLibraryItem(IntPtr hwnd, uint index) {
        IntPtr item = GetDlgItem(hwnd, 115);
        return item != IntPtr.Zero && SendMessageW(item, 0x014e, new UIntPtr(index), IntPtr.Zero).ToInt64() >= 0;
    }
    public static int LibrarySelectionIndex(IntPtr hwnd) {
        IntPtr item = GetDlgItem(hwnd, 115);
        return item == IntPtr.Zero ? -1 : SendMessageW(item, 0x0147, UIntPtr.Zero, IntPtr.Zero).ToInt32();
    }
    public static bool SelectLibraryAndNotify(IntPtr hwnd, uint index) {
        IntPtr item = GetDlgItem(hwnd, 115);
        if (item == IntPtr.Zero || SendMessageW(item, 0x014e, new UIntPtr(index), IntPtr.Zero).ToInt64() < 0) return false;
        SendMessageW(hwnd, 0x0111, new UIntPtr((1u << 16) | 115u), item); return true;
    }
    public static bool NavigationButtonsDoNotOverlap(IntPtr hwnd) {
        Rect restore, previous, next;
        return GetWindowRect(GetDlgItem(hwnd, 113), out restore) &&
            GetWindowRect(GetDlgItem(hwnd, 129), out previous) &&
            GetWindowRect(GetDlgItem(hwnd, 121), out next) &&
            restore.Right <= previous.Left && previous.Right <= next.Left &&
            previous.Left < previous.Right && next.Left < next.Right &&
            previous.Top == next.Top && previous.Bottom == next.Bottom;
    }
    public static string LibraryLabel(IntPtr hwnd, uint index) {
        IntPtr item = GetDlgItem(hwnd, 115);
        if (item == IntPtr.Zero) return "";
        long length = SendMessageW(item, 0x0149, new UIntPtr(index), IntPtr.Zero).ToInt64();
        if (length < 0 || length > 65535) return "";
        var value = new StringBuilder((int)length + 1);
        return ReadText(item, 0x0148, new UIntPtr(index), value).ToInt64() < 0 ? "" : value.ToString();
    }
    public static string CheckScrolling(IntPtr hwnd) {
        Rect original; if (!GetWindowRect(hwnd, out original)) return "window unavailable";
        if (!SetWindowPos(hwnd, IntPtr.Zero, 0, 0, 500, 400, 0x0016)) return "resize failed";
        try {
            bool top = true, bottom = true, statusPinned = true;
            Rect initialStatus;
            if (!GetWindowRect(GetDlgItem(hwnd, 130), out initialStatus)) return "status unavailable";
            string before = ControlGeometry(hwnd, 101), afterBottom = "", afterTop = "";
            for (int i=0; i<3; i++) {
                SendMessageW(hwnd, 0x0115, new UIntPtr(7), IntPtr.Zero);
                SendMessageW(hwnd, 0x0114, new UIntPtr(7), IntPtr.Zero);
                bottom = IsControlInside(hwnd, 155) && IsAboveStatus(hwnd, 155) && bottom;
                statusPinned = StatusPinned(hwnd, initialStatus) && statusPinned;
                SendMessageW(hwnd, 0x0114, new UIntPtr(6), IntPtr.Zero);
                bottom = IsControlInside(hwnd, 154) && IsAboveStatus(hwnd, 154) && bottom;
                bottom = IsControlInside(hwnd, 156) && IsAboveStatus(hwnd, 156) && bottom;
                bottom = IsControlInside(hwnd, 157) && IsAboveStatus(hwnd, 157) && bottom;
                bottom = IsControlInside(hwnd, 158) && IsAboveStatus(hwnd, 158) && bottom;
                statusPinned = StatusPinned(hwnd, initialStatus) && statusPinned;
                if (i == 0) afterBottom = ControlGeometry(hwnd, 101);
                SendMessageW(hwnd, 0x0115, new UIntPtr(6), IntPtr.Zero);
                SendMessageW(hwnd, 0x0114, new UIntPtr(6), IntPtr.Zero);
                top = IsControlInside(hwnd, 101) && IsAboveStatus(hwnd, 101) && top;
                statusPinned = StatusPinned(hwnd, initialStatus) && statusPinned;
                if (i == 0) afterTop = ControlGeometry(hwnd, 101);
            }
            return "top=" + top + "; bottom=" + bottom + "; statusPinned=" + statusPinned + "; before=" + before + "; afterBottom=" + afterBottom + "; afterTop=" + afterTop;
        } finally {
            SetWindowPos(hwnd, IntPtr.Zero, 0, 0, original.Right-original.Left, original.Bottom-original.Top, 0x0016);
        }
    }
    public static string CheckKeyboardScroll(IntPtr hwnd) {
        Rect original; if (!GetWindowRect(hwnd, out original)) return "inconclusive: no window";
        if (!SetWindowPos(hwnd, IntPtr.Zero, 0, 0, 500, 400, 0x0016)) return "inconclusive: resize failed";
        try {
            SendMessageW(hwnd, 0x0115, new UIntPtr(6), IntPtr.Zero);
            SendMessageW(hwnd, 0x0114, new UIntPtr(6), IntPtr.Zero);
            IntPtr from = GetDlgItem(hwnd, 119), to = GetDlgItem(hwnd, 120);
            uint pid; uint thread = GetWindowThreadProcessId(hwnd, out pid);
            uint current = GetCurrentThreadId();
            if (from == IntPtr.Zero || to == IntPtr.Zero || thread == 0 || !SetForegroundWindow(hwnd)) return "inconclusive: activation failed";
            if (!AttachThreadInput(current, thread, true)) return "inconclusive: input attach failed";
            try { SetFocus(from); } finally { AttachThreadInput(current, thread, false); }
            var info = new GuiThreadInfo { Size = (uint)Marshal.SizeOf(typeof(GuiThreadInfo)) };
            if (!GetGUIThreadInfo(thread, ref info) || info.Focus != from) return "inconclusive: focus unavailable";
            if (!PostMessageW(from, 0x0100, new UIntPtr(9), new IntPtr(1))) return "inconclusive: key post failed";
            System.Threading.Thread.Sleep(750);
            info = new GuiThreadInfo { Size = (uint)Marshal.SizeOf(typeof(GuiThreadInfo)) };
            bool focused = GetGUIThreadInfo(thread, ref info) && info.Focus == to;
            bool visible = IsControlInside(hwnd, 120) && IsAboveStatus(hwnd, 120);
            return "focused=" + focused + "; visible=" + visible;
        } finally {
            SendMessageW(hwnd, 0x0115, new UIntPtr(6), IntPtr.Zero);
            SendMessageW(hwnd, 0x0114, new UIntPtr(6), IntPtr.Zero);
            SetWindowPos(hwnd, IntPtr.Zero, 0, 0, original.Right-original.Left, original.Bottom-original.Top, 0x0016);
        }
    }
    static string ControlGeometry(IntPtr parent, int id) {
        Rect client, item; Point origin = new Point(); IntPtr hwnd = GetDlgItem(parent, id);
        if (hwnd == IntPtr.Zero || !GetWindowRect(hwnd, out item) || !GetClientRect(parent, out client) || !ClientToScreen(parent, ref origin)) return "unavailable";
        return String.Format("item={0},{1},{2},{3} client={4},{5} scroll={6},{7}", item.Left-origin.X, item.Top-origin.Y, item.Right-origin.X, item.Bottom-origin.Y, client.Right, client.Bottom, GetScrollPos(parent, 0), GetScrollPos(parent, 1));
    }
    static bool IsControlInside(IntPtr parent, int id) {
        Rect client, item; IntPtr hwnd = GetDlgItem(parent, id);
        Point origin = new Point();
        if (hwnd == IntPtr.Zero || !GetWindowRect(hwnd, out item) || !GetClientRect(parent, out client) || !ClientToScreen(parent, ref origin)) return false;
        return item.Left >= origin.X && item.Top >= origin.Y && item.Right <= origin.X + client.Right && item.Bottom <= origin.Y + client.Bottom;
    }
    static bool IsAboveStatus(IntPtr parent, int id) {
        Rect item, status;
        return GetWindowRect(GetDlgItem(parent, id), out item) && GetWindowRect(GetDlgItem(parent, 130), out status) && item.Bottom <= status.Top;
    }
    static bool StatusPinned(IntPtr parent, Rect initial) {
        var item = GetDlgItem(parent, 130); Rect current; Point origin = new Point();
        if (!GetWindowRect(item, out current) || !ClientToScreen(parent, ref origin) || !IsControlInside(parent, 130)) return false;
        var point = new Point { X=(current.Left + current.Right)/2-origin.X, Y=(current.Top + current.Bottom)/2-origin.Y };
        return current.Left == initial.Left && current.Top == initial.Top && current.Right == initial.Right && current.Bottom == initial.Bottom &&
            ChildWindowFromPointEx(parent, point, 1) == item;
    }
    public static bool CloseShellFolderAt(int x, int y, uint shellPid) {
        IntPtr root = GetAncestor(WindowFromPoint(new Point { X=x, Y=y }), 2);
        uint pid; GetWindowThreadProcessId(root, out pid);
        return ClassName(root) == "CabinetWClass" && pid == shellPid && PostMessageW(root, 0x0010, UIntPtr.Zero, IntPtr.Zero);
    }
    public static string ControlStatus(IntPtr hwnd) { return ControlText(hwnd, 130); }
    public static string CheckStatusArea(IntPtr hwnd) {
        IntPtr item = GetDlgItem(hwnd, 130);
        if (item == IntPtr.Zero || ClassName(item) != "Edit") return "missing";
        string original = ControlText(hwnd, 130);
        var builder = new StringBuilder();
        for (int i = 0; i < 12; i++) { if (i > 0) builder.Append("\r\n"); builder.Append("Diagnostic line ").Append(i); }
        string sample = builder.ToString();
        try {
            if (SendText(item, 0x000c, UIntPtr.Zero, sample) == IntPtr.Zero) return "set-failed";
            int style = GetWindowLongW(item, -16);
            bool readOnly = (style & 0x0800) != 0 && (style & 0x00010000) != 0;
            SendMessageW(item, 0x00b1, UIntPtr.Zero, new IntPtr(6));
            bool selectable = SendMessageW(item, 0x00b0, UIntPtr.Zero, IntPtr.Zero).ToInt64() != 0;
            SendMessageW(item, 0x0102, new UIntPtr((uint)'X'), IntPtr.Zero);
            bool unchanged = ControlText(hwnd, 130) == sample;
            long lines = SendMessageW(item, 0x00ba, UIntPtr.Zero, IntPtr.Zero).ToInt64();
            SendMessageW(item, 0x00b6, UIntPtr.Zero, new IntPtr(20));
            bool scrollable = lines >= 12 && SendMessageW(item, 0x00ce, UIntPtr.Zero, IntPtr.Zero).ToInt64() > 0;
            return "readOnly=" + readOnly + "; selectable=" + selectable + "; unchanged=" + unchanged + "; scrollable=" + scrollable;
        } finally { SendText(item, 0x000c, UIntPtr.Zero, original); }
    }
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
    private static string DescribeUnder(IntPtr parent, uint hostPid) {
        if (parent == IntPtr.Zero) return null;
        IntPtr previous = IntPtr.Zero;
        for (int i=0; i<256; i++) {
            IntPtr window = FindWindowExW(parent, previous, null, null);
            if (window == IntPtr.Zero || window == previous) break;
            uint pid; GetWindowThreadProcessId(window, out pid);
            if (pid == hostPid) {
                Rect host, childRect = new Rect(); bool hostRect = GetWindowRect(window, out host);
                IntPtr child = FindWindowExW(window, IntPtr.Zero, null, null);
                bool childValid = child != IntPtr.Zero && GetWindowRect(child, out childRect);
                if (!childValid) childRect = new Rect();
                return String.Format("parent={16} hostRect={0}:{1},{2},{3},{4} hostVisible={5} childFound={6} childRect={7}:{8},{9},{10},{11} childVisible={12} childClass={13} previous={14} next={15}", hostRect, host.Left, host.Top, host.Right, host.Bottom, IsWindowVisible(window), child != IntPtr.Zero, childValid, childRect.Left, childRect.Top, childRect.Right, childRect.Bottom, child != IntPtr.Zero && IsWindowVisible(child), ClassName(child), ClassName(GetWindow(window, 3)), ClassName(GetWindow(window, 2)), ClassName(parent));
            }
            previous = window;
        }
        return null;
    }
    public static string Describe(uint hostPid) {
        string found = DescribeUnder(FindWindowW("Progman", null), hostPid);
        if (found != null) return found;
        uint shellPid = ShellProcessId();
        IntPtr previous = IntPtr.Zero;
        for (int i=0; i<256; i++) {
            IntPtr worker = FindWindowExW(IntPtr.Zero, previous, "WorkerW", null);
            if (worker == IntPtr.Zero || worker == previous) break;
            uint pid; GetWindowThreadProcessId(worker, out pid);
            if (shellPid != 0 && pid == shellPid) {
                found = DescribeUnder(worker, hostPid);
                if (found != null) return found;
            }
            previous = worker;
        }
        return "Host window not found under a shell desktop layer.";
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

function Get-ScalingPattern {
    $bitmap = [System.Drawing.Bitmap]::new(400, 250)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen(0, 0, 0, 0, $bitmap.Size)
        $pattern = ''
        $details = @()
        foreach ($startY in @(20, 105)) {
            foreach ($startX in @(110, 185, 260)) {
                $counts = @{ K=0; R=0; G=0; B=0 }
                $width = 30
                for ($y = $startY; $y -lt ($startY + 40); $y += 5) {
                    for ($x = $startX; $x -lt ($startX + $width); $x += 5) {
                        $p = $bitmap.GetPixel($x, $y)
                        if ($p.R -lt 45 -and $p.G -lt 45 -and $p.B -lt 45) { $counts.K++ }
                        elseif ($p.R -gt 175 -and $p.G -lt 80 -and $p.B -lt 80) { $counts.R++ }
                        elseif ($p.G -gt 175 -and $p.R -lt 80 -and $p.B -lt 80) { $counts.G++ }
                        elseif ($p.B -gt 175 -and $p.R -lt 80 -and $p.G -lt 80) { $counts.B++ }
                    }
                }
                $dominant = $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
                $minimum = 30
                $pattern += if ($dominant.Value -ge $minimum) { $dominant.Key } else { '?' }
                $details += ('{0},{1}:K{2}/R{3}/G{4}/B{5}' -f $startX, $startY, $counts.K, $counts.R, $counts.G, $counts.B)
            }
        }
        return @{ Pattern=$pattern; Detail=($details -join ' ') }
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
}

function Get-PreviewScalePattern([int[]]$bounds) {
    if ($null -eq $bounds -or $bounds.Count -ne 4 -or $bounds[2] -le 0 -or $bounds[3] -le 0) { return '??????' }
    $bitmap = [System.Drawing.Bitmap]::new(1, 1)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $pattern = ''
        foreach ($y in @(0.1, 0.5)) {
            foreach ($x in @(0.2, 0.5, 0.8)) {
                $sx = $bounds[0] + [int]($bounds[2] * $x)
                $sy = $bounds[1] + [int]($bounds[3] * $y)
                $graphics.CopyFromScreen($sx, $sy, 0, 0, [System.Drawing.Size]::new(1, 1))
                $p = $bitmap.GetPixel(0, 0)
                $pattern += if ($p.R -lt 60 -and $p.G -lt 60 -and $p.B -lt 60) { 'K' }
                    elseif ($p.R -gt 150 -and $p.G -lt 100 -and $p.B -lt 100) { 'R' }
                    elseif ($p.G -gt 150 -and $p.R -lt 100 -and $p.B -lt 100) { 'G' }
                    elseif ($p.B -gt 150 -and $p.R -lt 100 -and $p.G -lt 100) { 'B' }
                    else { '?' }
            }
        }
        return $pattern
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
}

function Get-PlaybackSample([int]$controlPid) {
    try {
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$controlPid AND Name='video-experiment.exe'")
        if ($hosts.Count -ne 1) { return $null }
        $players = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($hosts[0].ProcessId) AND Name='mpv.exe'")
        if ($players.Count -ne 1) { return $null }
        $hostProcess = Get-Process -Id $hosts[0].ProcessId -ErrorAction Stop
        $playerProcess = Get-Process -Id $players[0].ProcessId -ErrorAction Stop
        return @{
            Time = [DateTime]::UtcNow
            HostId = $hostProcess.Id
            PlayerId = $playerProcess.Id
            HostCpu = $hostProcess.CPU
            PlayerCpu = $playerProcess.CPU
            HostWorkingSet = $hostProcess.WorkingSet64
            PlayerWorkingSet = $playerProcess.WorkingSet64
        }
    } catch { return $null }
}

function Write-PlaybackSample($label, $start, $end) {
    if ($null -eq $start -or $null -eq $end -or $start.HostId -ne $end.HostId -or $start.PlayerId -ne $end.PlayerId) {
        Write-Output ("Playback resource sample (${label}): unavailable")
        return
    }
    $seconds = ($end.Time - $start.Time).TotalSeconds
    if ($seconds -le 0) { return }
    $hostCpu = 100 * ($end.HostCpu - $start.HostCpu) / $seconds
    $playerCpu = 100 * ($end.PlayerCpu - $start.PlayerCpu) / $seconds
    Write-Output ('Playback resource sample ({0}): duration={1:F2}s; hostCPU={2:F2}%; mpvCPU={3:F2}% of one logical CPU; hostWorkingSet={4:F1} MiB; mpvWorkingSet={5:F1} MiB' -f $label, $seconds, $hostCpu, $playerCpu, ($end.HostWorkingSet / 1MB), ($end.PlayerWorkingSet / 1MB))
}

$dropLocalAppData = $env:LOCALAPPDATA
$dropFlag = $env:RUST_WALLPAPER_CI_DROP_TEST
try {
    $env:LOCALAPPDATA = Join-Path $work 'drop-test-settings'
    $env:RUST_WALLPAPER_CI_DROP_TEST = '1'
    & cargo test --locked --bin wallpaper-control ui::drop_tests::drop_message_selects_one_path_without_changing_library -- --exact --nocapture 2>&1 | Tee-Object -Variable dropOutput
    if ($LASTEXITCODE -ne 0 -or -not ($dropOutput -match 'Drop message check: unicodePath=true; multipleRejected=true; folderPath=true; libraryUnchanged=true; noPlayerStarted=true')) { throw 'In-process drop message check did not complete successfully.' }
    if (-not ($dropOutput -match 'Queued preview cancellation check: commandHandled=true; resultIgnored=true; noPlayerStarted=true')) { throw 'Queued preview cancellation check did not complete successfully.' }
    if (-not ($dropOutput -match 'Queued project import cancellation check: commandHandled=true; libraryUnchanged=true; selectionUnchanged=true; settingsUnchanged=true')) { throw 'Queued project import cancellation check did not complete successfully.' }
    if (-not ($dropOutput -match 'Stale layered scene load check: selectionChanged=true; opacityUnchanged=true')) { throw 'Stale layered scene load check did not complete successfully.' }
} finally {
    $env:LOCALAPPDATA = $dropLocalAppData
    $env:RUST_WALLPAPER_CI_DROP_TEST = $dropFlag
}
Write-Output 'Headless pause and volume control check (null audio output):'
& ./target/release/playback-check.exe $mpv $videoFixture $audioFixture
if ($LASTEXITCODE -ne 0) { throw ('Headless playback control check failed with exit code ' + $LASTEXITCODE) }
Write-Output 'Exploratory FPS filter check (headless software decoding; no desktop rendering):'
& ./target/release/playback-check.exe --fps-experiment $mpv $videoFixture $fixture
if ($LASTEXITCODE -ne 0) { Write-Output ('INCONCLUSIVE: FPS experiment failed with exit code ' + $LASTEXITCODE) }
Write-Output 'Headless software decoding comparison (same synthetic GIF):'
& ./target/release/playback-benchmark.exe $mpv $fixture 5
if ($LASTEXITCODE -ne 0) { Write-Output ('INCONCLUSIVE: headless comparison failed with exit code ' + $LASTEXITCODE) }
Write-Output 'Headless software decoding comparison (same synthetic MP4):'
& ./target/release/playback-benchmark.exe $mpv $videoFixture 5
if ($LASTEXITCODE -ne 0) { Write-Output ('INCONCLUSIVE: MP4 headless comparison failed with exit code ' + $LASTEXITCODE) }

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
$calibrationTerminal = [WallpaperWindowProbe]::HideTerminalAt(200, 125)
Write-Output ('Temporarily hid terminal for window calibration: ' + ($calibrationTerminal -ne [IntPtr]::Zero))
try {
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
    $ordinaryStart = $null
    $ordinaryEnd = $null
    for ($i = 0; $i -lt 10; $i++) {
        [System.Windows.Forms.Application]::DoEvents()
        if ($controlPlayer.HasExited) { break }
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        if ($i -eq 2 -or $i -eq 9) {
            try {
                $sample = @{ Time = [DateTime]::UtcNow; Cpu = (Get-Process -Id $controlPlayer.Id -ErrorAction Stop).CPU }
                if ($i -eq 2) { $ordinaryStart = $sample } else { $ordinaryEnd = $sample }
            } catch { }
        }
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
    if (-not $controlPlayer.HasExited) { $controlPlayer.Kill(); $controlPlayer.WaitForExit() }
    $fastArgs = @('--profile=fast') + $playerArgs
    $controlPlayer = Start-Process -FilePath $mpv -ArgumentList $fastArgs -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $work 'fast-out.txt') -RedirectStandardError (Join-Path $work 'fast-error.txt')
    $fastSequence = ''
    $fastStart = $null
    $fastEnd = $null
    for ($i = 0; $i -lt 10; $i++) {
        [System.Windows.Forms.Application]::DoEvents()
        if ($controlPlayer.HasExited) { break }
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        if ($i -eq 2 -or $i -eq 9) {
            try {
                $sample = @{ Time = [DateTime]::UtcNow; Cpu = (Get-Process -Id $controlPlayer.Id -ErrorAction Stop).CPU }
                if ($i -eq 2) { $fastStart = $sample } else { $fastEnd = $sample }
            } catch { }
        }
        $frame = if ($colors.Magenta -gt 100 -and $colors.Green -lt 100) { 'M' }
            elseif ($colors.Green -gt 100 -and $colors.Magenta -lt 100) { 'G' }
            else { '' }
        if ($frame -and ($fastSequence.Length -eq 0 -or $fastSequence[$fastSequence.Length - 1] -ne $frame[0])) { $fastSequence += $frame }
    }
    Write-Output ('Fast profile control sequence=' + $fastSequence + '; exited=' + $controlPlayer.HasExited)
    foreach ($pair in @(@('default', $ordinaryStart, $ordinaryEnd), @('fast', $fastStart, $fastEnd))) {
        if ($null -eq $pair[1] -or $null -eq $pair[2]) { Write-Output ('Window profile sample (' + $pair[0] + '): unavailable'); continue }
        $duration = ($pair[2].Time - $pair[1].Time).TotalSeconds
        if ($duration -gt 0) {
            $cpu = 100 * ($pair[2].Cpu - $pair[1].Cpu) / $duration
            Write-Output ('Window profile sample ({0}): duration={1:F2}s; mpvCPU={2:F2}% of one logical CPU' -f $pair[0], $duration, $cpu)
        }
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
# Compare individual rendering choices at desktop-sized output. This is an
# ordinary window, so it measures mpv rendering without the wallpaper host.
$profileWindow = [System.Windows.Forms.Form]::new()
$profilePlayer = $null
try {
    $profileWindow.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
    $profileWindow.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
    $profileWindow.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $profileWindow.TopMost = $true
    $profileWindow.Show()
    [System.Windows.Forms.Application]::DoEvents()
    $profileWid = $profileWindow.Handle.ToInt64()
    $variants = @(
        @{ Name='default'; Options=@() },
        @{ Name='bilinear'; Options=@('--scale=bilinear', '--dscale=bilinear') },
        @{ Name='fast'; Options=@('--profile=fast') }
    )
    foreach ($sampleVideo in @(@{ Name='64x64'; Path=$videoFixture }, @{ Name='1920x1080'; Path=$videoFixture1080 })) {
      foreach ($variant in $variants) {
        $profileArgs = @('--no-config', '--no-osc', '--no-input-default-bindings', '--no-input-terminal', '--audio=no', '--stop-screensaver=no', '--keepaspect-window=no', '--loop-file=inf', '--hwdec=auto-safe', '--force-window=yes', '--really-quiet', "--wid=$profileWid") + $variant.Options + @('--', ('"' + $sampleVideo.Path + '"'))
        $profilePlayer = Start-Process -FilePath $mpv -ArgumentList $profileArgs -WindowStyle Hidden -PassThru
        try {
            $profileStart = $null
            $profileEnd = $null
            $profileSequence = ''
            $peakMagenta = 0
            $peakGreen = 0
            $profileCenter = ''
            $profilePoint = ''
            for ($i = 0; $i -lt 10; $i++) {
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 700
                if ($profilePlayer.HasExited) { break }
                if ($i -eq 2 -or $i -eq 9) {
                    $sample = @{ Time=[DateTime]::UtcNow; Cpu=(Get-Process -Id $profilePlayer.Id -ErrorAction Stop).CPU }
                    if ($i -eq 2) { $profileStart = $sample } else { $profileEnd = $sample }
                }
                $colors = Get-SampledColors
                $peakMagenta = [Math]::Max($peakMagenta, $colors.Magenta)
                $peakGreen = [Math]::Max($peakGreen, $colors.Green)
                if ($i -eq 5) { $profileCenter = $colors.Center; $profilePoint = [WallpaperWindowProbe]::PointChain(200, 125) }
                $frame = if ($colors.Magenta -gt 100 -and $colors.Green -lt 100) { 'M' }
                    elseif ($colors.Green -gt 100 -and $colors.Magenta -lt 100) { 'G' }
                    else { '' }
                if ($frame -and ($profileSequence.Length -eq 0 -or $profileSequence[$profileSequence.Length - 1] -ne $frame[0])) { $profileSequence += $frame }
            }
            if ($null -ne $profileStart -and $null -ne $profileEnd) {
                $seconds = ($profileEnd.Time - $profileStart.Time).TotalSeconds
                $cpu = 100 * ($profileEnd.Cpu - $profileStart.Cpu) / $seconds
                Write-Output ('Desktop-size MP4 profile sample: input={0}; mode={1}; duration={2:F2}s; mpvCPU={3:F2}% of one core; sequence={4}; width={5}; height={6}; peakMagenta={7}; peakGreen={8}; center={9}; point={10}' -f $sampleVideo.Name, $variant.Name, $seconds, $cpu, $profileSequence, $profileWindow.ClientSize.Width, $profileWindow.ClientSize.Height, $peakMagenta, $peakGreen, $profileCenter, $profilePoint)
                if ($profileSequence -notmatch 'MGM|GMG') { Write-Output ('INCONCLUSIVE: changing colors were not established for ' + $sampleVideo.Name + ' ' + $variant.Name) }
            } else {
                Write-Output ('INCONCLUSIVE: desktop-size MP4 profile sample unavailable for ' + $variant.Name)
            }
        } finally {
            if (-not $profilePlayer.HasExited) { $profilePlayer.Kill(); $profilePlayer.WaitForExit() }
        }
      }
    }
} finally {
    if ($null -ne $profilePlayer -and -not $profilePlayer.HasExited) { $profilePlayer.Kill(); $profilePlayer.WaitForExit() }
    $profileWindow.Close()
    $profileWindow.Dispose()
    [System.Windows.Forms.Application]::DoEvents()
}
} finally {
    [WallpaperWindowProbe]::RestoreTerminal($calibrationTerminal)
}
Start-Sleep -Milliseconds 500
$terminal = [WallpaperWindowProbe]::HideTerminalAt(200, 125)
Write-Output ('Temporarily hid isolated runner terminal: ' + ($terminal -ne [IntPtr]::Zero))
try {
Start-Sleep -Milliseconds 500
Write-Output ('Isolated shell topology before request: ' + [WallpaperWindowProbe]::DesktopTopology())
$baseline = Get-SampledColors
$canAssertVisual = $captureWorks -and $controlSequence -match 'MGM|GMG' -and
    $terminal -ne [IntPtr]::Zero -and $baseline.Magenta -lt 100 -and $baseline.Green -lt 100
Write-Output ('Visual assertions enabled: ' + $canAssertVisual)
if ($env:WALLPAPER_CI_LEGACY_PROBE -eq '1') {
    Write-Output ('Legacy sample point before playback: ' + [WallpaperWindowProbe]::PointChain(200, 125))
    $legacyWindow = [WallpaperWindowProbe]::CreateLegacyHost()
    $legacyPlayer = $null
    $legacyEmbeddedSequence = ''
    try {
        if ($legacyWindow -ne [IntPtr]::Zero) {
            $legacyPlayerArgs = @('--no-config', '--audio=no', '--loop-file=inf', '--image-display-duration=inf', '--force-window=yes', '--hwdec=auto-safe', '--keepaspect-window=no', '--panscan=1', ('--wid=' + $legacyWindow.ToInt64()), '--', ('"' + $fixture + '"'))
            $legacyPlayer = Start-Process -FilePath $mpv -ArgumentList $legacyPlayerArgs -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $work 'legacy-player-out.txt') -RedirectStandardError (Join-Path $work 'legacy-player-error.txt')
            for ($i = 0; $i -lt 14; $i++) {
                if ($legacyPlayer.HasExited) { break }
                [System.Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 700
                $colors = Get-SampledColors
                $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                    elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                    else { '' }
                if ($frame -and ($legacyEmbeddedSequence.Length -eq 0 -or $legacyEmbeddedSequence[$legacyEmbeddedSequence.Length - 1] -ne $frame[0])) { $legacyEmbeddedSequence += $frame }
            }
        }
        Write-Output ('Legacy background embedding: hostCreated=' + ($legacyWindow -ne [IntPtr]::Zero) + '; playerAlive=' + ($null -ne $legacyPlayer -and -not $legacyPlayer.HasExited) + '; sequence=' + $legacyEmbeddedSequence + '; samplePoint=' + [WallpaperWindowProbe]::PointChain(200, 125))
    } finally {
        if ($null -ne $legacyPlayer -and -not $legacyPlayer.HasExited) { $legacyPlayer.Kill(); $legacyPlayer.WaitForExit() }
        [WallpaperWindowProbe]::DestroyLegacyHost($legacyWindow)
    }
    $legacyHost = (Resolve-Path -LiteralPath './target/release/video-experiment.exe').Path
    $legacyArguments = @('"' + $mpv + '"', '"' + $fixture + '"', '--seconds', '12', '--notify-ready', '--fit', 'fill')
    $legacyOut = Join-Path $work 'legacy-out.txt'
    $legacyErr = Join-Path $work 'legacy-error.txt'
    $legacy = Start-Process -FilePath $legacyHost -ArgumentList $legacyArguments -WindowStyle Hidden -PassThru -RedirectStandardOutput $legacyOut -RedirectStandardError $legacyErr
    $legacySequence = ''
    try {
        for ($i = 0; $i -lt 12; $i++) {
            if ($legacy.HasExited) { break }
            Start-Sleep -Milliseconds 700
            $colors = Get-SampledColors
            $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                else { '' }
            if ($frame -and ($legacySequence.Length -eq 0 -or $legacySequence[$legacySequence.Length - 1] -ne $frame[0])) { $legacySequence += $frame }
        }
        if (-not $legacy.WaitForExit(20000)) { throw 'Legacy diagnostic host did not finish.' }
        $legacyOutput = [System.IO.File]::ReadAllText($legacyOut)
        $legacyError = [System.IO.File]::ReadAllText($legacyErr)
        Write-Output ('Legacy unprepared playback: exit=' + $legacy.ExitCode + '; ready=' + $legacyOutput.StartsWith('R') + '; sequence=' + $legacySequence + '; error=' + $legacyError)
    } finally {
        if (-not $legacy.HasExited) { $legacy.Kill(); $legacy.WaitForExit() }
    }
}
$controlExe = (Resolve-Path -LiteralPath './target/release/wallpaper-control.exe').Path
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $work 'control-settings'
$app = $null
try {
    $app = Start-Process -FilePath $controlExe -PassThru
} finally {
    $env:LOCALAPPDATA = $originalLocalAppData
}
try {
    $appWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $appWindow -eq [IntPtr]::Zero; $i++) {
        if ($app.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $appWindow = [WallpaperWindowProbe]::ControlWindow()
    }
    if ($appWindow -eq [IntPtr]::Zero) { throw 'Control window did not appear on the isolated runner.' }
    $statusArea = [WallpaperWindowProbe]::CheckStatusArea($appWindow)
    Write-Output ('Status area check: ' + $statusArea)
    if ($statusArea -ne 'readOnly=True; selectable=True; unchanged=True; scrollable=True') { throw 'Status area did not preserve selectable, read-only, scrollable text.' }
    $navigationLayout = [WallpaperWindowProbe]::NavigationButtonsDoNotOverlap($appWindow)
    Write-Output ('Library navigation layout check: nonOverlapping=' + $navigationLayout)
    if (-not $navigationLayout) { throw 'Library navigation controls overlap.' }
    $scrollResult = [WallpaperWindowProbe]::CheckScrolling($appWindow)
    Write-Output ('Control window scrolling check: ' + $scrollResult)
    if ($scrollResult -notmatch '^top=True; bottom=True; statusPinned=True;') { throw 'Controls or the pinned status were not visible while scrolling.' }
    $keyboardResult = [WallpaperWindowProbe]::CheckKeyboardScroll($appWindow)
    Write-Output ('Control window keyboard check: ' + $keyboardResult)
    if ($keyboardResult -notlike 'inconclusive:*' -and $keyboardResult -ne 'focused=True; visible=True') {
        throw 'Keyboard focus did not move to a visible volume field.'
    }
    $dragFixture = Join-Path $work 'сцена.gif'
    [System.IO.File]::Copy($fixture, $dragFixture)
    if (-not [WallpaperWindowProbe]::ShowAndActivate($appWindow)) { throw 'Could not activate controls for the drag check.' }
    $dragStart = [System.Diagnostics.ProcessStartInfo]::new()
    $dragStart.FileName = (Get-Command pwsh -CommandType Application -ErrorAction Stop).Source
    $dragStart.UseShellExecute = $false
    $dragStart.CreateNoWindow = $true
    $dragStart.RedirectStandardOutput = $true
    $dragStart.RedirectStandardError = $true
    foreach ($argument in @('-NoProfile', '-STA', '-File', (Resolve-Path './scripts/check-ci-drag.ps1').Path, '-TargetWindow', $appWindow.ToInt64().ToString(), '-FilePath', $dragFixture)) { [void]$dragStart.ArgumentList.Add($argument) }
    $dragProcess = [System.Diagnostics.Process]::Start($dragStart)
    try {
        if (-not $dragProcess.WaitForExit(30000)) {
            $dragProcess.Kill()
            $dragProcess.WaitForExit()
            throw 'The simulated OLE drag timed out.'
        }
        $dragOutput = $dragProcess.StandardOutput.ReadToEnd()
        $dragError = $dragProcess.StandardError.ReadToEnd()
        Write-Output $dragOutput
        if ($dragProcess.ExitCode -ne 0) { throw ('The simulated OLE drag failed: ' + $dragError) }
    } finally { $dragProcess.Dispose() }
    $dragSelected = [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $dragFixture
    $dragNoPlayer = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").Count -eq 0
    Write-Output ('Mouse drag check: unicodePath=' + $dragSelected + '; noPlayerStarted=' + $dragNoPlayer)
    if (-not $dragSelected -or -not $dragNoPlayer) { throw 'The mouse drag did not select the expected path without starting playback.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, '')) { throw 'Could not reset the wallpaper field after the drag check.' }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 104)) { throw 'Could not open the media picker.' }
    $mediaDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $mediaDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $mediaDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    $mediaVisible = $false
    $ignoredHidden = $false
    $mediaChosen = $false
    try {
        if ($mediaDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChooseFilePickerPath($mediaDialog, $mediaPickerFolder)) {
            throw 'Could not navigate the media picker to the test folder.'
        }
        for ($i = 0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 250
            if (-not [WallpaperWindowProbe]::WindowExists($mediaDialog)) { break }
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($mediaDialog)
                $elements = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
                $names = @($elements | ForEach-Object { $_.Current.Name })
                $mediaVisible = @($names | Where-Object { $_ -match '^picker-webp(\.webp)?$' }).Count -gt 0 -and
                    @($names | Where-Object { $_ -match '^picker-bmp(\.bmp)?$' }).Count -gt 0 -and
                    @($names | Where-Object { $_ -match '^picker-m4v(\.m4v)?$' }).Count -gt 0
                $ignoredHidden = @($names | Where-Object { $_ -match '^picker-ignored(\.txt)?$' }).Count -eq 0
                if ($mediaVisible) { break }
            } catch { Write-Output ('Media picker accessibility query retry: ' + $_.Exception.GetType().Name) }
        }
        if ($mediaVisible -and $ignoredHidden) {
            $mediaChosen = [WallpaperWindowProbe]::ChooseFilePickerPath($mediaDialog, $mediaPickerWebp)
            for ($i = 0; $i -lt 40 -and [WallpaperWindowProbe]::WindowExists($mediaDialog); $i++) { Start-Sleep -Milliseconds 250 }
        }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($mediaDialog)) { [void][WallpaperWindowProbe]::CloseDialog($mediaDialog) }
    }
    $mediaSelected = $mediaChosen -and -not [WallpaperWindowProbe]::WindowExists($mediaDialog) -and
        [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $mediaPickerWebp
    Write-Output ('Media picker filter check: formatsVisible=' + $mediaVisible + '; textHidden=' + $ignoredHidden + '; webpSelected=' + $mediaSelected)
    if (-not $mediaVisible -or -not $ignoredHidden -or -not $mediaSelected) { throw 'Media picker filter or selection check failed.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, '')) { throw 'Could not reset the wallpaper field after the media picker check.' }
    $settingsPath = Join-Path $work 'control-settings/RustLiveWallpaper/settings.json'
    if ([WallpaperWindowProbe]::IsChecked($appWindow, 119) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not enable fast rendering in the empty setup.' }
    $fastBeforeStart = [WallpaperWindowProbe]::IsChecked($appWindow, 119) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $true
    $noInitialPlayer = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").Count -eq 0
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not disable fast rendering in the empty setup.' }
    $defaultBeforeStart = -not [WallpaperWindowProbe]::IsChecked($appWindow, 119) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $false
    Write-Output ('Fast preference before playback: enabledSaved=' + $fastBeforeStart + '; disabledSaved=' + $defaultBeforeStart + '; noPlayer=' + $noInitialPlayer)
    if (-not $fastBeforeStart -or -not $defaultBeforeStart -or -not $noInitialPlayer) { throw 'Fast rendering preference was not saved before playback.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not enable pause preferences before playback.' }
    $pausePrefs = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $pauseEnabledBeforeStart = [WallpaperWindowProbe]::IsChecked($appWindow, 110) -and [WallpaperWindowProbe]::IsChecked($appWindow, 118) -and $pausePrefs.pause_on_battery -eq $true -and $pausePrefs.pause_on_maximized -eq $true
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not disable pause preferences before playback.' }
    $pausePrefs = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $pauseDisabledBeforeStart = -not [WallpaperWindowProbe]::IsChecked($appWindow, 110) -and -not [WallpaperWindowProbe]::IsChecked($appWindow, 118) -and $pausePrefs.pause_on_battery -eq $false -and $pausePrefs.pause_on_maximized -eq $false
    Write-Output ('Pause preferences before playback: enabledSaved=' + $pauseEnabledBeforeStart + '; disabledSaved=' + $pauseDisabledBeforeStart + '; noPlayer=' + $noInitialPlayer)
    if (-not $pauseEnabledBeforeStart -or -not $pauseDisabledBeforeStart -or -not $noInitialPlayer) { throw 'Pause preferences were not saved before playback.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 120, '25') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 126)) { throw 'Could not save audio volume before playback.' }
    $volumeBeforeStart = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).audio_volume -eq 25
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 120, '0') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 126)) { throw 'Could not reset audio volume before playback.' }
    $volumeReset = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).audio_volume -eq 0
    if (-not $volumeBeforeStart -or -not $volumeReset) { throw 'Audio volume was not saved before playback.' }
    $settingsBeforePreview = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 101, $mpv) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, (Join-Path $work 'preview-missing.gif')) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not test a missing preview file.' }
    $previewMissingRejected = [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Media file is missing:' -and [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Preview' -and @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0
    if (-not $previewMissingRejected) { throw 'A missing preview file was not rejected.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 101, $mpv) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not start the preview.' }
    $previewWindow = [IntPtr]::Zero
    $previewProcess = $null
    $previewStarted = $false
    $previewVisible = $false
    $previewMuted = $false
    $previewButtonText = ''
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $previewWindow = [WallpaperWindowProbe]::PreviewWindow()
        $previewChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
        if ($previewWindow -ne [IntPtr]::Zero -and $previewChildren.Count -eq 1 -and [WallpaperWindowProbe]::WindowProcessId($previewWindow) -eq $previewChildren[0].ProcessId) {
            $previewProcess = $previewChildren[0]
            $previewVisible = [WallpaperWindowProbe]::ControlVisible($previewWindow)
            $previewMuted = $previewProcess.CommandLine -match '(?:^|\s)--audio=no(?:\s|$)'
            $previewButtonText = [WallpaperWindowProbe]::ControlText($appWindow, 128)
            $previewStarted = $previewVisible -and $previewMuted -and $previewButtonText -eq 'Close preview'
            if ($previewStarted) { break }
        }
    }
    $previewNoWallpaper = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").Count -eq 0
    $previewSequence = ''
    $previewForeground = $false
    if ($previewStarted) {
        [void][WallpaperWindowProbe]::ActivateWithForegroundInput($previewWindow)
        $previewForeground = [WallpaperWindowProbe]::IsForeground($previewWindow)
        $center = [WallpaperWindowProbe]::ClientCenter($previewWindow)
        $pixel = [System.Drawing.Bitmap]::new(1, 1)
        $graphics = [System.Drawing.Graphics]::FromImage($pixel)
        try {
            for ($i = 0; $i -lt 14; $i++) {
                Start-Sleep -Milliseconds 450
                $previewForeground = $previewForeground -and [WallpaperWindowProbe]::IsForeground($previewWindow)
                if ($null -eq $center) { continue }
                $graphics.CopyFromScreen($center[0], $center[1], 0, 0, [System.Drawing.Size]::new(1, 1))
                $color = $pixel.GetPixel(0, 0)
                $frame = if ($color.R -gt 160 -and $color.B -gt 120 -and $color.G -lt 100) { 'M' }
                    elseif ($color.G -gt 150 -and $color.R -lt 100 -and $color.B -lt 150) { 'G' }
                    else { '' }
                if ($frame -and ($previewSequence.Length -eq 0 -or $previewSequence[$previewSequence.Length - 1] -ne $frame[0])) { $previewSequence += $frame }
            }
        } finally { $graphics.Dispose(); $pixel.Dispose() }
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not stop the preview.' }
    $previewStopped = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $previewStopped = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0 -and [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Preview'
        if ($previewStopped) { break }
    }
    $settingsAfterPreview = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    Write-Output ('Preview UI check: missingRejected=' + $previewMissingRejected + '; started=' + $previewStarted + '; visible=' + $previewVisible + '; muted=' + $previewMuted + '; button=' + $previewButtonText + '; noWallpaper=' + $previewNoWallpaper + '; foreground=' + $previewForeground + '; sequence=' + $previewSequence + '; stopped=' + $previewStopped + '; settingsUnchanged=' + ($settingsBeforePreview -eq $settingsAfterPreview))
    if (-not $previewForeground) { Write-Output 'INCONCLUSIVE: preview foreground was unavailable for visual sampling.' }
    if (-not $previewStarted -or -not $previewNoWallpaper -or -not $previewStopped -or $settingsBeforePreview -ne $settingsAfterPreview -or ($canAssertVisual -and $previewForeground -and $previewSequence -notmatch 'MGM|GMG')) { throw 'Preview did not start, animate, stop, or preserve settings.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not restart preview for the window-close check.' }
    $previewWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $previewWindow -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $previewWindow = [WallpaperWindowProbe]::PreviewWindow() }
    if ($previewWindow -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::CloseControl($previewWindow)) { throw 'Could not close the preview window.' }
    $previewClosedByWindow = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 250
        $previewClosedByWindow = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0 -and [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Preview'
        if ($previewClosedByWindow) { break }
    }
    Write-Output ('Preview window close check: reset=' + $previewClosedByWindow)
    if (-not $previewClosedByWindow) { throw 'Closing the preview window did not reset the controls.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not restart preview for the stop-all check.' }
    $previewForStop = $false
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $previewForStop = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 1
        if ($previewForStop) { break }
    }
    if (-not $previewForStop -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 108)) { throw 'Could not stop the preview with Stop all.' }
    $previewStoppedByAll = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $previewStoppedByAll = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0 -and [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Preview'
        if ($previewStoppedByAll) { break }
    }
    Write-Output ('Preview stop-all check: stopped=' + $previewStoppedByAll)
    if (-not $previewStoppedByAll) { throw 'Stop all did not close the preview.' }
    $screenBounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $screenRatio = $screenBounds.Width / $screenBounds.Height
    $canCheckPreviewPixels = $canAssertVisual -and [System.Windows.Forms.Screen]::AllScreens.Count -eq 1 -and $screenRatio -ge 1.25 -and $screenRatio -le 1.45
    $previewModes = @(
        @{ Index=0; Name='fit'; Keep='yes'; Pan='0'; Pattern='KKKRGB' },
        @{ Index=1; Name='fill'; Keep='yes'; Pan='1'; Pattern='GGGGGG' },
        @{ Index=2; Name='stretch'; Keep='no'; Pan='0'; Pattern='RGBRGB' }
    )
    foreach ($mode in $previewModes) {
        if (-not [WallpaperWindowProbe]::SelectFit($appWindow, [uint32]$mode.Index) -or
            -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $scalingFixture) -or
            -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not start the scaling preview.' }
        $scaleWindow = [IntPtr]::Zero
        $scaleChild = $null
        $scaleBounds = $null
        for ($i = 0; $i -lt 80; $i++) {
            Start-Sleep -Milliseconds 250
            $scaleWindow = [WallpaperWindowProbe]::PreviewWindow()
            $scaleChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
            if ($scaleWindow -ne [IntPtr]::Zero -and $scaleChildren.Count -eq 1 -and [WallpaperWindowProbe]::WindowProcessId($scaleWindow) -eq $scaleChildren[0].ProcessId -and [WallpaperWindowProbe]::ControlVisible($scaleWindow)) {
                $scaleChild = $scaleChildren[0]
                $scaleBounds = [WallpaperWindowProbe]::ClientBounds($scaleWindow)
                if ($null -ne $scaleBounds -and $scaleBounds[3] -gt 0) { break }
            }
        }
        $scaleArgs = $null -ne $scaleChild -and $scaleChild.CommandLine -match ('(?:^|\s)--keepaspect=' + $mode.Keep + '(?:\s|$)') -and $scaleChild.CommandLine -match ('(?:^|\s)--panscan=' + $mode.Pan + '(?:\s|$)') -and $scaleChild.CommandLine -match '(?:^|\s)--keepaspect-window=no(?:\s|$)'
        $scaleRatio = $null -ne $scaleBounds -and $scaleBounds[3] -gt 0 -and [Math]::Abs(($scaleBounds[2] / $scaleBounds[3]) - $screenRatio) -lt 0.05
        $scaleForeground = $false
        $scalePattern = ''
        if ($scaleArgs -and $null -ne $scaleBounds) {
            [void][WallpaperWindowProbe]::ActivateWithForegroundInput($scaleWindow)
            $scaleForeground = [WallpaperWindowProbe]::IsForeground($scaleWindow)
            for ($i = 0; $i -lt 12; $i++) {
                Start-Sleep -Milliseconds 500
                $scaleForeground = $scaleForeground -and [WallpaperWindowProbe]::IsForeground($scaleWindow)
                $scalePattern = Get-PreviewScalePattern $scaleBounds
                if ($scalePattern -eq $mode.Pattern) { break }
            }
        }
        if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not stop the scaling preview.' }
        $scaleStopped = $false
        for ($i = 0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 100
            $scaleStopped = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0 -and [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Preview'
            if ($scaleStopped) { break }
        }
        Write-Output ('Preview scaling check: mode=' + $mode.Name + '; args=' + $scaleArgs + '; ratio=' + $scaleRatio + '; foreground=' + $scaleForeground + '; observed=' + $scalePattern + '; expected=' + $mode.Pattern + '; stopped=' + $scaleStopped)
        if (-not $canCheckPreviewPixels -or -not $scaleForeground) { Write-Output ('INCONCLUSIVE: preview pixels were not asserted for ' + $mode.Name + '.') }
        if (-not $scaleArgs -or -not $scaleRatio -or -not $scaleStopped -or ($canCheckPreviewPixels -and $scaleForeground -and $scalePattern -ne $mode.Pattern)) { throw ('Preview scaling failed for ' + $mode.Name) }
    }
    if (-not [WallpaperWindowProbe]::SelectFit($appWindow, 0)) { throw 'Could not reset preview scaling.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 101, $mpv) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoFixture)) {
        throw 'Could not populate the isolated control window.'
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Start button is unavailable.' }
    $pendingObserved = [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Starting wallpaper'
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 120, '25') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 126)) { throw 'Could not apply volume during playback startup.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not change the preference during playback startup.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not change pause preferences during playback startup.' }
    [void][WallpaperWindowProbe]::HideControl($appWindow)
    $guiSequence = ''
    for ($i = 0; $i -lt 18; $i++) {
        if ($app.HasExited) { break }
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        if ($i -eq 4 -or $i -eq 14) {
            $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Select-Object -ExpandProperty Name)
            Write-Output ('Control window progress: status=' + [WallpaperWindowProbe]::ControlStatus($appWindow) + '; children=' + ($children -join ',') + '; center=' + $colors.Center + '; magenta=' + $colors.Magenta + '; green=' + $colors.Green)
            if ($i -eq 4) { $runningStart = Get-PlaybackSample $app.Id }
            else { $runningEnd = Get-PlaybackSample $app.Id }
        }
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '' }
        if ($frame -and ($guiSequence.Length -eq 0 -or $guiSequence[$guiSequence.Length - 1] -ne $frame[0])) { $guiSequence += $frame }
    }
    $fastAfterReady = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $true
    $initialHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $volumeAfterReady = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).audio_volume -eq 25
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 120, '0') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 126)) { throw 'Could not mute the running player.' }
    $volumeAfterMute = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).audio_volume -eq 0
    $volumeHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $volumePlayerKept = $initialHosts.Count -eq 1 -and $volumeHosts.Count -eq 1 -and $initialHosts[0].ProcessId -eq $volumeHosts[0].ProcessId
    Write-Output ('Live volume UI check: savedBefore=' + $volumeBeforeStart + '; savedAfterReady=' + $volumeAfterReady + '; muteSaved=' + $volumeAfterMute + '; samePlayer=' + $volumePlayerKept)
    if (-not $volumeAfterReady -or -not $volumeAfterMute -or -not $volumePlayerKept) { throw 'Live volume was not saved or unexpectedly restarted the player.' }
    $settingsDuringWallpaper = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not preview while wallpaper is running.' }
    $previewWhilePlaying = $false
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $previewChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
        $currentHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $previewWhilePlaying = $previewChildren.Count -eq 1 -and $currentHosts.Count -eq 1 -and $currentHosts[0].ProcessId -eq $initialHosts[0].ProcessId -and [WallpaperWindowProbe]::PreviewWindow() -ne [IntPtr]::Zero
        if ($previewWhilePlaying) { break }
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not stop preview while wallpaper is running.' }
    $settingsPreserved = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $settingsDuringWallpaper
    Write-Output ('Preview with running wallpaper check: started=' + $previewWhilePlaying + '; settingsUnchanged=' + $settingsPreserved)
    if (-not $previewWhilePlaying -or -not $settingsPreserved) { throw 'Preview interrupted the wallpaper or changed saved settings.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoFixture)) { throw 'Could not reset the wallpaper field after preview.' }
    $initialUsesDefault = $initialHosts.Count -eq 1 -and $initialHosts[0].CommandLine -notmatch '(?:^|\s)--fast-rendering(?:\s|$)'
    Write-Output ('Fast preference during startup: pendingObserved=' + $pendingObserved + '; savedAfterReady=' + $fastAfterReady + '; existingPlayerDefault=' + $initialUsesDefault)
    if (-not $fastAfterReady -or -not $initialUsesDefault) { throw 'Playback startup overwrote the newer fast rendering preference or changed the existing player.' }
    $pausePrefs = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $pausePrefsAfterReady = $pausePrefs.pause_on_battery -eq $true -and $pausePrefs.pause_on_maximized -eq $true
    $initialPausePolicyKept = $initialHosts.Count -eq 1 -and $initialHosts[0].CommandLine -notmatch '(?:^|\s)--pause-on-battery(?:\s|$)' -and $initialHosts[0].CommandLine -notmatch '(?:^|\s)--pause-when-maximized(?:\s|$)'
    Write-Output ('Pause preferences during startup: pendingObserved=' + $pendingObserved + '; savedAfterReady=' + $pausePrefsAfterReady + '; existingPlayerUnchanged=' + $initialPausePolicyKept)
    if (-not $pausePrefsAfterReady -or -not $initialPausePolicyKept) { throw 'Playback startup overwrote newer pause preferences or changed the existing player.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not restore the default pause preferences.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not restore the default rendering preference.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 112)) { throw 'Pause button is unavailable.' }
    Start-Sleep -Seconds 2
    $pausedStart = Get-PlaybackSample $app.Id
    $pausedFrames = ''
    for ($i = 0; $i -lt 7; $i++) {
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '?' }
        $pausedFrames += $frame
        Start-Sleep -Milliseconds 350
    }
    $pausedEnd = Get-PlaybackSample $app.Id
    $report = [WallpaperWindowProbe]::ControlText($appWindow, 134)
    if ($report -notmatch '1 paused, 0 active, 0 waiting') { throw "Video pause report did not match the paused host: $report" }
    Write-PlaybackSample 'running' $runningStart $runningEnd
    Write-PlaybackSample 'paused' $pausedStart $pausedEnd
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 112)) { throw 'Resume button is unavailable.' }
    $resumedSequence = ''
    for ($i = 0; $i -lt 12; $i++) {
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '' }
        if ($frame -and ($resumedSequence.Length -eq 0 -or $resumedSequence[$resumedSequence.Length - 1] -ne $frame[0])) { $resumedSequence += $frame }
    }
    $report = [WallpaperWindowProbe]::ControlText($appWindow, 134)
    if ($report -notmatch '0 paused, 1 active, 0 waiting') { throw "Video resume report did not match the active host: $report" }
    Write-Output ('Control window pause check: paused=' + $pausedFrames + '; resumed=' + $resumedSequence)
    # A nearly transparent full-screen foreground window lets the test sample
    # the wallpaper beneath it while exercising real foreground detection.
    $cover = [System.Windows.Forms.Form]::new()
    $fullscreenForeground = $false
    $fullscreenProbe = ''
    $autoPausedFrames = ''
    try {
        $cover.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
        $cover.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $cover.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $cover.BackColor = [System.Drawing.Color]::Black
        $cover.Opacity = 0.05
        $cover.TopMost = $true
        $cover.Show()
        $cover.Activate()
        [void][WallpaperWindowProbe]::Activate($cover.Handle)
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Seconds 3
        $fullscreenForeground = [WallpaperWindowProbe]::IsForeground($cover.Handle)
        $fullscreenProbe = (& ./target/release/fullscreen-probe.exe | Out-String).Trim()
        for ($i = 0; $i -lt 7; $i++) {
            [System.Windows.Forms.Application]::DoEvents()
            $colors = Get-SampledColors
            $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                else { '?' }
            $autoPausedFrames += $frame
            Start-Sleep -Milliseconds 350
        }
        $fullscreenForeground = $fullscreenForeground -and [WallpaperWindowProbe]::IsForeground($cover.Handle)
    } finally {
        $cover.Close()
        $cover.Dispose()
        [System.Windows.Forms.Application]::DoEvents()
    }
    $autoResumedSequence = ''
    for ($i = 0; $i -lt 12; $i++) {
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '' }
        if ($frame -and ($autoResumedSequence.Length -eq 0 -or $autoResumedSequence[$autoResumedSequence.Length - 1] -ne $frame[0])) { $autoResumedSequence += $frame }
    }
    Write-Output ('Fullscreen automatic pause check: foreground=' + $fullscreenForeground + '; probe=' + $fullscreenProbe + '; paused=' + $autoPausedFrames + '; resumed=' + $autoResumedSequence)
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $unicodeFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 116) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $unicodeCaseVariant) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 116)) { throw 'Could not check Unicode library entries.' }
    $unicodeDuplicate = [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'That file is already in the library.'
    $unicodeSaved = @( (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).library ).Count -eq 1
    if (-not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 0) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 117)) { throw 'Could not remove the Unicode test entry.' }
    $unicodeRemoved = @( (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).library ).Count -eq 0
    Write-Output ('Unicode library case check: duplicateRejected=' + $unicodeDuplicate + '; savedOnce=' + $unicodeSaved + '; removed=' + $unicodeRemoved)
    if (-not $unicodeDuplicate -or -not $unicodeSaved -or -not $unicodeRemoved) { throw 'Unicode library case check failed.' }
    foreach ($entry in @($fixture, $missingFixture, $secondFixture)) {
        if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $entry) -or
            -not [WallpaperWindowProbe]::ClickControl($appWindow, 116)) { throw 'Could not add the test library entry.' }
    }
    $firstLabel = [WallpaperWindowProbe]::LibraryLabel($appWindow, 0)
    $secondLabel = [WallpaperWindowProbe]::LibraryLabel($appWindow, 2)
    $labelsCorrect = $firstLabel -eq ([System.IO.Path]::GetFileName($fixture) + '  —  ' + [System.IO.Path]::GetDirectoryName($fixture)) -and $secondLabel -eq ([System.IO.Path]::GetFileName($secondFixture) + '  —  ' + [System.IO.Path]::GetDirectoryName($secondFixture))
    $selectionCorrect = [WallpaperWindowProbe]::SelectLibraryAndNotify($appWindow, 2) -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $secondFixture
    Write-Output ('Library display check: labelsCorrect=' + $labelsCorrect + '; selectionRetainsFullPath=' + $selectionCorrect)
    if (-not $labelsCorrect -or -not $selectionCorrect) { throw 'Library labels or selection did not preserve the expected paths.' }
    $beforeReorderHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 131)) { throw 'Move up button is unavailable.' }
    $afterMoveUp = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $upOrder = @($afterMoveUp.library | ForEach-Object { [string]::new([char[]]$_) })
    $movedUp = $upOrder.Count -eq 3 -and $upOrder[0] -eq $fixture -and $upOrder[1] -eq $secondFixture -and $upOrder[2] -eq $missingFixture -and
        [WallpaperWindowProbe]::LibrarySelectionIndex($appWindow) -eq 1 -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $secondFixture
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 132)) { throw 'Move down button is unavailable.' }
    $afterMoveDown = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $downOrder = @($afterMoveDown.library | ForEach-Object { [string]::new([char[]]$_) })
    $movedDown = $downOrder.Count -eq 3 -and $downOrder[0] -eq $fixture -and $downOrder[1] -eq $missingFixture -and $downOrder[2] -eq $secondFixture -and
        [WallpaperWindowProbe]::LibrarySelectionIndex($appWindow) -eq 2
    $settingsBeforeBoundary = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 0) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 131)) { throw 'Could not test the library boundary.' }
    $boundaryKept = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $settingsBeforeBoundary -and
        [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'The selected item cannot move in that direction.'
    $afterReorderHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $reorderPlayerKept = $beforeReorderHosts.Count -eq 1 -and $afterReorderHosts.Count -eq 1 -and $beforeReorderHosts[0].ProcessId -eq $afterReorderHosts[0].ProcessId
    Write-Output ('Library reorder check: upSaved=' + $movedUp + '; downSaved=' + $movedDown + '; boundaryKept=' + $boundaryKept + '; playerKept=' + $reorderPlayerKept)
    if (-not $movedUp -or -not $movedDown -or -not $boundaryKept -or -not $reorderPlayerKept) { throw 'Library reorder did not preserve order, selection, or playback.' }
    Remove-Item -LiteralPath $missingFixture -Force
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture)) { throw 'Could not select the current test wallpaper.' }
    $beforeNext = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 121)) { throw 'Next wallpaper button is unavailable.' }
    $settingsPath = Join-Path $work 'control-settings/RustLiveWallpaper/settings.json'
    $nextApplied = $false
    $nextSaved = $false
    $newHost = $false
    $savedMedia = ''
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $afterNext = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $nextApplied = $afterNext.Count -eq 1 -and $afterNext[0].CommandLine.Contains($secondFixture)
        $newHost = $nextApplied -and $beforeNext.Count -eq 1 -and $afterNext[0].ProcessId -ne $beforeNext[0].ProcessId
        if (Test-Path -LiteralPath $settingsPath) {
            $savedSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $savedMedia = [string]::new([char[]]$savedSettings.media)
            $nextSaved = $savedMedia -eq $secondFixture
        }
        if ($nextApplied -and $newHost -and $nextSaved) { break }
    }
    Write-Output ('Next wallpaper UI check: missingSkipped=' + $nextApplied + '; newHost=' + $newHost + '; saved=' + $nextSaved + '; savedIsOriginalMP4=' + ($savedMedia -eq $videoFixture) + '; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow))
    if (-not $nextApplied -or -not $newHost -or -not $nextSaved) { throw 'Next wallpaper did not select and save the expected available file.' }
    $nextHostPid = $afterNext[0].ProcessId
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 129)) { throw 'Previous wallpaper button is unavailable.' }
    $previousApplied = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $previousHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $previousSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $previousApplied = $previousHosts.Count -eq 1 -and $previousHosts[0].ProcessId -ne $nextHostPid -and
            $previousHosts[0].CommandLine.Contains($fixture) -and [string]::new([char[]]$previousSettings.media) -eq $fixture -and
            [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $fixture
        if ($previousApplied) { break }
    }
    Write-Output ('Previous wallpaper UI check: missingSkipped=' + $previousApplied + '; savedAndSelected=' + $previousApplied)
    if (-not $previousApplied) { throw 'Previous wallpaper did not select and save the expected available file.' }
    $previousHostPid = $previousHosts[0].ProcessId
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 121)) { throw 'Could not return to the next wallpaper.' }
    $returnedToNext = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $afterNext = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $savedSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $returnedToNext = $afterNext.Count -eq 1 -and $afterNext[0].ProcessId -ne $previousHostPid -and
            $afterNext[0].CommandLine.Contains($secondFixture) -and [string]::new([char[]]$savedSettings.media) -eq $secondFixture
        if ($returnedToNext) { break }
    }
    if (-not $returnedToNext) { throw 'Could not return to the next wallpaper after testing previous.' }
    $stableHostPid = $afterNext[0].ProcessId
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $invalidFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 116) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $secondFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 121)) { throw 'Could not start the invalid test candidate.' }
    $failureReported = $false
    $oldKept = $false
    $oldSaved = $false
    for ($i = 0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 500
        $failureReported = [WallpaperWindowProbe]::ControlStatus($appWindow) -match 'Player for'
        $remaining = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $oldKept = $remaining.Count -eq 1 -and $remaining[0].ProcessId -eq $stableHostPid
        if (Test-Path -LiteralPath $settingsPath) {
            $savedSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $oldSaved = [string]::new([char[]]$savedSettings.media) -eq $secondFixture
        }
        if ($failureReported -and $oldKept -and $oldSaved) { break }
    }
    Write-Output ('Failed replacement UI check: reported=' + $failureReported + '; oldHostKept=' + $oldKept + '; oldAssignmentKept=' + $oldSaved)
    if (-not $failureReported -or -not $oldKept -or -not $oldSaved) { throw 'Failed wallpaper replacement did not retain the running assignment.' }
    # Exercise the main Start button separately from Next wallpaper.
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not start a manual replacement.' }
    $manualApplied = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $manualHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $manualSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $manualApplied = $manualHosts.Count -eq 1 -and $manualHosts[0].ProcessId -ne $stableHostPid -and $manualHosts[0].CommandLine.Contains($fixture) -and [string]::new([char[]]$manualSettings.media) -eq $fixture
        if ($manualApplied) { break }
    }
    if (-not $manualApplied) { throw 'Manual replacement did not start and save the selected wallpaper.' }
    $manualHostPid = $manualHosts[0].ProcessId
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $invalidFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not start the invalid manual replacement.' }
    $manualFailure = $false
    $manualKept = $false
    $manualSaved = $false
    for ($i = 0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 500
        $manualFailure = [WallpaperWindowProbe]::ControlStatus($appWindow) -match 'Player for'
        $manualHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $manualKept = $manualHosts.Count -eq 1 -and $manualHosts[0].ProcessId -eq $manualHostPid
        $manualSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $manualSaved = [string]::new([char[]]$manualSettings.media) -eq $fixture
        if ($manualFailure -and $manualKept -and $manualSaved) { break }
    }
    $manualSequence = ''
    for ($i = 0; $i -lt 8; $i++) {
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '' }
        if ($frame -and ($manualSequence.Length -eq 0 -or $manualSequence[$manualSequence.Length - 1] -ne $frame[0])) { $manualSequence += $frame }
    }
    Write-Output ('Manual replacement UI check: applied=' + $manualApplied + '; failureReported=' + $manualFailure + '; oldHostKept=' + $manualKept + '; oldAssignmentKept=' + $manualSaved + '; sequence=' + $manualSequence)
    if (-not $manualFailure -or -not $manualKept -or -not $manualSaved -or ($canAssertVisual -and $manualSequence -notmatch 'MGM|GMG')) { throw 'Failed manual replacement did not preserve the running wallpaper.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $secondFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not restore the second test wallpaper.' }
    $restoredForRotation = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $restoredHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $restoredSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $restoredForRotation = $restoredHosts.Count -eq 1 -and $restoredHosts[0].ProcessId -ne $manualHostPid -and $restoredHosts[0].CommandLine.Contains($secondFixture) -and [string]::new([char[]]$restoredSettings.media) -eq $secondFixture
        if ($restoredForRotation) { break }
    }
    if (-not $restoredForRotation) { throw 'Could not restore the wallpaper for the auto-change test.' }
    $stableHostPid = $restoredHosts[0].ProcessId
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $secondFixture)) { throw 'Could not restore the test selection.' }
    if (-not [WallpaperWindowProbe]::ShowAndActivate($appWindow)) { throw 'Could not activate the isolated control window for auto-change.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 123, '5') -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Auto-change controls are unavailable.' }
    $rotationEnabled = [WallpaperWindowProbe]::IsChecked($appWindow, 122)
    if ([WallpaperWindowProbe]::IsChecked($appWindow, 119) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not enable fast rendering during auto-change.' }
    $fastDuringRotationSaved = [WallpaperWindowProbe]::IsChecked($appWindow, 119) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $true
    if ([WallpaperWindowProbe]::IsChecked($appWindow, 118) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not enable maximized pause during auto-change.' }
    $maxDuringRotationSaved = [WallpaperWindowProbe]::IsChecked($appWindow, 118) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).pause_on_maximized -eq $true
    $unchangedBeforeRotation = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $initialProfileKept = $unchangedBeforeRotation.Count -eq 1 -and $unchangedBeforeRotation[0].ProcessId -eq $stableHostPid -and $unchangedBeforeRotation[0].CommandLine -notmatch '(?:^|\s)--fast-rendering(?:\s|$)' -and $unchangedBeforeRotation[0].CommandLine -notmatch '(?:^|\s)--pause-when-maximized(?:\s|$)'
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $missingFixture)) { throw 'Could not edit the test selection.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 112)) { throw 'Pause button is unavailable.' }
    Start-Sleep -Seconds 7
    $pausedHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $pausedKept = $pausedHosts.Count -eq 1 -and $pausedHosts[0].ProcessId -eq $stableHostPid
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 112)) { throw 'Resume button is unavailable.' }
    $rotationCover = [System.Windows.Forms.Form]::new()
    $rotationCoverForeground = $false
    $fullscreenKept = $false
    try {
        $rotationCover.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::None
        $rotationCover.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $rotationCover.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $rotationCover.Opacity = 0.05
        $rotationCover.TopMost = $true
        $rotationCover.Show()
        $rotationCover.Activate()
        for ($i = 0; $i -lt 10 -and -not $rotationCoverForeground; $i++) {
            [void][WallpaperWindowProbe]::ActivateWithForegroundInput($rotationCover.Handle)
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 200
            $rotationCoverForeground = [WallpaperWindowProbe]::IsForeground($rotationCover.Handle)
        }
        for ($i = 0; $i -lt 14; $i++) {
            Start-Sleep -Milliseconds 500
            if (-not [WallpaperWindowProbe]::IsForeground($rotationCover.Handle)) { $rotationCoverForeground = $false }
        }
        $fullscreenHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $fullscreenKept = $fullscreenHosts.Count -eq 1 -and $fullscreenHosts[0].ProcessId -eq $stableHostPid
    } finally {
        $rotationCover.Close()
        $rotationCover.Dispose()
        [System.Windows.Forms.Application]::DoEvents()
        [void][WallpaperWindowProbe]::ShowAndActivate($appWindow)
    }
    $rotationApplied = $false
    $rotationSaved = $false
    for ($i = 0; $i -lt 70; $i++) {
        Start-Sleep -Milliseconds 500
        $autoHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $rotationApplied = $autoHosts.Count -eq 1 -and $autoHosts[0].CommandLine.Contains($fixture) -and $autoHosts[0].ProcessId -ne $stableHostPid
        if (Test-Path -LiteralPath $settingsPath) {
            $savedSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $rotationSaved = [string]::new([char[]]$savedSettings.media) -eq $fixture
        }
        if ($rotationApplied -and $rotationSaved) { break }
    }
    $editedKept = [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $missingFixture
    $rotationFast = $rotationApplied -and $autoHosts[0].CommandLine -match '(?:^|\s)--fast-rendering(?:\s|$)'
    $rotationMax = $rotationApplied -and $autoHosts[0].CommandLine -match '(?:^|\s)--pause-when-maximized(?:\s|$)' -and $savedSettings.pause_on_maximized -eq $true
    $rotationPlayers = if ($rotationApplied) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($autoHosts[0].ProcessId) AND Name='mpv.exe'") } else { @() }
    $rotationPlayerFast = $rotationPlayers.Count -eq 1 -and $rotationPlayers[0].CommandLine -match '(?:^|\s)--profile=fast(?:\s|$)'
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Could not disable fast rendering during auto-change.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 118)) { throw 'Could not disable maximized pause during auto-change.' }
    $afterFastToggle = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $fastPlayerKept = $rotationApplied -and $afterFastToggle.Count -eq 1 -and $afterFastToggle[0].ProcessId -eq $autoHosts[0].ProcessId -and $afterFastToggle[0].CommandLine -match '(?:^|\s)--fast-rendering(?:\s|$)' -and $afterFastToggle[0].CommandLine -match '(?:^|\s)--pause-when-maximized(?:\s|$)'
    $fastDisabledSaved = -not [WallpaperWindowProbe]::IsChecked($appWindow, 119) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $false
    $maxDisabledSaved = -not [WallpaperWindowProbe]::IsChecked($appWindow, 118) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).pause_on_maximized -eq $false
    Write-Output ('Auto-change preference check: fastEnabledSaved=' + $fastDuringRotationSaved + '; maxEnabledSaved=' + $maxDuringRotationSaved + '; initialPlayerKept=' + $initialProfileKept + '; nextHostFast=' + $rotationFast + '; nextHostMax=' + $rotationMax + '; nextPlayerFast=' + $rotationPlayerFast + '; fastDisabledSaved=' + $fastDisabledSaved + '; maxDisabledSaved=' + $maxDisabledSaved + '; oldPlayerKept=' + $fastPlayerKept)
    if (-not $fastDuringRotationSaved -or -not $maxDuringRotationSaved -or -not $initialProfileKept -or -not $rotationFast -or -not $rotationMax -or -not $rotationPlayerFast -or -not $fastDisabledSaved -or -not $maxDisabledSaved -or -not $fastPlayerKept) { throw 'Changed preferences did not apply to the next automatic replacement.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Could not disable auto-change.' }
    $disabled = -not [WallpaperWindowProbe]::IsChecked($appWindow, 122)
    $rotatedHostPid = if ($rotationApplied) { $autoHosts[0].ProcessId } else { 0 }
    Start-Sleep -Seconds 7
    $afterDisabled = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $disabledKept = $afterDisabled.Count -eq 1 -and $afterDisabled[0].ProcessId -eq $rotatedHostPid
    $targetChangeDisabled = $false
    if ([WallpaperWindowProbe]::MonitorCount($appWindow) -gt 1 -and [WallpaperWindowProbe]::ClickControl($appWindow, 122) -and [WallpaperWindowProbe]::IsChecked($appWindow, 122)) {
        if ([WallpaperWindowProbe]::SelectMonitor($appWindow, 1)) {
            $targetChangeDisabled = -not [WallpaperWindowProbe]::IsChecked($appWindow, 122)
            [void][WallpaperWindowProbe]::SelectMonitor($appWindow, 0)
        }
    }
    Write-Output ('Auto-change UI check: enabled=' + $rotationEnabled + '; pausedKept=' + $pausedKept + '; fullscreenForeground=' + $rotationCoverForeground + '; fullscreenKept=' + $fullscreenKept + '; applied=' + $rotationApplied + '; saved=' + $rotationSaved + '; editedFieldKept=' + $editedKept + '; disabled=' + $disabled + '; disabledKept=' + $disabledKept + '; targetChangeDisabled=' + $targetChangeDisabled)
    if (-not $rotationCoverForeground) { Write-Output 'INCONCLUSIVE: the auto-change fullscreen window did not retain foreground focus.' }
    if (-not $rotationEnabled -or -not $pausedKept -or ($rotationCoverForeground -and -not $fullscreenKept) -or -not $rotationApplied -or -not $rotationSaved -or -not $editedKept -or -not $disabled -or -not $disabledKept -or -not $targetChangeDisabled) {
        throw 'Auto-change did not follow its session, pause, or replacement rules.'
    }
    # The library now contains the running file, another valid file, and an invalid file.
    # Follow the selection across a successful change, a failure, and the next valid file.
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Could not start the rotation recovery check.' }
    $followedFirst = $false
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 250
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $followedFirst = $rotationHosts.Count -eq 1 -and $rotationHosts[0].CommandLine.Contains($secondFixture) -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $secondFixture
        if ($followedFirst) { break }
    }
    $validHostPid = if ($followedFirst) { $rotationHosts[0].ProcessId } else { 0 }
    $followedDefaultProfile = $followedFirst -and $rotationHosts[0].CommandLine -notmatch '(?:^|\s)--fast-rendering(?:\s|$)' -and $rotationHosts[0].CommandLine -notmatch '(?:^|\s)--pause-when-maximized(?:\s|$)'
    $failedFieldKept = $false
    for ($i = 0; $i -lt 100 -and $followedFirst; $i++) {
        Start-Sleep -Milliseconds 250
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $failedFieldKept = [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Player for' -and $rotationHosts.Count -eq 1 -and $rotationHosts[0].ProcessId -eq $validHostPid -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $secondFixture
        if ($failedFieldKept) { break }
    }
    $followedRecovery = $false
    for ($i = 0; $i -lt 100 -and $failedFieldKept; $i++) {
        Start-Sleep -Milliseconds 250
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $followedRecovery = $rotationHosts.Count -eq 1 -and $rotationHosts[0].CommandLine.Contains($fixture) -and $rotationHosts[0].ProcessId -ne $validHostPid -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $fixture
        if ($followedRecovery) { break }
    }
    $continuedPastBad = $false
    $returnedWithoutRetry = $false
    $repeatedFailure = $false
    for ($i = 0; $i -lt 140 -and $followedRecovery; $i++) {
        Start-Sleep -Milliseconds 250
        $repeatedFailure = $repeatedFailure -or [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Player for'
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        if ($rotationHosts.Count -ne 1) { continue }
        $rotationSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $rotationMedia = [string]::new([char[]]$rotationSettings.media)
        if ($rotationMedia -eq $secondFixture -and $rotationHosts[0].CommandLine.Contains($secondFixture)) { $continuedPastBad = $true }
        if ($continuedPastBad -and $rotationMedia -eq $fixture -and $rotationHosts[0].CommandLine.Contains($fixture)) { $returnedWithoutRetry = $true; break }
    }
    [void][WallpaperWindowProbe]::ClickControl($appWindow, 122)
    Write-Output ('Auto-change recovery check: firstFieldUpdated=' + $followedFirst + '; firstUsesDefault=' + $followedDefaultProfile + '; failedFieldKept=' + $failedFieldKept + '; nextFieldUpdated=' + $followedRecovery + '; continuedPastBad=' + $continuedPastBad + '; returnedWithoutRetry=' + $returnedWithoutRetry + '; repeatedFailure=' + $repeatedFailure)
    if (-not $followedFirst -or -not $followedDefaultProfile -or -not $failedFieldKept -or -not $followedRecovery -or -not $continuedPastBad -or -not $returnedWithoutRetry -or $repeatedFailure) { throw 'Auto-change did not recover or skipped a failed candidate incorrectly.' }
    # Add a third valid candidate; the shuffle order is session-specific and can
    # place the invalid candidate anywhere, so allow it to fail between changes.
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $importFirst) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 116) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        [WallpaperWindowProbe]::IsChecked($appWindow, 125) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 125) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Could not enable shuffled auto-change.' }
    $shuffleEnabled = [WallpaperWindowProbe]::IsChecked($appWindow, 122) -and [WallpaperWindowProbe]::IsChecked($appWindow, 125)
    $shuffleLocked = -not [WallpaperWindowProbe]::ControlEnabled($appWindow, 125)
    $shuffleSeen = [System.Collections.Generic.List[string]]::new()
    $lastShufflePid = $rotationHosts[0].ProcessId
    for ($i = 0; $i -lt 200 -and $shuffleSeen.Count -lt 2; $i++) {
        Start-Sleep -Milliseconds 250
        $shuffleHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        if ($shuffleHosts.Count -ne 1 -or $shuffleHosts[0].ProcessId -eq $lastShufflePid) { continue }
        $shuffleSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $shuffleMedia = [string]::new([char[]]$shuffleSettings.media)
        if (($shuffleMedia -eq $secondFixture -or $shuffleMedia -eq $importFirst -or $shuffleMedia -eq $fixture) -and $shuffleHosts[0].CommandLine.Contains($shuffleMedia)) {
            $shuffleSeen.Add($shuffleMedia)
            $lastShufflePid = $shuffleHosts[0].ProcessId
        }
    }
    [void][WallpaperWindowProbe]::ClickControl($appWindow, 122)
    $shuffleUnlocked = [WallpaperWindowProbe]::ControlEnabled($appWindow, 125)
    $shuffleUnique = $shuffleSeen.Count -eq 2 -and $shuffleSeen[0] -ne $shuffleSeen[1] -and $shuffleSeen -notcontains $fixture -and $shuffleSeen -contains $secondFixture -and $shuffleSeen -contains $importFirst
    Write-Output ('Shuffle UI check: enabled=' + $shuffleEnabled + '; locked=' + $shuffleLocked + '; uniqueChanges=' + $shuffleUnique + '; unlocked=' + $shuffleUnlocked)
    if (-not $shuffleEnabled -or -not $shuffleLocked -or -not $shuffleUnique -or -not $shuffleUnlocked) { throw 'Shuffled auto-change did not visit each other valid wallpaper.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 125) -or
        -not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 4) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 117) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not restore the rotation test setup.' }
    $shuffleRestored = $false
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $restoredSettings = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $shuffleRestored = $rotationHosts.Count -eq 1 -and $rotationHosts[0].CommandLine.Contains($fixture) -and [string]::new([char[]]$restoredSettings.media) -eq $fixture
        if ($shuffleRestored) { break }
    }
    if (-not $shuffleRestored) { throw 'Could not restore the wallpaper after the shuffle check.' }
    # Leave only the playing file and the invalid candidate; the playing host must not restart.
    if (-not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 2) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 117) -or
        -not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 1) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 117)) {
        throw 'Could not prepare the two-file auto-change check.'
    }
    $activePid = $rotationHosts[0].ProcessId
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Could not enable the two-file auto-change check.' }
    $activeKept = $true
    $fieldKept = $true
    $failureSeen = $false
    $stoppedAfterFailure = $false
    for ($i = 0; $i -lt 140; $i++) {
        Start-Sleep -Milliseconds 250
        $rotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $activeKept = $activeKept -and @($rotationHosts | Where-Object { $_.ProcessId -eq $activePid }).Count -eq 1
        $fieldKept = $fieldKept -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $fixture
        $statusText = [WallpaperWindowProbe]::ControlStatus($appWindow)
        $failureSeen = $failureSeen -or $statusText -match '^Player for'
        $stoppedAfterFailure = $failureSeen -and -not [WallpaperWindowProbe]::IsChecked($appWindow, 122) -and $statusText -match '^Auto-change stopped: no other available'
        if ($stoppedAfterFailure) { break }
    }
    Write-Output ('Auto-change exhausted-library check: failureSeen=' + $failureSeen + '; stopped=' + $stoppedAfterFailure + '; originalHostKept=' + $activeKept + '; fieldKept=' + $fieldKept)
    if (-not $failureSeen -or -not $stoppedAfterFailure -or -not $activeKept -or -not $fieldKept) { throw 'Auto-change restarted or lost the active wallpaper after exhausting candidates.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $badProject) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 116) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 122)) { throw 'Could not start rotation with an invalid project.' }
    $projectSkipped = $false
    $projectRotationStopped = $false
    for ($i = 0; $i -lt 160; $i++) {
        Start-Sleep -Milliseconds 250
        $statusText = [WallpaperWindowProbe]::ControlStatus($appWindow)
        $projectSkipped = $projectSkipped -or $statusText -match '^Auto-change skipped an unavailable or invalid project'
        $projectRotationStopped = $projectSkipped -and -not [WallpaperWindowProbe]::IsChecked($appWindow, 122)
        if ($projectRotationStopped) { break }
    }
    $projectRotationHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if (-not $projectSkipped -or -not $projectRotationStopped -or $projectRotationHosts.Count -ne 1 -or
        $projectRotationHosts[0].ProcessId -ne $activePid -or -not [WallpaperWindowProbe]::SelectLibraryItem($appWindow, 2) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 117)) { throw 'Auto-change did not safely skip the invalid project.' }
    Write-Output 'Invalid project rotation check: skipped=True; originalHostKept=True'
    $savedBeforeImport = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $libraryBefore = @($savedBeforeImport.library | ForEach-Object { [string]::new([char[]]$_) })
    $beforeCancelHash = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $cancelFolder) -or
        -not [WallpaperWindowProbe]::StartAndCancelImport($appWindow)) { throw 'Could not request and cancel folder import.' }
    $cancelCompleted = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        $cancelCompleted = [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Folder import canceled; library was not changed.' -and
            [WallpaperWindowProbe]::ControlText($appWindow, 124) -eq 'Import folder' -and [WallpaperWindowProbe]::ControlEnabled($appWindow, 124)
        if ($cancelCompleted) { break }
    }
    $cancelKeptSettings = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $beforeCancelHash
    Write-Output ('Cancel folder import UI check: completed=' + $cancelCompleted + '; settingsUnchanged=' + $cancelKeptSettings)
    if (-not $cancelCompleted -or -not $cancelKeptSettings) { throw 'Canceled import changed settings or did not finish cleanly.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $importFolder) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 124)) { throw 'Folder import controls are unavailable.' }
    $imported = $false
    $preserved = $false
    $ignored = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 500
        $savedAfterImport = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $libraryAfter = @($savedAfterImport.library | ForEach-Object { [string]::new([char[]]$_) })
        $imported = $libraryAfter -contains $importFirst -and $libraryAfter -contains $importSecond
        $preserved = @($libraryBefore | Where-Object { $_ -notin $libraryAfter }).Count -eq 0
        $ignored = $libraryAfter -notcontains $importIgnored -and $libraryAfter -notcontains $importNestedFile
        if ($imported -and $preserved -and $ignored) { break }
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 124)) { throw 'Could not repeat the folder import.' }
    $duplicatesReported = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 500
        $duplicatesReported = [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^No new supported files added; 2 duplicate'
        if ($duplicatesReported) { break }
    }
    $savedAfterRepeat = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $noDuplicateEntries = @($savedAfterRepeat.library).Count -eq $libraryAfter.Count
    Write-Output ('Folder import UI check: imported=' + $imported + '; previousKept=' + $preserved + '; ignoredAndNestedSkipped=' + $ignored + '; duplicatesReported=' + $duplicatesReported + '; noDuplicateEntries=' + $noDuplicateEntries)
    if (-not $imported -or -not $preserved -or -not $ignored -or -not $duplicatesReported -or -not $noDuplicateEntries) { throw 'Folder import did not preserve and merge the expected library entries.' }
    if ([WallpaperWindowProbe]::IsChecked($appWindow, 135) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 135) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 124)) { throw 'Could not enable recursive folder import.' }
    $recursiveImported = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 500
        $recursiveSaved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $recursiveLibrary = @($recursiveSaved.library | ForEach-Object { [string]::new([char[]]$_) })
        $recursiveImported = $recursiveLibrary -contains $importNestedFile -and @($libraryAfter | Where-Object { $_ -notin $recursiveLibrary }).Count -eq 0
        if ($recursiveImported) { break }
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 135)) { throw 'Could not restore direct folder import.' }
    Write-Output ('Recursive folder import UI check: nestedImported=' + $recursiveImported)
    if (-not $recursiveImported) { throw 'Recursive import did not add the nested file while retaining the library.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $secondFixture)) { throw 'Could not restore the test selection.' }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 124)) { throw 'Could not open the folder picker.' }
    $folderDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $folderDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $folderDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    $pickerOpened = $folderDialog -ne [IntPtr]::Zero
    if ($pickerOpened) { [void][WallpaperWindowProbe]::CloseDialog($folderDialog) }
    for ($i = 0; $i -lt 40 -and [WallpaperWindowProbe]::WindowExists($folderDialog); $i++) { Start-Sleep -Milliseconds 250 }
    $pickerClosed = $pickerOpened -and -not [WallpaperWindowProbe]::WindowExists($folderDialog)
    Write-Output ('Folder picker UI check: opened=' + $pickerOpened + '; cancelled=' + $pickerClosed)
    if (-not $pickerOpened -or -not $pickerClosed) { throw 'Folder picker did not open and cancel.' }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 124)) { throw 'Could not reopen the folder picker.' }
    $selectedDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $selectedDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $selectedDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    $pickerAccepted = $false
    $pickerImported = $false
    try {
        if ($selectedDialog -ne [IntPtr]::Zero) { $pickerAccepted = [WallpaperWindowProbe]::ChoosePickerPath($selectedDialog, $pickerFolder) }
        for ($i = 0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 500
            if (Test-Path -LiteralPath $settingsPath) {
                $savedAfterPicker = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
                $pickerLibrary = @($savedAfterPicker.library | ForEach-Object { [string]::new([char[]]$_) })
                $pickerImported = $pickerLibrary -contains $pickerFile
            }
            if ($pickerImported) { break }
        }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($selectedDialog)) { [void][WallpaperWindowProbe]::CloseDialog($selectedDialog) }
    }
    Write-Output ('Folder picker selection check: accepted=' + $pickerAccepted + '; imported=' + $pickerImported)
    if (-not $pickerAccepted -or -not $pickerImported) { throw 'Folder selected in the picker was not imported.' }
    [void][WallpaperWindowProbe]::HideControl($appWindow)
    $stoppingHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if ($stoppingHosts.Count -ne 1) { throw 'Expected one wallpaper host before Stop all.' }
    $stoppingPlayers = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($stoppingHosts[0].ProcessId) AND Name='mpv.exe'")
    if ($stoppingPlayers.Count -ne 1) { throw 'Expected one player before Stop all.' }
    $stoppingIds = @([int]$stoppingHosts[0].ProcessId, [int]$stoppingPlayers[0].ProcessId)
    $stopTimer = [System.Diagnostics.Stopwatch]::StartNew()
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 108)) { throw 'Stop all button is unavailable.' }
    $stopTimer.Stop()
    $stopRequested = [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Stop requested for all wallpapers.'
    $processesGone = $false
    for ($i = 0; $i -lt 40; $i++) {
        $remainingProcesses = @(Get-Process -Id $stoppingIds -ErrorAction SilentlyContinue)
        if ($remainingProcesses.Count -eq 0) { $processesGone = $true; break }
        Start-Sleep -Milliseconds 250
    }
    Write-Output ('Stop process cleanup check: requestReported=' + $stopRequested + '; hostAndPlayerExited=' + $processesGone + '; clickMs=' + $stopTimer.ElapsedMilliseconds)
    if (-not $stopRequested -or -not $processesGone) { throw 'Stop all did not request termination and clean up the test process tree.' }
    Start-Sleep -Seconds 2
    $guiAfterStop = Get-SampledColors
    Write-Output ('MP4 control window visual check: sequence=' + $guiSequence + '; afterStopRGB=' + $guiAfterStop.Center + '; baselineRGB=' + $baseline.Center + '; magenta=' + $guiAfterStop.Magenta + '; green=' + $guiAfterStop.Green)
    if ($guiSequence -match 'MGM|GMG') {
        Write-Output 'OBSERVED: control window started alternating frames on the isolated desktop.'
    } else {
        Write-Output 'INCONCLUSIVE: control window did not establish alternating frames on the isolated desktop.'
    }
    if ($canAssertVisual -and $guiSequence -notmatch 'MGM|GMG') {
        throw 'Control window did not render alternating frames despite working visual controls.'
    }
    if ($canAssertVisual -and $guiSequence -notmatch 'MGMGMG|GMGMGM') {
        throw 'The one-second MP4 did not show enough alternating frames to establish repeated looping.'
    }
    if ($canAssertVisual -and ($pausedFrames -notmatch '^(M{7}|G{7})$' -or $resumedSequence -notmatch 'MGM|GMG')) {
        throw 'Control window did not pause and resume the visible animation.'
    }
    if ($canAssertVisual -and $fullscreenForeground -and $fullscreenProbe -eq 'Some(true)' -and
        ($autoPausedFrames -notmatch '^(M{7}|G{7})$' -or $autoResumedSequence -notmatch 'MGM|GMG')) {
        throw 'Wallpaper did not pause for and resume after the full-screen foreground window.'
    }
    if ($canAssertVisual -and ($guiAfterStop.Magenta -gt ($baseline.Magenta + 100) -or
        $guiAfterStop.Green -gt ($baseline.Green + 100))) {
        throw 'Synthetic wallpaper colors remained after Stop all.'
    }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoFixture)) { throw 'Could not select the MP4 for the fast profile comparison.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 119)) { throw 'Fast rendering option is unavailable.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 120, '25')) { throw 'Volume field is unavailable.' }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Start button is unavailable.' }
    $fastGuiSequence = ''
    $fastHostArgument = $false
    $fastPlayerArgument = $false
    $playerVolume = $false
    $fastRunningStart = $null
    $fastRunningEnd = $null
    for ($i = 0; $i -lt 15; $i++) {
        Start-Sleep -Milliseconds 700
        $colors = Get-SampledColors
        $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
            elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
            else { '' }
        if ($frame -and ($fastGuiSequence.Length -eq 0 -or $fastGuiSequence[$fastGuiSequence.Length - 1] -ne $frame[0])) { $fastGuiSequence += $frame }
        if ($i -eq 2) { $fastRunningStart = Get-PlaybackSample $app.Id }
        if ($i -eq 12) { $fastRunningEnd = Get-PlaybackSample $app.Id }
        if ($i -eq 8) {
            $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
            if ($hosts.Count -eq 1) {
                $fastHostArgument = $hosts[0].CommandLine -match '(?:^|\s)--fast-rendering(?:\s|$)'
                $players = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($hosts[0].ProcessId) AND Name='mpv.exe'")
                if ($players.Count -eq 1) {
                    $fastPlayerArgument = $players[0].CommandLine -match '(?:^|\s)--profile=fast(?:\s|$)'
                    $playerVolume = $players[0].CommandLine -match '(?:^|\s)--volume=25(?:\s|$)' -and $players[0].CommandLine -notmatch '(?:^|\s)--audio=no(?:\s|$)'
                }
            }
        }
    }
    Write-PlaybackSample 'fast MP4' $fastRunningStart $fastRunningEnd
    $settingsPath = Join-Path $work 'control-settings/RustLiveWallpaper/settings.json'
    $fastSaved = (Test-Path -LiteralPath $settingsPath) -and ((Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $true)
    $volumeSaved = (Test-Path -LiteralPath $settingsPath) -and ((Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).audio_volume -eq 25)
    Write-Output ('Fast rendering UI check: sequence=' + $fastGuiSequence + '; hostFlag=' + $fastHostArgument + '; playerProfile=' + $fastPlayerArgument + '; saved=' + $fastSaved + '; playerVolume25=' + $playerVolume + '; volumeSaved=' + $volumeSaved)
    if ($canAssertVisual -and ($fastGuiSequence -notmatch 'MGM|GMG' -or -not $fastHostArgument -or -not $fastPlayerArgument -or -not $fastSaved -or -not $playerVolume -or -not $volumeSaved)) {
        throw 'Fast rendering or audio volume was not applied, saved, and visibly animated.'
    }
    $trayInitiallyRegistered = [WallpaperWindowProbe]::TrayRegistered($appWindow)
    if ($trayInitiallyRegistered) {
        [void][WallpaperWindowProbe]::ShowAndActivate($appWindow)
        if (-not [WallpaperWindowProbe]::ControlVisible($appWindow) -or -not [WallpaperWindowProbe]::CloseControl($appWindow)) { throw 'Could not close the visible control window.' }
        for ($i = 0; $i -lt 20 -and [WallpaperWindowProbe]::ControlVisible($appWindow); $i++) { Start-Sleep -Milliseconds 100 }
        $hiddenToTray = -not [WallpaperWindowProbe]::ControlVisible($appWindow) -and -not $app.HasExited
        $traySequence = ''
        for ($i = 0; $i -lt 8; $i++) {
            Start-Sleep -Milliseconds 700
            $colors = Get-SampledColors
            $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                else { '' }
            if ($frame -and ($traySequence.Length -eq 0 -or $traySequence[$traySequence.Length - 1] -ne $frame[0])) { $traySequence += $frame }
        }
        if (-not [WallpaperWindowProbe]::OpenFromTrayCallback($appWindow)) { throw 'Could not send the tray callback.' }
        for ($i = 0; $i -lt 20 -and -not [WallpaperWindowProbe]::ControlVisible($appWindow); $i++) { Start-Sleep -Milliseconds 100 }
        $reopened = [WallpaperWindowProbe]::ControlVisible($appWindow) -and -not $app.HasExited
        Write-Output ('Tray callback check: registered=True; hidden=' + $hiddenToTray + '; sequence=' + $traySequence + '; reopened=' + $reopened)
        if (-not $hiddenToTray -or -not $reopened -or ($canAssertVisual -and $traySequence -notmatch 'MGM|GMG')) { throw 'Closing to the tray or reopening from its callback failed.' }
        [void][WallpaperWindowProbe]::HideControl($appWindow)
    } else {
        Write-Output 'INCONCLUSIVE: the notification icon rectangle was unavailable; tray callback was not tested.'
    }
    # This entire script is guarded to run only on a disposable GitHub-hosted runner.
    # Restart only the verified Explorer process that owns this session's shell window.
    $oldShellPid = [WallpaperWindowProbe]::ShellProcessId()
    $shell = if ($oldShellPid -ne 0) { Get-Process -Id $oldShellPid -ErrorAction SilentlyContinue } else { $null }
    $expectedExplorer = Join-Path $env:WINDIR 'explorer.exe'
    if ($null -eq $shell -or $shell.SessionId -ne (Get-Process -Id $PID).SessionId -or
        $shell.Path -ine $expectedExplorer) {
        Write-Output 'INCONCLUSIVE: isolated runner shell process could not be verified for restart.'
    } else {
        $shellRestarted = $false
        try {
            Stop-Process -Id $oldShellPid -Force -ErrorAction Stop
            if (-not $shell.WaitForExit(10000)) { throw 'Isolated runner Explorer did not exit.' }
            if ([WallpaperWindowProbe]::ShellProcessId() -eq 0) {
                Start-Process -FilePath $expectedExplorer | Out-Null
            }
            $newShellPid = 0
            for ($i = 0; $i -lt 40; $i++) {
                Start-Sleep -Milliseconds 500
                $newShellPid = [WallpaperWindowProbe]::ShellProcessId()
                if ($newShellPid -ne 0 -and $newShellPid -ne $oldShellPid) { break }
            }
            $shellRestarted = $newShellPid -ne 0 -and $newShellPid -ne $oldShellPid
            $recoverySequence = ''
            if ($shellRestarted) {
                [void][WallpaperWindowProbe]::HideTerminalAt(200, 125)
                for ($i = 0; $i -lt 25; $i++) {
                    Start-Sleep -Milliseconds 700
                    if ([WallpaperWindowProbe]::CloseShellFolderAt(200, 125, $newShellPid)) {
                        Write-Output 'Closed the restarted isolated shell folder covering the sample.'
                        Start-Sleep -Milliseconds 500
                    }
                    $colors = Get-SampledColors
                    $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                        elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                        else { '' }
                    if ($frame -and ($recoverySequence.Length -eq 0 -or $recoverySequence[$recoverySequence.Length - 1] -ne $frame[0])) { $recoverySequence += $frame }
                }
            }
            $remainingHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
            $sameHost = $hosts.Count -eq 1 -and $remainingHosts.Count -eq 1 -and $hosts[0].ProcessId -eq $remainingHosts[0].ProcessId
            $trayRestored = $false
            if ($shellRestarted -and $trayInitiallyRegistered) {
                for ($i = 0; $i -lt 40 -and -not $trayRestored; $i++) {
                    $trayRestored = [WallpaperWindowProbe]::TrayRegistered($appWindow)
                    if (-not $trayRestored) { Start-Sleep -Milliseconds 500 }
                }
                Write-Output ('Tray registration after Explorer restart: ' + $trayRestored)
                if (-not $trayRestored) { throw 'Tray icon did not return after the isolated Explorer restart.' }
            }
            $recoveryPoint = [WallpaperWindowProbe]::PointChain(200, 125)
            Write-Output ('Explorer restart check: oldPID=' + $oldShellPid + '; newPID=' + $newShellPid + '; restarted=' + $shellRestarted + '; sameHost=' + $sameHost + '; sequence=' + $recoverySequence + '; point=' + $recoveryPoint + '; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow))
            if ($canAssertVisual -and $shellRestarted -and $recoveryPoint -match 'SHELLDLL_DefView' -and
                (-not $sameHost -or $recoverySequence -notmatch 'MGM|GMG')) {
                throw 'Wallpaper did not recover after the isolated Explorer restart.'
            }
        } finally {
            if ([WallpaperWindowProbe]::ShellProcessId() -eq 0) { Start-Process -FilePath $expectedExplorer | Out-Null }
        }
    }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 136)) { throw 'Could not create video project.' }
    $created = $false
    for ($i = 0; $i -lt 40 -and -not $created; $i++) {
        Start-Sleep -Milliseconds 250
        $created = [WallpaperWindowProbe]::ControlEnabled($appWindow, 136) -and
            (Test-Path -LiteralPath $videoProject) -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $videoProject
    }
    if (-not $created) { throw 'Created project was not selected.' }
    $createdProject = Get-Content -Raw -LiteralPath $videoProject | ConvertFrom-Json
    if ($createdProject.version -ne 1 -or $createdProject.source -ne 'animation.gif') { throw 'Created project descriptor has the wrong source.' }
    $createdHash = (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 136)) { throw 'Could not request duplicate project creation.' }
    $duplicateRejected = $false
    for ($i = 0; $i -lt 40 -and -not $duplicateRejected; $i++) {
        Start-Sleep -Milliseconds 250
        $duplicateRejected = [WallpaperWindowProbe]::ControlEnabled($appWindow, 136) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^A project with that name already exists'
    }
    if (-not $duplicateRejected -or (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash -ne $createdHash -or
        @(Get-ChildItem -LiteralPath $work -Filter '.rlwp-*.tmp' -Force).Count -ne 0) { throw 'Creating a duplicate project changed an existing file or left a temporary file.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoProject) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 137)) { throw 'Could not load project in the editor.' }
    $editorLoaded = $false
    for ($i = 0; $i -lt 40 -and -not $editorLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $editorLoaded = [WallpaperWindowProbe]::ControlEnabled($appWindow, 137) -and
            [WallpaperWindowProbe]::ControlText($appWindow, 138) -eq 'animation' -and
            [WallpaperWindowProbe]::ControlText($appWindow, 139) -eq 'animation.gif'
    }
    if (-not $editorLoaded) { throw 'Project fields did not load in the editor.' }
    $assetPickerSettings = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    $assetCases = @(
        @{ Path=$exportExtra; Status='Added file to the asset list. Save a copy to keep it.' },
        @{ Path=$exportExtra; Status='That file is already the source or is listed as an asset.' },
        @{ Path=$fixture; Status='That file is already the source or is listed as an asset.' },
        @{ Path=$videoFixture; Status='Selected file must be inside the project folder.' }
    )
    foreach ($assetCase in $assetCases) {
        if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 145)) { throw 'Could not open the project asset picker.' }
        $assetDialog = [IntPtr]::Zero
        for ($i = 0; $i -lt 40 -and $assetDialog -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 250
            $assetDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
        }
        try {
            if ($assetDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChooseFilePickerPath($assetDialog, $assetCase.Path)) {
                throw 'Could not select a project asset fixture.'
            }
            $assetChecked = $false
            for ($i = 0; $i -lt 80 -and -not $assetChecked; $i++) {
                Start-Sleep -Milliseconds 250
                $assetChecked = [WallpaperWindowProbe]::ControlEnabled($appWindow, 145) -and
                    [WallpaperWindowProbe]::ControlStatus($appWindow) -eq $assetCase.Status
            }
            if (-not $assetChecked -or [WallpaperWindowProbe]::ControlText($appWindow, 142) -ne 'export-extra.txt') {
                throw ('Project asset picker did not preserve the expected list; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow))
            }
        } finally {
            if ([WallpaperWindowProbe]::WindowExists($assetDialog)) { [void][WallpaperWindowProbe]::CloseDialog($assetDialog) }
        }
    }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 145)) { throw 'Could not open the project asset picker for cancellation.' }
    $assetCancelDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $assetCancelDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $assetCancelDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    if ($assetCancelDialog -eq [IntPtr]::Zero) { throw 'Project asset picker did not open for cancellation.' }
    [void][WallpaperWindowProbe]::CloseDialog($assetCancelDialog)
    $assetPickerCanceled = $false
    for ($i = 0; $i -lt 40 -and -not $assetPickerCanceled; $i++) {
        Start-Sleep -Milliseconds 250
        $assetPickerCanceled = -not [WallpaperWindowProbe]::WindowExists($assetCancelDialog) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'No project file was selected.'
    }
    if (-not $assetPickerCanceled -or [WallpaperWindowProbe]::ControlText($appWindow, 142) -ne 'export-extra.txt' -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $assetPickerSettings) {
        throw 'Project asset picker cancellation changed the list or saved settings.'
    }
    Write-Output 'Project asset picker: added=True; duplicateSkipped=True; outsideRejected=True; canceled=True; listAndSettingsKept=True'
    $layerOutputParent = Join-Path $work 'layered-ui-output'
    [IO.Directory]::CreateDirectory($layerOutputParent) | Out-Null
    $layerSettingsBefore = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    $layerHostsBefore = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $scalingFixture) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '101') -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 147)) { throw 'Could not check layered scene opacity validation.' }
    if ([WallpaperWindowProbe]::ControlStatus($appWindow) -ne 'Overlay opacity must be an integer from 0 to 100.') { throw 'Invalid layered scene opacity was not rejected.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '35') -or
        -not [WallpaperWindowProbe]::PostControlClick($appWindow, 147)) { throw 'Could not open layered scene image picker.' }
    $layerDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $layerDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $layerDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow) }
    if ($layerDialog -eq [IntPtr]::Zero) { throw 'Layered scene image picker did not open.' }
    [void][WallpaperWindowProbe]::CloseDialog($layerDialog)
    for ($i = 0; $i -lt 40 -and [WallpaperWindowProbe]::WindowExists($layerDialog); $i++) { Start-Sleep -Milliseconds 250 }
    if ([WallpaperWindowProbe]::ControlStatus($appWindow) -ne 'Layered scene creation canceled; no overlay selected.' -or
        [WallpaperWindowProbe]::ControlText($appWindow, 102) -ne $scalingFixture) { throw 'Canceling layered scene creation changed the selection.' }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 147)) { throw 'Could not reopen layered scene image picker.' }
    $layerDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $layerDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $layerDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow) }
    if ($layerDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChooseFilePickerPath($layerDialog, $fixture)) { throw 'Could not select layered scene overlay.' }
    $parentDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $parentDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        if ([WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Choose a parent folder for the new scene.') { $parentDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow) }
    }
    if ($parentDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChoosePickerPath($parentDialog, $layerOutputParent)) { throw 'Could not select the layered scene destination.' }
    $createdLayerProject = Join-Path $layerOutputParent 'Layered scene 1/project.rlwp'
    $layerCreated = $false
    for ($i = 0; $i -lt 120 -and -not $layerCreated; $i++) {
        Start-Sleep -Milliseconds 250
        $layerCreated = [IO.File]::Exists($createdLayerProject) -and [WallpaperWindowProbe]::ControlEnabled($appWindow, 147) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Created project '
    }
    if (-not $layerCreated) { throw ('Layered scene creation did not complete: ' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    $layerDescriptor = Get-Content -Raw -LiteralPath $createdLayerProject | ConvertFrom-Json
    $layerHtml = Get-Content -Raw -LiteralPath (Join-Path (Split-Path $createdLayerProject) 'scene.html')
    $layerSelected = [IO.Path]::GetFullPath([WallpaperWindowProbe]::ControlText($appWindow, 102).Replace('\\?\', '')) -eq [IO.Path]::GetFullPath($createdLayerProject)
    $layerHostsAfter = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    $layerKeptPlayback = $layerHostsBefore -eq $layerHostsAfter -and (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $layerSettingsBefore
    Write-Output ('Layered scene control creation: selected=' + $layerSelected + '; opacity=' + ($layerHtml -match 'opacity:35%') + '; assets=' + @($layerDescriptor.assets).Count + '; playbackAndSettingsKept=' + $layerKeptPlayback)
    if (-not $layerSelected -or $layerHtml -notmatch 'opacity:35%' -or @($layerDescriptor.assets).Count -ne 2 -or -not $layerKeptPlayback) { throw 'Layered scene creation changed playback or produced an invalid project.' }
    $originalLayerHash = (Get-FileHash -LiteralPath $createdLayerProject -Algorithm SHA256).Hash
    $originalLayerHtmlHash = (Get-FileHash -LiteralPath (Join-Path (Split-Path $createdLayerProject) 'scene.html') -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '88') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 149)) { throw 'Could not load layered scene opacity.' }
    $opacityLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $opacityLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $opacityLoaded = [WallpaperWindowProbe]::ControlEnabled($appWindow, 149) -and [WallpaperWindowProbe]::ControlText($appWindow, 148) -eq '35' -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Layer settings loaded'
    }
    if (-not $opacityLoaded -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '70') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 150)) { throw 'Could not save an edited layered scene.' }
    $editedLayerProject = Join-Path $layerOutputParent 'Layered scene 2/project.rlwp'
    $layerEdited = $false
    for ($i = 0; $i -lt 120 -and -not $layerEdited; $i++) {
        Start-Sleep -Milliseconds 250
        $layerEdited = [IO.File]::Exists($editedLayerProject) -and [WallpaperWindowProbe]::ControlEnabled($appWindow, 150) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Created project '
    }
    if (-not $layerEdited) { throw ('Layered scene copy did not complete: ' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    $editedLayerHtml = Get-Content -Raw -LiteralPath (Join-Path (Split-Path $editedLayerProject) 'scene.html')
    $editedLayerSelected = [IO.Path]::GetFullPath([WallpaperWindowProbe]::ControlText($appWindow, 102).Replace('\\?\', '')) -eq [IO.Path]::GetFullPath($editedLayerProject)
    $originalLayerKept = (Get-FileHash -LiteralPath $createdLayerProject -Algorithm SHA256).Hash -eq $originalLayerHash -and
        (Get-FileHash -LiteralPath (Join-Path (Split-Path $createdLayerProject) 'scene.html') -Algorithm SHA256).Hash -eq $originalLayerHtmlHash
    $layerHostsAfterEdit = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    $layerEditKeptPlayback = $layerHostsBefore -eq $layerHostsAfterEdit -and (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $layerSettingsBefore
    Write-Output ('Layered scene opacity edit: loaded=' + $opacityLoaded + '; updated=' + ($editedLayerHtml -match 'opacity:70%') + '; selected=' + $editedLayerSelected + '; originalKept=' + $originalLayerKept + '; playbackAndSettingsKept=' + $layerEditKeptPlayback)
    if ($editedLayerHtml -notmatch 'opacity:70%' -or -not $editedLayerSelected -or -not $originalLayerKept -or -not $layerEditKeptPlayback) { throw 'Editing layered scene opacity changed the original or playback.' }
    $replacementSourceHash = (Get-FileHash -LiteralPath $editedLayerProject -Algorithm SHA256).Hash
    $replacementSourceHtmlHash = (Get-FileHash -LiteralPath (Join-Path (Split-Path $editedLayerProject) 'scene.html') -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '12')) { throw 'Could not set an unsaved opacity before replacing layers.' }
    $beforeReplaceSelection = [WallpaperWindowProbe]::ControlText($appWindow, 102)
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 152)) { throw 'Could not open replacement image picker.' }
    $replacementDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $replacementDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $replacementDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow) }
    if ($replacementDialog -eq [IntPtr]::Zero) { throw 'Replacement image picker did not open.' }
    [void][WallpaperWindowProbe]::CloseDialog($replacementDialog)
    for ($i = 0; $i -lt 40 -and [WallpaperWindowProbe]::WindowExists($replacementDialog); $i++) { Start-Sleep -Milliseconds 250 }
    if ([WallpaperWindowProbe]::ControlStatus($appWindow) -ne 'Layer replacement canceled; no image selected.' -or [WallpaperWindowProbe]::ControlText($appWindow, 102) -ne $beforeReplaceSelection) { throw 'Canceling layer replacement changed the selection.' }
    $replaceCases = @(
        @{ Control=152; Image=$scalingFixture; Number=3; File='overlay.png'; Other='base.png'; OtherImage=$scalingFixture },
        @{ Control=151; Image=$fixture; Number=4; File='base.gif'; Other='overlay.png'; OtherImage=$scalingFixture }
    )
    foreach ($case in $replaceCases) {
        if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, $case.Control)) { throw 'Could not open layer replacement picker.' }
        $replacementDialog = [IntPtr]::Zero
        for ($i = 0; $i -lt 40 -and $replacementDialog -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $replacementDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow) }
        if ($replacementDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChooseFilePickerPath($replacementDialog, $case.Image)) { throw 'Could not select a replacement layer image.' }
        $replacedFolder = Join-Path $layerOutputParent ('Layered scene ' + $case.Number)
        $replacedProject = Join-Path $replacedFolder 'project.rlwp'
        $replacementReady = $false
        for ($i = 0; $i -lt 120 -and -not $replacementReady; $i++) {
            Start-Sleep -Milliseconds 250
            $replacementReady = [IO.File]::Exists($replacedProject) -and [WallpaperWindowProbe]::ControlEnabled($appWindow, $case.Control) -and [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Created project '
        }
        if (-not $replacementReady) { throw ('Layer replacement did not complete: ' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
        $replacementSelected = [IO.Path]::GetFullPath([WallpaperWindowProbe]::ControlText($appWindow, 102).Replace('\\?\', '')) -eq [IO.Path]::GetFullPath($replacedProject)
        $replacedHtml = Get-Content -Raw -LiteralPath (Join-Path $replacedFolder 'scene.html')
        if (-not $replacementSelected -or $replacedHtml -notmatch 'opacity:70%' -or
            (Get-FileHash -LiteralPath (Join-Path $replacedFolder $case.File) -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $case.Image -Algorithm SHA256).Hash -or
            (Get-FileHash -LiteralPath (Join-Path $replacedFolder $case.Other) -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $case.OtherImage -Algorithm SHA256).Hash) { throw 'Layer replacement did not preserve the intended image or opacity.' }
    }
    $replaceHostsAfter = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    $replacementKeptOriginal = (Get-FileHash -LiteralPath $createdLayerProject -Algorithm SHA256).Hash -eq $originalLayerHash -and (Get-FileHash -LiteralPath (Join-Path (Split-Path $createdLayerProject) 'scene.html') -Algorithm SHA256).Hash -eq $originalLayerHtmlHash -and
        (Get-FileHash -LiteralPath $editedLayerProject -Algorithm SHA256).Hash -eq $replacementSourceHash -and (Get-FileHash -LiteralPath (Join-Path (Split-Path $editedLayerProject) 'scene.html') -Algorithm SHA256).Hash -eq $replacementSourceHtmlHash
    $replacementKeptPlayback = $replaceHostsAfter -eq $layerHostsBefore -and (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $layerSettingsBefore
    Write-Output ('Layer replacements: base=True; overlay=True; opacityKept=True; cancelKeptSelection=True; originalKept=' + $replacementKeptOriginal + '; playbackAndSettingsKept=' + $replacementKeptPlayback)
    if (-not $replacementKeptOriginal -or -not $replacementKeptPlayback) { throw 'Layer replacement changed original, playback, or settings.' }
    $swapSource = Join-Path $layerOutputParent 'Layered scene 4/project.rlwp'
    $swapSourceHash = (Get-FileHash -LiteralPath $swapSource -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 153)) { throw 'Could not request a swapped layer copy.' }
    $swapFolder = Join-Path $layerOutputParent 'Layered scene 5'
    $swapProject = Join-Path $swapFolder 'project.rlwp'
    $swapReady = $false
    for ($i = 0; $i -lt 120 -and -not $swapReady; $i++) {
        Start-Sleep -Milliseconds 250
        $swapReady = [IO.File]::Exists($swapProject) -and [WallpaperWindowProbe]::ControlEnabled($appWindow, 153) -and [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Created project '
    }
    if (-not $swapReady) { throw ('Layer swap did not complete: ' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    $swapHtml = Get-Content -Raw -LiteralPath (Join-Path $swapFolder 'scene.html')
    $swapSelected = [IO.Path]::GetFullPath([WallpaperWindowProbe]::ControlText($appWindow, 102).Replace('\\?\', '')) -eq [IO.Path]::GetFullPath($swapProject)
    $swapFiles = (Get-FileHash -LiteralPath (Join-Path $swapFolder 'base.png') -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $scalingFixture -Algorithm SHA256).Hash -and
        (Get-FileHash -LiteralPath (Join-Path $swapFolder 'overlay.gif') -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $fixture -Algorithm SHA256).Hash
    $swapSourceKept = (Get-FileHash -LiteralPath $swapSource -Algorithm SHA256).Hash -eq $swapSourceHash
    $swapHostsAfter = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    $swapKeptPlayback = $swapHostsAfter -eq $layerHostsBefore -and (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $layerSettingsBefore
    Write-Output ('Layer swap: selected=' + $swapSelected + '; filesSwapped=' + $swapFiles + '; opacityKept=' + ($swapHtml -match 'opacity:70%') + '; originalKept=' + $swapSourceKept + '; playbackAndSettingsKept=' + $swapKeptPlayback)
    if (-not $swapSelected -or -not $swapFiles -or $swapHtml -notmatch 'opacity:70%' -or -not $swapSourceKept -or -not $swapKeptPlayback) { throw 'Layer swap changed the original or produced an invalid copy.' }
    $beforeEffectHash = (Get-FileHash -LiteralPath $swapProject -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SelectCombo($appWindow, 154, 1) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 155)) { throw 'Could not save fade animation copy.' }
    $effectFolder = Join-Path $layerOutputParent 'Layered scene 6'
    $effectProject = Join-Path $effectFolder 'project.rlwp'
    $effectReady = $false
    for ($i = 0; $i -lt 120 -and -not $effectReady; $i++) {
        Start-Sleep -Milliseconds 250
        $effectReady = [IO.File]::Exists($effectProject) -and [WallpaperWindowProbe]::ControlEnabled($appWindow, 155) -and [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Created project '
    }
    if (-not $effectReady) { throw ('Fade animation copy did not complete: ' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    $effectHtml = Get-Content -Raw -LiteralPath (Join-Path $effectFolder 'scene.html')
    if (-not [WallpaperWindowProbe]::SelectCombo($appWindow, 154, 0) -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '5') -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 149)) { throw 'Could not load animated layer settings.' }
    $effectLoaded = $false
    for ($i = 0; $i -lt 80 -and -not $effectLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $effectLoaded = [WallpaperWindowProbe]::ControlEnabled($appWindow, 149) -and [WallpaperWindowProbe]::ControlText($appWindow, 148) -eq '70' -and
            [WallpaperWindowProbe]::ComboIndex($appWindow, 154) -eq 1 -and [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Layer settings loaded'
    }
    $effectSourceKept = (Get-FileHash -LiteralPath $swapProject -Algorithm SHA256).Hash -eq $beforeEffectHash
    $effectHostsAfter = @((Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'").ProcessId | Sort-Object) -join ','
    $effectPlaybackKept = $effectHostsAfter -eq $layerHostsBefore -and (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -eq $layerSettingsBefore
    Write-Output ('Layer fade effect: saved=' + ($effectHtml -match 'animation:rlwp-fade') + '; loaded=' + $effectLoaded + '; opacityKept=' + ($effectHtml -match 'opacity:70%') + '; originalKept=' + $effectSourceKept + '; playbackAndSettingsKept=' + $effectPlaybackKept)
    if ($effectHtml -notmatch 'animation:rlwp-fade' -or $effectHtml -notmatch 'opacity:70%' -or -not $effectLoaded -or -not $effectSourceKept -or -not $effectPlaybackKept) { throw 'Fade animation settings were not saved and loaded safely.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoProject) -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 148, '50') -or -not [WallpaperWindowProbe]::SelectCombo($appWindow, 154, 0)) { throw 'Could not restore fields after layered scene test.' }
    $beforeEditPreviewSettings = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    $beforeEditPreviewHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 139, 'animation-second.gif')) { throw 'Could not set an unsaved preview source.' }
    $cancelPreviewRequested = [WallpaperWindowProbe]::StartAndCancelProjectPreview($appWindow)
    $previewCanceled = $false
    $previewTooFast = $false
    for ($i = 0; $i -lt 80 -and -not $previewCanceled -and -not $previewTooFast; $i++) {
        Start-Sleep -Milliseconds 250
        $previewCanceled = [WallpaperWindowProbe]::ControlEnabled($appWindow, 146) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Preview request canceled.'
        $previewTooFast = [WallpaperWindowProbe]::ControlText($appWindow, 128) -eq 'Close preview'
    }
    if ($previewCanceled -and $cancelPreviewRequested) {
        if (@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -ne 0) { throw 'Canceled project preview started a player.' }
        Write-Output 'Project edit preview cancellation: canceled=True; noPreview=True'
    } elseif ($previewTooFast) {
        if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not close the completed preview.' }
        for ($i = 0; $i -lt 80 -and @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -ne 0; $i++) { Start-Sleep -Milliseconds 250 }
        if (@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -ne 0) { throw 'Completed project preview did not close.' }
        Write-Output 'INCONCLUSIVE: project preview completed before cancellation was processed.'
    } else {
        throw ('Project preview cancellation did not finish; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow))
    }
    $afterCancelPreviewHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if ($beforeEditPreviewHosts.Count -ne 1 -or $afterCancelPreviewHosts.Count -ne 1 -or
        $beforeEditPreviewHosts[0].ProcessId -ne $afterCancelPreviewHosts[0].ProcessId -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $beforeEditPreviewSettings -or
        (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash -ne $createdHash) {
        throw 'Project preview cancellation changed the wallpaper, settings, or project.'
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 146)) { throw 'Could not request preview of unsaved project edits.' }
    $editPreviewStarted = $false
    for ($i = 0; $i -lt 80 -and -not $editPreviewStarted; $i++) {
        Start-Sleep -Milliseconds 250
        $editPreviewChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
        $editPreviewStarted = $editPreviewChildren.Count -eq 1 -and
            $editPreviewChildren[0].CommandLine.Contains($secondFixture) -and
            $editPreviewChildren[0].CommandLine.Contains('--audio=no') -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Previewing unsaved project source'
    }
    if (-not $editPreviewStarted) { throw 'Preview did not use the unsaved project source without audio.' }
    $previewPid = $editPreviewChildren[0].ProcessId
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 146)) { throw 'Could not test an existing preview.' }
    $stillPreviewing = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
    $afterEditPreviewHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if ([WallpaperWindowProbe]::ControlStatus($appWindow) -ne 'Close the current preview before previewing project edits.' -or
        $stillPreviewing.Count -ne 1 -or $stillPreviewing[0].ProcessId -ne $previewPid -or
        $beforeEditPreviewHosts.Count -ne 1 -or $afterEditPreviewHosts.Count -ne 1 -or
        $beforeEditPreviewHosts[0].ProcessId -ne $afterEditPreviewHosts[0].ProcessId -or
        [WallpaperWindowProbe]::ControlText($appWindow, 102) -ne $videoProject -or
        [WallpaperWindowProbe]::ControlText($appWindow, 139) -ne 'animation-second.gif' -or
        (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash -ne $createdHash -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $beforeEditPreviewSettings) {
        throw 'Previewing project edits changed the active wallpaper, editor, project, or settings.'
    }
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not close the edited project preview.' }
    $editPreviewStopped = $false
    for ($i = 0; $i -lt 80 -and -not $editPreviewStopped; $i++) {
        Start-Sleep -Milliseconds 250
        $editPreviewStopped = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -eq 0
    }
    if (-not $editPreviewStopped -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 139, '../escape.gif') -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 146)) { throw 'Could not test an invalid preview source.' }
    $invalidPreviewRejected = $false
    for ($i = 0; $i -lt 40 -and -not $invalidPreviewRejected; $i++) {
        Start-Sleep -Milliseconds 250
        $invalidPreviewRejected = [WallpaperWindowProbe]::ControlEnabled($appWindow, 146) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match 'Project source must be a relative media path'
    }
    if (-not $invalidPreviewRejected -or @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'").Count -ne 0 -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 140)) { throw 'Invalid preview source was not rejected.' }
    Write-Output 'Project edit preview: unsavedSource=True; muted=True; existingPreviewKept=True; invalidRejected=True; wallpaperAndSettingsKept=True'
    $invalidRejected = $false
    for ($i = 0; $i -lt 40 -and -not $invalidRejected; $i++) {
        Start-Sleep -Milliseconds 250
        $invalidRejected = [WallpaperWindowProbe]::ControlEnabled($appWindow, 140) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match 'Project source'
    }
    if (-not $invalidRejected) { throw 'Editor accepted an invalid source.' }
    $editedProject = Join-Path $work 'animation.gif.edited-1.rlwp'
    if ((Test-Path -LiteralPath $editedProject) -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 138, 'Edited') -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 139, 'animation-second.gif') -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 140)) { throw 'Could not request edited project copy.' }
    $changedWhileSaving = -not [WallpaperWindowProbe]::ControlEnabled($appWindow, 140)
    if ($changedWhileSaving -and -not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture)) { throw 'Could not change selection while saving.' }
    $copySaved = $false
    for ($i = 0; $i -lt 40 -and -not $copySaved; $i++) {
        Start-Sleep -Milliseconds 250
        $copySaved = [WallpaperWindowProbe]::ControlEnabled($appWindow, 140) -and (Test-Path -LiteralPath $editedProject)
    }
    $selectionKept = $changedWhileSaving -and [WallpaperWindowProbe]::ControlText($appWindow, 102) -eq $fixture
    if (-not $copySaved -or ($changedWhileSaving -and -not $selectionKept) -or
        (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash -ne $createdHash) { throw 'Editor did not save a separate project copy or preserve the current selection.' }
    if (-not $changedWhileSaving) { Write-Output 'INCONCLUSIVE: save completed before the selection could be changed.' }
    $editedDescriptor = Get-Content -Raw -LiteralPath $editedProject | ConvertFrom-Json
    if ($editedDescriptor.version -ne 2 -or $editedDescriptor.title -ne 'Edited' -or $editedDescriptor.source -ne 'animation-second.gif' -or
        @($editedDescriptor.assets).Count -ne 1 -or $editedDescriptor.assets[0] -ne 'export-extra.txt') { throw 'Edited project did not retain its fields and assets.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $editedProject) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 137)) { throw 'Could not reload the edited project.' }
    $assetsRestored = $false
    for ($i = 0; $i -lt 40 -and -not $assetsRestored; $i++) {
        Start-Sleep -Milliseconds 250
        $assetsRestored = [WallpaperWindowProbe]::ControlEnabled($appWindow, 137) -and
            [WallpaperWindowProbe]::ControlText($appWindow, 138) -eq 'Edited' -and
            [WallpaperWindowProbe]::ControlText($appWindow, 142) -eq 'export-extra.txt'
    }
    if (-not $assetsRestored) { throw 'Edited project assets were not restored.' }
    Write-Output ('Project editor check: loaded=True; invalidRejected=True; separateCopy=True; assetsRestored=True; selectionChangedDuringSave=' + $changedWhileSaving + '; selectionKept=' + $selectionKept)
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 143)) { throw 'Could not check project files.' }
    $checkOkay = $false
    for ($i = 0; $i -lt 40 -and -not $checkOkay; $i++) {
        Start-Sleep -Milliseconds 250
        $checkOkay = [WallpaperWindowProbe]::ControlEnabled($appWindow, 143) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Opened 2 project file\(s\)'
    }
    if (-not $checkOkay -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 142, "export-extra.txt`r`nmissing-asset.txt") -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 143)) { throw 'Could not check a missing asset.' }
    $missingReported = $false
    for ($i = 0; $i -lt 40 -and -not $missingReported; $i++) {
        Start-Sleep -Milliseconds 250
        $missingReported = [WallpaperWindowProbe]::ControlEnabled($appWindow, 143) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^1 of 3 project file\(s\) unavailable: missing-asset.txt'
    }
    if (-not $missingReported -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 142, 'export-extra.txt')) { throw 'Missing project asset was not reported.' }
    Write-Output 'Project file check: accessible=True; missingReported=True'
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 141)) { throw 'Could not open project export.' }
    $exportDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $exportDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $exportDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    try {
        if ($exportDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChoosePickerPath($exportDialog, $exportParent)) { throw 'Could not select export folder.' }
        $exportedFolder = Join-Path $exportParent 'animation.gif.edited-1.export-1'
        $exportedProject = Join-Path $exportedFolder 'project.rlwp'
        $exportedMedia = Join-Path $exportedFolder 'animation-second.gif'
        $exported = $false
        for ($i = 0; $i -lt 80 -and -not $exported; $i++) {
            Start-Sleep -Milliseconds 250
            $exported = [WallpaperWindowProbe]::ControlEnabled($appWindow, 141) -and (Test-Path -LiteralPath $exportedProject) -and (Test-Path -LiteralPath $exportedMedia)
        }
        if (-not $exported -or -not (Test-Path -LiteralPath (Join-Path $exportedFolder 'export-extra.txt')) -or
            (Test-Path -LiteralPath (Join-Path $exportedFolder 'export-secret.txt')) -or
            @(Get-ChildItem -LiteralPath $exportedFolder -File -Recurse).Count -ne 3 -or
            (Get-FileHash -LiteralPath $videoProject -Algorithm SHA256).Hash -ne $createdHash) { throw 'Project export copied the wrong files or changed the original.' }
        $exportDescriptor = Get-Content -Raw -LiteralPath $exportedProject | ConvertFrom-Json
        if ($exportDescriptor.version -ne 2 -or $exportDescriptor.title -ne 'Edited' -or $exportDescriptor.source -ne 'animation-second.gif' -or @($exportDescriptor.assets).Count -ne 1 -or $exportDescriptor.assets[0] -ne 'export-extra.txt') { throw 'Exported descriptor did not retain edited fields and assets.' }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($exportDialog)) { [void][WallpaperWindowProbe]::CloseDialog($exportDialog) }
    }
    Write-Output 'Project export check: sourceAndListedAsset=True; unrelatedFileExcluded=True; originalKept=True'
    $libraryBeforeProjectImport = @((Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).library | ForEach-Object { [string]::new([char[]]$_) })
    $projectBeforeImportHash = (Get-FileHash -LiteralPath $exportedProject -Algorithm SHA256).Hash
    $hostsBeforeImport = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    $importReady = $false
    for ($i = 0; $i -lt 40 -and -not $importReady; $i++) {
        $importReady = [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) -and
            [WallpaperWindowProbe]::ControlText($appWindow, 144) -eq 'Import project folder...'
        if (-not $importReady) { Start-Sleep -Milliseconds 50 }
    }
    if (-not $importReady) { throw ('Project import button did not become ready; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    $beforePickerCancel = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not open project import picker for cancellation.' }
    $cancelPicker = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $cancelPicker -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $cancelPicker = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    if ($cancelPicker -eq [IntPtr]::Zero) { throw ('Project import picker did not open for cancellation; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow)) }
    [void][WallpaperWindowProbe]::CloseDialog($cancelPicker)
    $pickerCanceled = $false
    for ($i = 0; $i -lt 40 -and -not $pickerCanceled; $i++) {
        Start-Sleep -Milliseconds 250
        $pickerCanceled = -not [WallpaperWindowProbe]::WindowExists($cancelPicker) -and
            [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Project import canceled; no folder selected.'
    }
    if (-not $pickerCanceled -or (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $beforePickerCancel) {
        throw 'Canceling the project folder picker did not preserve the library.'
    }
    Write-Output 'Project picker cancellation: reported=True; libraryUnchanged=True'
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not open project import.' }
    $projectDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $projectDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $projectDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    try {
        if ($projectDialog -eq [IntPtr]::Zero) {
            throw ('Project import picker did not open; enabled=' + [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) + '; label=' + [WallpaperWindowProbe]::ControlText($appWindow, 144) + '; status=' + [WallpaperWindowProbe]::ControlStatus($appWindow))
        }
        if (-not [WallpaperWindowProbe]::ChoosePickerPath($projectDialog, $exportedFolder)) { throw 'Could not select project import folder.' }
        $projectImported = $false
        for ($i = 0; $i -lt 80 -and -not $projectImported; $i++) {
            Start-Sleep -Milliseconds 250
            $savedImport = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $importLibrary = @($savedImport.library | ForEach-Object { [string]::new([char[]]$_) })
            $projectImported = [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) -and $importLibrary -contains $exportedProject
        }
        $hostsAfterImport = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $priorEntriesKept = @($libraryBeforeProjectImport | Where-Object { $_ -notin $importLibrary }).Count -eq 0
        if (-not $projectImported -or -not $priorEntriesKept -or $importLibrary.Count -ne ($libraryBeforeProjectImport.Count + 1) -or
            $importLibrary -contains $exportedMedia -or $hostsBeforeImport.Count -ne 1 -or $hostsAfterImport.Count -ne 1 -or
            $hostsBeforeImport[0].ProcessId -ne $hostsAfterImport[0].ProcessId -or
            (Get-FileHash -LiteralPath $exportedProject -Algorithm SHA256).Hash -ne $projectBeforeImportHash) { throw 'Project import changed files, playback, or unrelated library entries.' }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($projectDialog)) { [void][WallpaperWindowProbe]::CloseDialog($projectDialog) }
    }
    $afterFirstProjectHash = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not reopen the same project folder.' }
    $duplicateProjectDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $duplicateProjectDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $duplicateProjectDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    try {
        if ($duplicateProjectDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChoosePickerPath($duplicateProjectDialog, $exportedFolder)) { throw 'Could not select the same project folder.' }
        $duplicateProjectReported = $false
        for ($i = 0; $i -lt 80 -and -not $duplicateProjectReported; $i++) {
            Start-Sleep -Milliseconds 250
            $duplicateProjectReported = [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) -and
                [WallpaperWindowProbe]::ControlStatus($appWindow) -match '^Project already in library'
        }
        if (-not $duplicateProjectReported -or (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $afterFirstProjectHash) { throw 'Repeated project import changed saved settings.' }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($duplicateProjectDialog)) { [void][WallpaperWindowProbe]::CloseDialog($duplicateProjectDialog) }
    }
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not reopen project import.' }
    $warningDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $warningDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $warningDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    try {
        if ($warningDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChoosePickerPath($warningDialog, $warningProjectFolder)) { throw 'Could not select project with missing asset.' }
        $warningImported = $false
        for ($i = 0; $i -lt 80 -and -not $warningImported; $i++) {
            Start-Sleep -Milliseconds 250
            $warningSaved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
            $warningLibrary = @($warningSaved.library | ForEach-Object { [string]::new([char[]]$_) })
            $warningImported = [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) -and $warningLibrary -contains $warningProject -and
                [WallpaperWindowProbe]::ControlStatus($appWindow) -match 'missing\.css'
        }
        if (-not $warningImported) { throw 'Import did not retain project with a missing-asset warning.' }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($warningDialog)) { [void][WallpaperWindowProbe]::CloseDialog($warningDialog) }
    }
    Write-Output 'Project import check: descriptorOnly=True; priorEntriesAndPlaybackKept=True; duplicateKept=True; missingAssetWarned=True'
    $beforeCancelProjectHash = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not open cancelable project import.' }
    $cancelProjectDialog = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $cancelProjectDialog -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $cancelProjectDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
    }
    try {
        if ($cancelProjectDialog -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ChoosePickerPath($cancelProjectDialog, $cancelProjectFolder)) { throw 'Could not select cancelable project folder.' }
        for ($i = 0; $i -lt 40 -and [WallpaperWindowProbe]::WindowExists($cancelProjectDialog); $i++) { Start-Sleep -Milliseconds 25 }
        $cancelButtonSeen = $false
        for ($i = 0; $i -lt 40 -and -not $cancelButtonSeen; $i++) {
            Start-Sleep -Milliseconds 25
            $cancelButtonSeen = [WallpaperWindowProbe]::ControlText($appWindow, 144) -eq 'Cancel project import'
        }
        if ($cancelButtonSeen) {
            if (-not [WallpaperWindowProbe]::PostControlClick($appWindow, 144)) { throw 'Could not request project import cancellation.' }
            $projectCancelDone = $false
            $cancelTooLate = $false
            for ($i = 0; $i -lt 40 -and -not $projectCancelDone -and -not $cancelTooLate; $i++) {
                Start-Sleep -Milliseconds 250
                $projectCancelDone = [WallpaperWindowProbe]::ControlEnabled($appWindow, 144) -and
                    [WallpaperWindowProbe]::ControlStatus($appWindow) -eq 'Project import canceled; library was not changed.'
                $afterCancelLibrary = @((Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).library | ForEach-Object { [string]::new([char[]]$_) })
                $unexpectedDialog = [WallpaperWindowProbe]::OwnedDialog($appWindow)
                if ($unexpectedDialog -ne [IntPtr]::Zero) {
                    [void][WallpaperWindowProbe]::CloseDialog($unexpectedDialog)
                    for ($j = 0; $j -lt 40 -and [WallpaperWindowProbe]::WindowExists($unexpectedDialog); $j++) { Start-Sleep -Milliseconds 25 }
                    $cancelTooLate = $true
                }
                $cancelTooLate = $cancelTooLate -or $afterCancelLibrary -contains $cancelProject
            }
            if ($projectCancelDone) {
                if ($afterCancelLibrary -contains $cancelProject -or
                    (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $beforeCancelProjectHash) { throw 'Canceled project import changed the library.' }
                Write-Output 'Project import cancellation: canceled=True; libraryUnchanged=True'
            } elseif ($cancelTooLate) {
                Write-Output 'INCONCLUSIVE: project import completed before cancellation was processed.'
            } else { throw 'Project import did not finish after cancellation.' }
        } else {
            Write-Output 'INCONCLUSIVE: project import completed before cancellation could be requested.'
        }
    } finally {
        if ([WallpaperWindowProbe]::WindowExists($cancelProjectDialog)) { [void][WallpaperWindowProbe]::CloseDialog($cancelProjectDialog) }
    }
    $videoProject = $exportedProject
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoProject) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not preview video project.' }
    $projectPreview = $false
    for ($i = 0; $i -lt 80 -and -not $projectPreview; $i++) {
        Start-Sleep -Milliseconds 250
        $previewChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
        $projectPreview = $previewChildren.Count -eq 1 -and $previewChildren[0].CommandLine.Contains($exportedMedia)
    }
    if (-not $projectPreview -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 128) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not start video project after preview.' }
    $projectReady = $false
    for ($i = 0; $i -lt 120 -and -not $projectReady; $i++) {
        Start-Sleep -Milliseconds 250
        $projectHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
        $projectSaved = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $projectMedia = [string]::new([char[]]$projectSaved.media)
        $projectReady = $projectHosts.Count -eq 1 -and $projectHosts[0].CommandLine.Contains($exportedMedia) -and $projectMedia -eq $videoProject
    }
    if (-not $projectReady) { throw 'Video project did not start and save its descriptor.' }
    $projectHash = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $badProject) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not test a broken video project.' }
    $afterBadProject = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if ($afterBadProject.Count -ne 1 -or $afterBadProject[0].ProcessId -ne $projectHosts[0].ProcessId -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $projectHash -or
        [WallpaperWindowProbe]::ControlStatus($appWindow) -notmatch 'Project source') { throw 'Invalid video project changed playback or settings.' }
    $brokenHash = (Get-FileHash -LiteralPath $badProject -Algorithm SHA256).Hash
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 137)) { throw 'Could not load broken project for repair.' }
    $brokenLoaded = $false
    for ($i = 0; $i -lt 40 -and -not $brokenLoaded; $i++) {
        Start-Sleep -Milliseconds 250
        $brokenLoaded = [WallpaperWindowProbe]::ControlEnabled($appWindow, 137) -and
            [WallpaperWindowProbe]::ControlText($appWindow, 139) -eq 'missing.gif'
    }
    if (-not $brokenLoaded -or -not [WallpaperWindowProbe]::SetControlText($appWindow, 138, 'Repaired') -or
        -not [WallpaperWindowProbe]::SetControlText($appWindow, 139, 'animation.gif') -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 140)) { throw 'Could not repair missing project source.' }
    $repairedProject = Join-Path $work 'bad-project.edited-1.rlwp'
    $repairSaved = $false
    for ($i = 0; $i -lt 40 -and -not $repairSaved; $i++) {
        Start-Sleep -Milliseconds 250
        $repairSaved = [WallpaperWindowProbe]::ControlEnabled($appWindow, 140) -and (Test-Path -LiteralPath $repairedProject)
    }
    $repairHost = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='video-experiment.exe'")
    if (-not $repairSaved -or (Get-FileHash -LiteralPath $badProject -Algorithm SHA256).Hash -ne $brokenHash -or
        (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash -ne $projectHash -or
        $repairHost.Count -ne 1 -or $repairHost[0].ProcessId -ne $projectHosts[0].ProcessId) { throw 'Repair changed the original project or active wallpaper.' }
    Write-Output 'Project repair check: loadedMissingSource=True; savedCopy=True; originalAndPlaybackKept=True'
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $videoFixture) -or
        -not [WallpaperWindowProbe]::ClickControl($appWindow, 105)) { throw 'Could not restore ordinary video after project check.' }
    $videoRestored = $false
    for ($i = 0; $i -lt 120 -and -not $videoRestored; $i++) {
        Start-Sleep -Milliseconds 250
        $restored = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
        $videoRestored = [string]::new([char[]]$restored.media) -eq $videoFixture
    }
    if (-not $videoRestored) { throw 'Ordinary video assignment did not return after project check.' }
    Write-Output 'Video project check: created=True; duplicatePreserved=True; editedCopy=True; preview=True; started=True; saved=True; invalidPreserved=True'
    if (-not [WallpaperWindowProbe]::ClickControl($appWindow, 108)) { throw 'Stop all button is unavailable.' }
    if (-not [WallpaperWindowProbe]::IsChecked($appWindow, 113) -and -not [WallpaperWindowProbe]::ClickControl($appWindow, 113)) { throw 'Restore on launch checkbox is unavailable.' }
    $savedForRestore = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $restoreMedia = [string]::new([char[]]$savedForRestore.media)
    $restorePreferenceSaved = [WallpaperWindowProbe]::IsChecked($appWindow, 113) -and $savedForRestore.restore_on_launch -eq $true -and $restoreMedia -eq $videoFixture
    Write-Output ('Restore preference check: saved=' + $restorePreferenceSaved)
    if (-not $restorePreferenceSaved) { throw 'Restore on launch did not preserve the saved assignment.' }
    if (-not [WallpaperWindowProbe]::SetControlText($appWindow, 102, $fixture) -or -not [WallpaperWindowProbe]::ClickControl($appWindow, 128)) { throw 'Could not start preview for the process cleanup check.' }
    $previewForCleanup = $null
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 250
        $candidates = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='mpv.exe'")
        if ($candidates.Count -eq 1) { $previewForCleanup = $candidates[0]; break }
    }
    if ($null -eq $previewForCleanup) { throw 'Preview process was unavailable for cleanup check.' }
} finally {
    if ($null -ne $app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
}
if ($null -ne $previewForCleanup) {
    $previewGone = $false
    for ($i = 0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 100
        $remaining = Get-CimInstance Win32_Process -Filter "ProcessId=$($previewForCleanup.ProcessId)" -ErrorAction SilentlyContinue
        $previewGone = $null -eq $remaining -or $remaining.CreationDate -ne $previewForCleanup.CreationDate
        if ($previewGone) { break }
    }
    Write-Output ('Preview abrupt-exit cleanup check: exited=' + $previewGone)
    if (-not $previewGone) { throw 'Preview survived an abrupt control-process exit.' }
}
# Restart using the saved test settings, then launch another copy in the same session.
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $work 'control-settings'
try { $restoredApp = Start-Process -FilePath $controlExe -ArgumentList '--background' -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
$secondApp = $null
try {
    $restoredWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $restoredWindow -eq [IntPtr]::Zero; $i++) {
        if ($restoredApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $restoredApp.Id) { $restoredWindow = $candidate }
    }
    if ($restoredWindow -eq [IntPtr]::Zero) { throw 'Restored control window did not appear.' }
    $backgroundHidden = -not [WallpaperWindowProbe]::ControlVisible($restoredWindow)
    [void][WallpaperWindowProbe]::HideControl($restoredWindow)
    $restoredHost = $null
    $restoredRunning = $false
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 250
        $restoredHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($restoredApp.Id) AND Name='video-experiment.exe'")
        $restoredRunning = $restoredHosts.Count -eq 1 -and $restoredHosts[0].CommandLine.Contains($restoreMedia) -and [WallpaperWindowProbe]::ControlStatus($restoredWindow) -match 'player\(s\) running'
        if ($restoredRunning) { $restoredHost = $restoredHosts[0]; break }
    }
    $restoreSequence = ''
    if ($restoredRunning) {
        for ($i = 0; $i -lt 10; $i++) {
            Start-Sleep -Milliseconds 700
            $colors = Get-SampledColors
            $frame = if ($colors.Magenta -gt ($baseline.Magenta + 100) -and $colors.Green -lt ($baseline.Green + 100)) { 'M' }
                elseif ($colors.Green -gt ($baseline.Green + 100) -and $colors.Magenta -lt ($baseline.Magenta + 100)) { 'G' }
                else { '' }
            if ($frame -and ($restoreSequence.Length -eq 0 -or $restoreSequence[$restoreSequence.Length - 1] -ne $frame[0])) { $restoreSequence += $frame }
        }
    }
    $secondApp = Start-Process -FilePath $controlExe -PassThru
    $secondExited = $secondApp.WaitForExit(15000) -and $secondApp.ExitCode -eq 0
    for ($i = 0; $i -lt 30 -and -not [WallpaperWindowProbe]::ControlVisible($restoredWindow); $i++) { Start-Sleep -Milliseconds 100 }
    $sameWindowReopened = [WallpaperWindowProbe]::ControlVisible($restoredWindow) -and [WallpaperWindowProbe]::WindowProcessId($restoredWindow) -eq $restoredApp.Id
    $afterSecond = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($restoredApp.Id) AND Name='video-experiment.exe'")
    $samePlayer = $null -ne $restoredHost -and $afterSecond.Count -eq 1 -and $afterSecond[0].ProcessId -eq $restoredHost.ProcessId
    Write-Output ('Restore and single-instance check: backgroundHidden=' + $backgroundHidden + '; restored=' + $restoredRunning + '; sequence=' + $restoreSequence + '; secondExited=' + $secondExited + '; sameWindow=' + $sameWindowReopened + '; samePlayer=' + $samePlayer)
    if (-not $restoredRunning -or -not $secondExited -or -not $sameWindowReopened -or -not $samePlayer -or ($canAssertVisual -and $restoreSequence -notmatch 'MGM|GMG')) {
        throw 'Restoring playback or reopening the existing control window failed.'
    }
    $fastRestored = [WallpaperWindowProbe]::IsChecked($restoredWindow, 119)
    if (-not $fastRestored -or -not [WallpaperWindowProbe]::ClickControl($restoredWindow, 119)) { throw 'Could not disable the restored fast rendering preference.' }
    $fastDisabledSaved = -not [WallpaperWindowProbe]::IsChecked($restoredWindow, 119) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).fast_rendering -eq $false
    $afterFastChange = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($restoredApp.Id) AND Name='video-experiment.exe'")
    $fastChangeKeptPlayer = $afterFastChange.Count -eq 1 -and $afterFastChange[0].ProcessId -eq $restoredHost.ProcessId
    Write-Output ('Fast preference after restart: restored=' + $fastRestored + '; disabledSaved=' + $fastDisabledSaved + '; existingPlayerKept=' + $fastChangeKeptPlayer)
    if (-not $fastDisabledSaved -or -not $fastChangeKeptPlayer) { throw 'Changing fast rendering did not persist or unexpectedly replaced the player.' }
    if (-not [WallpaperWindowProbe]::ClickControl($restoredWindow, 113)) { throw 'Could not turn restore on launch off.' }
    $restoreDisabledSaved = -not [WallpaperWindowProbe]::IsChecked($restoredWindow, 113) -and (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json).restore_on_launch -eq $false
    if (-not $restoreDisabledSaved) { throw 'Disabling restore on launch was not saved.' }
} finally {
    if ($null -ne $secondApp -and -not $secondApp.HasExited) { $secondApp.Kill(); $secondApp.WaitForExit() }
    if (-not $restoredApp.HasExited) { $restoredApp.Kill(); $restoredApp.WaitForExit() }
}
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $work 'control-settings'
try { $noRestoreApp = Start-Process -FilePath $controlExe -ArgumentList '--background' -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $noRestoreWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $noRestoreWindow -eq [IntPtr]::Zero; $i++) {
        if ($noRestoreApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $noRestoreApp.Id) { $noRestoreWindow = $candidate }
    }
    if ($noRestoreWindow -eq [IntPtr]::Zero) { throw 'Control window did not reopen for the disabled restore check.' }
    [void][WallpaperWindowProbe]::HideControl($noRestoreWindow)
    Start-Sleep -Seconds 5
    $unexpectedHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($noRestoreApp.Id) AND Name='video-experiment.exe'")
    $restoreStillDisabled = -not [WallpaperWindowProbe]::IsChecked($noRestoreWindow, 113)
    $fastStillDisabled = -not [WallpaperWindowProbe]::IsChecked($noRestoreWindow, 119)
    $noAutoPlayer = -not $noRestoreApp.HasExited -and $unexpectedHosts.Count -eq 0
    Write-Output ('Restore disabled check: saved=' + $restoreDisabledSaved + '; stillDisabled=' + $restoreStillDisabled + '; noPlayer=' + $noAutoPlayer + '; fastStillDisabled=' + $fastStillDisabled)
    if (-not $restoreStillDisabled -or -not $noAutoPlayer -or -not $fastStillDisabled) { throw 'Disabled restore or fast rendering preference was not retained.' }
    if (-not [WallpaperWindowProbe]::ClickControl($noRestoreWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($noRestoreWindow, 118)) { throw 'Could not enable pause preferences for restart.' }
    $pausePrefs = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $pauseBeforeRestart = $pausePrefs.pause_on_battery -eq $true -and $pausePrefs.pause_on_maximized -eq $true
    if (-not $pauseBeforeRestart) { throw 'Pause preferences were not saved for restart.' }
} finally {
    if (-not $noRestoreApp.HasExited) { $noRestoreApp.Kill(); $noRestoreApp.WaitForExit() }
}
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $work 'control-settings'
try { $pausePrefApp = Start-Process -FilePath $controlExe -ArgumentList '--background' -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $pausePrefWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $pausePrefWindow -eq [IntPtr]::Zero; $i++) {
        if ($pausePrefApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $pausePrefApp.Id) { $pausePrefWindow = $candidate }
    }
    if ($pausePrefWindow -eq [IntPtr]::Zero) { throw 'Control window did not reopen for the pause preference check.' }
    [void][WallpaperWindowProbe]::HideControl($pausePrefWindow)
    $pauseRestored = [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 110) -and [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 118)
    $pauseRestartHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
    if (-not [WallpaperWindowProbe]::SetControlText($pausePrefWindow, 101, $mpv) -or -not [WallpaperWindowProbe]::SetControlText($pausePrefWindow, 102, $videoFixture) -or -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 105)) { throw 'Could not start a wallpaper with restored pause preferences.' }
    $policyHost = $null
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 250
        $policyHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
        if ($policyHosts.Count -eq 1) { $policyHost = $policyHosts[0]; break }
    }
    $policyFlagsApplied = $null -ne $policyHost -and $policyHost.CommandLine -match '(?:^|\s)--pause-on-battery(?:\s|$)' -and $policyHost.CommandLine -match '(?:^|\s)--pause-when-maximized(?:\s|$)'
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 118)) { throw 'Could not disable restored pause preferences.' }
    $policyReady = $false
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 250
        $policyHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
        $policyReady = $policyHosts.Count -eq 1 -and $null -ne $policyHost -and $policyHosts[0].ProcessId -eq $policyHost.ProcessId -and [WallpaperWindowProbe]::ControlStatus($pausePrefWindow) -match 'player\(s\) running'
        if ($policyReady) { break }
    }
    $pausePrefs = Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json
    $pauseDisabledSaved = $pausePrefs.pause_on_battery -eq $false -and $pausePrefs.pause_on_maximized -eq $false
    Write-Output ('Pause preferences after restart: enabledSaved=' + $pauseBeforeRestart + '; restored=' + $pauseRestored + '; noPlayerBeforeStart=' + ($pauseRestartHosts.Count -eq 0) + '; flagsApplied=' + $policyFlagsApplied + '; samePlayerReady=' + $policyReady + '; disabledSaved=' + $pauseDisabledSaved)
    if (-not $pauseRestored -or $pauseRestartHosts.Count -ne 0 -or -not $policyFlagsApplied -or -not $policyReady -or -not $pauseDisabledSaved) { throw 'Pause preferences were not restored, applied, or preserved during startup.' }
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 110)) { throw 'Could not change pause preference after the player became ready.' }
    $runningAfterEnable = [WallpaperWindowProbe]::ControlStatus($pausePrefWindow) -match 'player\(s\) running' -and [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 110)
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 110)) { throw 'Could not reset pause preference after the player became ready.' }
    $runningAfterDisable = [WallpaperWindowProbe]::ControlStatus($pausePrefWindow) -match 'player\(s\) running' -and -not [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 110)
    $unchangedHost = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
    $sameHostAfterPreference = $unchangedHost.Count -eq 1 -and $unchangedHost[0].ProcessId -eq $policyHost.ProcessId
    Write-Output ('Pause preference status after readiness: runningAfterEnable=' + $runningAfterEnable + '; runningAfterDisable=' + $runningAfterDisable + '; sameHost=' + $sameHostAfterPreference)
    if (-not $runningAfterEnable -or -not $runningAfterDisable -or -not $sameHostAfterPreference) { throw 'Changing the pause preference hid the running player status or replaced the host.' }
    # The running host still has its original pause policy, while the controls
    # now describe the next host. A maximized (not fullscreen) window must
    # defer rotation until the running host's pause condition ends.
    if (-not [WallpaperWindowProbe]::SetControlText($pausePrefWindow, 123, '30') -or -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 122) -or -not [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 122)) { throw 'Could not enable auto-change for the active pause-policy check.' }
    $beforeBlockedForget = [IO.File]::ReadAllBytes($settingsPath)
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 133)) { throw 'Could not request forgetting during auto-change.' }
    $blockedForgetStatus = [WallpaperWindowProbe]::ControlStatus($pausePrefWindow)
    $afterBlockedForget = [IO.File]::ReadAllBytes($settingsPath)
    $blockedHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
    $sameSettings = [Convert]::ToBase64String($beforeBlockedForget) -eq [Convert]::ToBase64String($afterBlockedForget)
    if ($blockedForgetStatus -notmatch '^Stop auto-change for this target' -or -not $sameSettings -or
        -not [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 122) -or
        $blockedHosts.Count -ne 1 -or $blockedHosts[0].ProcessId -ne $policyHost.ProcessId) {
        throw "Forgetting during auto-change changed settings or playback: $blockedForgetStatus"
    }
    Write-Output 'Forget saved during auto-change: blocked=True; settingsUnchanged=True; originalHost=True.'
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 122) -or
        -not [WallpaperWindowProbe]::SetControlText($pausePrefWindow, 123, '5') -or
        -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 122) -or
        -not [WallpaperWindowProbe]::IsChecked($pausePrefWindow, 122)) { throw 'Could not restore the five-second auto-change interval.' }
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 118)) { throw 'Could not enable pause preferences during auto-change.' }
    $rotationPauseOn = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json)
    if (-not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($pausePrefWindow, 118)) { throw 'Could not disable pause preferences during auto-change.' }
    $rotationPauseOff = (Get-Content -Raw -LiteralPath $settingsPath | ConvertFrom-Json)
    $policyHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
    $rotationPauseToggles = $rotationPauseOn.pause_on_battery -eq $true -and $rotationPauseOn.pause_on_maximized -eq $true -and $rotationPauseOff.pause_on_battery -eq $false -and $rotationPauseOff.pause_on_maximized -eq $false -and $policyHosts.Count -eq 1 -and $policyHosts[0].ProcessId -eq $policyHost.ProcessId
    if (-not $rotationPauseToggles) { throw 'Changing pause preferences interrupted the running player or did not save.' }
    $maxCover = [System.Windows.Forms.Form]::new()
    $maxPrerequisites = $false
    $maxKept = $false
    $maxDeferred = $false
    $acStatus = [WallpaperWindowProbe]::ACStatus()
    $maxInitiallyForeground = $false
    $maxInitiallyZoomed = $false
    $maxProbe = 'not checked'
    try {
        $maxCover.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
        $maxCover.WindowState = [System.Windows.Forms.FormWindowState]::Maximized
        $maxCover.Opacity = 0.05
        $maxCover.TopMost = $true
        $maxCover.Show()
        for ($i = 0; $i -lt 10 -and -not [WallpaperWindowProbe]::IsForeground($maxCover.Handle); $i++) {
            $maxCover.Activate()
            [void][WallpaperWindowProbe]::ActivateWithForegroundInput($maxCover.Handle)
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 200
        }
        $maxProbe = (& ./target/release/fullscreen-probe.exe | Out-String).Trim()
        $maxInitiallyForeground = [WallpaperWindowProbe]::IsForeground($maxCover.Handle)
        $maxInitiallyZoomed = [WallpaperWindowProbe]::IsMaximized($maxCover.Handle)
        $maxPrerequisites = $acStatus -eq 1 -and $maxInitiallyForeground -and $maxInitiallyZoomed -and $maxProbe -eq 'Some(false)'
        if ($maxPrerequisites) {
            for ($i = 0; $i -lt 16; $i++) {
                Start-Sleep -Milliseconds 500
                [System.Windows.Forms.Application]::DoEvents()
                if (-not [WallpaperWindowProbe]::IsForeground($maxCover.Handle) -or -not [WallpaperWindowProbe]::IsMaximized($maxCover.Handle)) { $maxPrerequisites = $false }
            }
            $maxHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
            $maxKept = $maxHosts.Count -eq 1 -and $maxHosts[0].ProcessId -eq $policyHost.ProcessId
            $maxDeferred = [WallpaperWindowProbe]::ControlStatus($pausePrefWindow) -match '^Auto-change deferred'
        }
    } finally {
        $maxCover.Close()
        $maxCover.Dispose()
        [System.Windows.Forms.Application]::DoEvents()
        [void][WallpaperWindowProbe]::ShowAndActivate($pausePrefWindow)
    }
    $changedAfterMax = $false
    if ($maxPrerequisites) {
        for ($i = 0; $i -lt 100; $i++) {
            Start-Sleep -Milliseconds 250
            $maxHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($pausePrefApp.Id) AND Name='video-experiment.exe'")
            $changedAfterMax = $maxHosts.Count -eq 1 -and $maxHosts[0].ProcessId -ne $policyHost.ProcessId -and $maxHosts[0].CommandLine -notmatch '(?:^|\s)--pause-on-battery(?:\s|$)' -and $maxHosts[0].CommandLine -notmatch '(?:^|\s)--pause-when-maximized(?:\s|$)' -and [WallpaperWindowProbe]::ControlStatus($pausePrefWindow) -match 'player\(s\) running'
            if ($changedAfterMax) { break }
        }
    }
    [void][WallpaperWindowProbe]::ClickControl($pausePrefWindow, 122)
    Write-Output ('Active pause-policy auto-change check: togglesSaved=' + $rotationPauseToggles + '; AC=' + $acStatus + '; initialForeground=' + $maxInitiallyForeground + '; initiallyMaximized=' + $maxInitiallyZoomed + '; fullscreenProbe=' + $maxProbe + '; prerequisites=' + $maxPrerequisites + '; previousHostKept=' + $maxKept + '; deferred=' + $maxDeferred + '; changedAfterClose=' + $changedAfterMax)
    if (-not $maxPrerequisites) { Write-Output 'INCONCLUSIVE: maximized-window or AC preconditions were unavailable for the active pause-policy check.' }
    if ($maxPrerequisites -and (-not $maxKept -or -not $maxDeferred -or -not $changedAfterMax)) { throw 'Auto-change did not respect the running player pause policy.' }
} finally {
    if (-not $pausePrefApp.HasExited) { $pausePrefApp.Kill(); $pausePrefApp.WaitForExit() }
}
# Use separate fixture copies and settings for the opt-in restart scenario.
$rotationRoot = Join-Path $work 'rotation-restore-settings'
$rotationFirst = Join-Path $work 'restore-first.gif'
$rotationSecond = Join-Path $work 'restore-second.gif'
[System.IO.File]::Copy($fixture, $rotationFirst)
[System.IO.File]::Copy($fixture, $rotationSecond)
$rotationSettingsPath = Join-Path $rotationRoot 'RustLiveWallpaper/settings.json'
function Start-RotationTestApp([bool]$background) {
    $savedLocal = $env:LOCALAPPDATA
    $env:LOCALAPPDATA = $rotationRoot
    try {
        if ($background) { return Start-Process -FilePath $controlExe -ArgumentList '--background' -PassThru }
        return Start-Process -FilePath $controlExe -PassThru
    } finally { $env:LOCALAPPDATA = $savedLocal }
}
function Get-RotationTestWindow($process) {
    for ($i = 0; $i -lt 60; $i++) {
        if ($process.HasExited) { break }
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $process.Id) { return $candidate }
        Start-Sleep -Milliseconds 250
    }
    throw 'Rotation restore test window did not open.'
}
$rotationApp = Start-RotationTestApp $false
try {
    $rotationWindow = Get-RotationTestWindow $rotationApp
    foreach ($entry in @($rotationFirst, $rotationSecond)) {
        if (-not [WallpaperWindowProbe]::SetControlText($rotationWindow, 102, $entry) -or -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 116)) { throw 'Could not add a rotation restore fixture.' }
    }
    if (-not [WallpaperWindowProbe]::ClickControl($rotationWindow, 127)) { throw 'Could not check the empty auto-change preference.' }
    $emptyPreferenceRejected = -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 127) -and [WallpaperWindowProbe]::ControlStatus($rotationWindow) -match '^Enable auto-change before'
    if (-not $emptyPreferenceRejected) { throw 'Auto-change restart preference was accepted without a running rotation.' }
    if (-not [WallpaperWindowProbe]::SetControlText($rotationWindow, 101, $mpv) -or
        -not [WallpaperWindowProbe]::SetControlText($rotationWindow, 102, $rotationFirst) -or
        -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 105)) { throw 'Could not start the rotation restore fixture.' }
    $rotationReady = $false
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 250
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($rotationApp.Id) AND Name='video-experiment.exe'")
        $rotationReady = $hosts.Count -eq 1 -and [WallpaperWindowProbe]::ControlStatus($rotationWindow) -match 'player\(s\) running'
        if ($rotationReady) { break }
    }
    if (-not $rotationReady -or -not [WallpaperWindowProbe]::SetControlText($rotationWindow, 123, '5') -or
        -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 125) -or -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 122) -or
        -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 122) -or -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 127) -or
        -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 113)) { throw 'Could not save the auto-change restart preference.' }
    $savedRotation = Get-Content -Raw -LiteralPath $rotationSettingsPath | ConvertFrom-Json
    $rotationSaved = $savedRotation.version -eq 5 -and $savedRotation.restore_on_launch -eq $true -and $null -eq $savedRotation.rotation_on_launch.monitor -and $savedRotation.rotation_on_launch.seconds -eq 5 -and $savedRotation.rotation_on_launch.shuffle -eq $true
    if (-not $rotationSaved) { throw 'Auto-change restart preference was not saved.' }
} finally { if (-not $rotationApp.HasExited) { $rotationApp.Kill(); $rotationApp.WaitForExit() } }
$rotationApp = Start-RotationTestApp $true
try {
    $rotationWindow = Get-RotationTestWindow $rotationApp
    [void][WallpaperWindowProbe]::ShowAndActivate($rotationWindow)
    $rotationResumed = $false
    for ($i = 0; $i -lt 120; $i++) {
        Start-Sleep -Milliseconds 250
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($rotationApp.Id) AND Name='video-experiment.exe'")
        $rotationResumed = $hosts.Count -eq 1 -and [WallpaperWindowProbe]::IsChecked($rotationWindow, 127) -and [WallpaperWindowProbe]::IsChecked($rotationWindow, 122) -and [WallpaperWindowProbe]::IsChecked($rotationWindow, 125) -and [WallpaperWindowProbe]::ControlText($rotationWindow, 123) -eq '5'
        if ($rotationResumed) { break }
    }
    $firstPid = if ($rotationResumed) { $hosts[0].ProcessId } else { 0 }
    $changedAfterRestart = $false
    for ($i = 0; $i -lt 160 -and $rotationResumed; $i++) {
        Start-Sleep -Milliseconds 250
        $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($rotationApp.Id) AND Name='video-experiment.exe'")
        $changedAfterRestart = $hosts.Count -eq 1 -and $hosts[0].ProcessId -ne $firstPid -and $hosts[0].CommandLine.Contains($rotationSecond)
        if ($changedAfterRestart) { break }
    }
    $savedRotation = Get-Content -Raw -LiteralPath $rotationSettingsPath | ConvertFrom-Json
    $savedRotationMedia = [string]::new([char[]]$savedRotation.media)
    $stillRemembered = $savedRotation.rotation_on_launch.seconds -eq 5 -and $savedRotation.rotation_on_launch.shuffle -eq $true
    Write-Output ('Rotation restore check: emptyRejected=' + $emptyPreferenceRejected + '; saved=' + $rotationSaved + '; resumed=' + $rotationResumed + '; changed=' + $changedAfterRestart + '; preferenceKept=' + $stillRemembered)
    if (-not $rotationResumed -or -not $changedAfterRestart -or -not $stillRemembered -or $savedRotationMedia -ne $rotationSecond) { throw 'Saved auto-change did not resume and advance.' }
} finally { if (-not $rotationApp.HasExited) { $rotationApp.Kill(); $rotationApp.WaitForExit() } }
if ($savedRotationMedia -ne $rotationFirst -and $savedRotationMedia -ne $rotationSecond) { throw 'Unexpected fixture path in rotation settings.' }
Remove-Item -LiteralPath $savedRotationMedia -Force
$rotationApp = Start-RotationTestApp $true
try {
    $rotationWindow = Get-RotationTestWindow $rotationApp
    Start-Sleep -Seconds 3
    $missingStatus = [WallpaperWindowProbe]::ControlStatus($rotationWindow)
    $missingHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($rotationApp.Id) AND Name='video-experiment.exe'")
    $missingPreference = (Get-Content -Raw -LiteralPath $rotationSettingsPath | ConvertFrom-Json).rotation_on_launch.seconds -eq 5
    $missingHandled = $missingHosts.Count -eq 0 -and -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 122) -and [WallpaperWindowProbe]::IsChecked($rotationWindow, 127) -and $missingStatus -match 'Auto-change could not be restored' -and $missingPreference
    Write-Output ('Rotation missing-file check: reportedAndPreserved=' + $missingHandled)
    if (-not $missingHandled) { throw 'Missing saved wallpaper did not leave the auto-change preference intact.' }
} finally { if (-not $rotationApp.HasExited) { $rotationApp.Kill(); $rotationApp.WaitForExit() } }
[System.IO.File]::Copy($fixture, $savedRotationMedia)
$rotationApp = Start-RotationTestApp $true
try {
    $rotationWindow = Get-RotationTestWindow $rotationApp
    for ($i = 0; $i -lt 120 -and -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 122); $i++) { Start-Sleep -Milliseconds 250 }
    if (-not [WallpaperWindowProbe]::IsChecked($rotationWindow, 122) -or -not [WallpaperWindowProbe]::ClickControl($rotationWindow, 127)) { throw 'Could not disable saved auto-change.' }
    $rotationDisabled = -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 127) -and $null -eq (Get-Content -Raw -LiteralPath $rotationSettingsPath | ConvertFrom-Json).rotation_on_launch
    if (-not $rotationDisabled) { throw 'Disabling saved auto-change was not persisted.' }
} finally { if (-not $rotationApp.HasExited) { $rotationApp.Kill(); $rotationApp.WaitForExit() } }
$rotationApp = Start-RotationTestApp $true
try {
    $rotationWindow = Get-RotationTestWindow $rotationApp
    Start-Sleep -Seconds 7
    $rotationStillDisabled = -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 127) -and -not [WallpaperWindowProbe]::IsChecked($rotationWindow, 122)
    $hosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($rotationApp.Id) AND Name='video-experiment.exe'")
    Write-Output ('Rotation restore disabled check: saved=' + $rotationDisabled + '; stillDisabled=' + $rotationStillDisabled + '; wallpaperRestored=' + ($hosts.Count -eq 1))
    if (-not $rotationStillDisabled -or $hosts.Count -ne 1) { throw 'Disabled auto-change was not retained across restart.' }
} finally { if (-not $rotationApp.HasExited) { $rotationApp.Kill(); $rotationApp.WaitForExit() } }
# Exercise close behavior in a fresh process even when the shell cannot report an icon rectangle.
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $work 'tray-settings'
try { $trayApp = Start-Process -FilePath $controlExe -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $trayWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $trayWindow -eq [IntPtr]::Zero; $i++) {
        if ($trayApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $trayWindow = [WallpaperWindowProbe]::ControlWindow()
    }
    if ($trayWindow -eq [IntPtr]::Zero) { throw 'Tray behavior probe could not open controls.' }
    $trayStatus = [WallpaperWindowProbe]::ControlStatus($trayWindow)
    $trayRectAvailable = [WallpaperWindowProbe]::TrayRegistered($trayWindow)
    if (-not [WallpaperWindowProbe]::CloseControl($trayWindow)) { throw 'Tray behavior probe could not close controls.' }
    for ($i = 0; $i -lt 40 -and -not $trayApp.HasExited -and [WallpaperWindowProbe]::ControlVisible($trayWindow); $i++) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 500
    $trayApp.Refresh()
    if ($trayApp.HasExited) {
        $fallbackReported = $trayStatus -match 'Tray unavailable'
        Write-Output ('Tray unavailable fallback: exited=True; statusReported=' + $fallbackReported + '; iconRect=' + $trayRectAvailable)
        if (-not $fallbackReported) { throw 'Closing exited without reporting that the tray was unavailable.' }
    } else {
        $hidden = -not [WallpaperWindowProbe]::ControlVisible($trayWindow)
        if (-not [WallpaperWindowProbe]::OpenFromTrayCallback($trayWindow)) { throw 'Tray behavior probe could not send callback.' }
        for ($i = 0; $i -lt 20 -and -not [WallpaperWindowProbe]::ControlVisible($trayWindow); $i++) { Start-Sleep -Milliseconds 100 }
        $reopened = [WallpaperWindowProbe]::ControlVisible($trayWindow)
        Write-Output ('Tray callback without rectangle prerequisite: hidden=' + $hidden + '; reopened=' + $reopened + '; iconRect=' + $trayRectAvailable)
        if (-not $hidden -or -not $reopened) { throw 'Closing or reopening the tray controls failed.' }
    }
} finally {
    if (-not $trayApp.HasExited) { $trayApp.Kill(); $trayApp.WaitForExit() }
}
# A newer settings file appearing after launch must survive successful playback.
$lateRoot = Join-Path $work 'later-version-settings'
$lateFolder = Join-Path $lateRoot 'RustLiveWallpaper'
[System.IO.Directory]::CreateDirectory($lateFolder) | Out-Null
$latePath = Join-Path $lateFolder 'settings.json'
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = $lateRoot
try { $lateApp = Start-Process -FilePath $controlExe -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $lateWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $lateWindow -eq [IntPtr]::Zero; $i++) {
        if ($lateApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $lateApp.Id) { $lateWindow = $candidate }
    }
    if ($lateWindow -eq [IntPtr]::Zero) { throw 'Could not open the later-version settings test.' }
    $laterVersion = '{"version":99,"example":"keep this exact file"}'
    [System.IO.File]::WriteAllText($latePath, $laterVersion, [System.Text.UTF8Encoding]::new($false))
    if (-not [WallpaperWindowProbe]::SetControlText($lateWindow, 101, $mpv) -or
        -not [WallpaperWindowProbe]::SetControlText($lateWindow, 102, $fixture) -or
        -not [WallpaperWindowProbe]::ClickControl($lateWindow, 105)) { throw 'Could not start the later-version settings test.' }
    $lateWarning = $false
    $latePlayback = $false
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 250
        $lateHosts = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($lateApp.Id) AND Name='video-experiment.exe'")
        $latePlayback = $lateHosts.Count -eq 1 -and [WallpaperWindowProbe]::ControlStatus($lateWindow) -match 'player\(s\) running'
        $lateWarning = [WallpaperWindowProbe]::ControlStatus($lateWindow) -match 'Settings not saved:'
        if ($latePlayback -and $lateWarning) { break }
    }
    $lateKept = [System.IO.File]::ReadAllText($latePath) -ceq $laterVersion
    if (-not [WallpaperWindowProbe]::ClickControl($lateWindow, 119)) { throw 'Could not test the disabled settings state.' }
    $lateChangesBlocked = -not [WallpaperWindowProbe]::IsChecked($lateWindow, 119) -and
        [WallpaperWindowProbe]::ControlStatus($lateWindow) -match '^Settings are unavailable' -and
        [System.IO.File]::ReadAllText($latePath) -ceq $laterVersion
    Write-Output ('Later-version playback settings check: playerRunning=' + $latePlayback + '; warning=' + $lateWarning + '; originalKept=' + $lateKept + '; laterChangesBlocked=' + $lateChangesBlocked)
    if (-not $latePlayback -or -not $lateWarning -or -not $lateKept -or -not $lateChangesBlocked) { throw 'Playback replaced or failed to report the unreadable settings file.' }
    if (-not [WallpaperWindowProbe]::ClickControl($lateWindow, 133)) { throw 'Could not request forgetting with unreadable settings.' }
    $afterUnreadableForget = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($lateApp.Id) AND Name='video-experiment.exe'")
    if ([WallpaperWindowProbe]::ControlStatus($lateWindow) -notmatch '^Settings are unavailable; saved wallpaper was not changed' -or
        [System.IO.File]::ReadAllText($latePath) -cne $laterVersion -or
        $afterUnreadableForget.Count -ne 1 -or $afterUnreadableForget[0].ProcessId -ne $lateHosts[0].ProcessId) {
        throw 'Forgetting changed unreadable settings or interrupted playback.'
    }
    Write-Output 'Forget saved with unreadable settings: blocked=True; originalKept=True; sameHost=True.'
} finally {
    if (-not $lateApp.HasExited) { $lateApp.Kill(); $lateApp.WaitForExit() }
}
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = $lateRoot
try { $lateApp = Start-Process -FilePath $controlExe -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $lateWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $lateWindow -eq [IntPtr]::Zero; $i++) {
        if ($lateApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $lateApp.Id) { $lateWindow = $candidate }
    }
    if ($lateWindow -eq [IntPtr]::Zero -or -not [WallpaperWindowProbe]::ClickControl($lateWindow, 119)) { throw 'Could not check later-version settings after restart.' }
    $lateRestartKept = -not [WallpaperWindowProbe]::IsChecked($lateWindow, 119) -and
        [WallpaperWindowProbe]::ControlStatus($lateWindow) -match '^Settings are unavailable' -and
        [System.IO.File]::ReadAllText($latePath) -ceq $laterVersion
    Write-Output ('Later-version settings restart check: originalKeptAndWritesBlocked=' + $lateRestartKept)
    if (-not $lateRestartKept) { throw 'Later-version settings were not protected after restart.' }
} finally {
    if (-not $lateApp.HasExited) { $lateApp.Kill(); $lateApp.WaitForExit() }
}
# Corrupt only an isolated test settings file after startup, so the checkbox
# exercises a failed read while preserving the user's previous choice.
$corruptRoot = Join-Path $work 'corrupt-settings'
$corruptFolder = Join-Path $corruptRoot 'RustLiveWallpaper'
[System.IO.Directory]::CreateDirectory($corruptFolder) | Out-Null
$corruptPath = Join-Path $corruptFolder 'settings.json'
$originalLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = $corruptRoot
try { $corruptApp = Start-Process -FilePath $controlExe -PassThru } finally { $env:LOCALAPPDATA = $originalLocalAppData }
try {
    $corruptWindow = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $corruptWindow -eq [IntPtr]::Zero; $i++) {
        if ($corruptApp.HasExited) { break }
        Start-Sleep -Milliseconds 250
        $candidate = [WallpaperWindowProbe]::ControlWindow()
        if ($candidate -ne [IntPtr]::Zero -and [WallpaperWindowProbe]::WindowProcessId($candidate) -eq $corruptApp.Id) { $corruptWindow = $candidate }
    }
    if ($corruptWindow -eq [IntPtr]::Zero -or [WallpaperWindowProbe]::IsChecked($corruptWindow, 119)) { throw 'Could not prepare the unreadable-settings check.' }
    [System.IO.File]::WriteAllText($corruptPath, '{broken', [System.Text.UTF8Encoding]::new($false))
    if (-not [WallpaperWindowProbe]::ClickControl($corruptWindow, 119)) { throw 'Could not change the rendering preference.' }
    $choiceReverted = -not [WallpaperWindowProbe]::IsChecked($corruptWindow, 119)
    $errorReported = [WallpaperWindowProbe]::ControlStatus($corruptWindow) -match '^Could not update settings:'
    $originalKept = [System.IO.File]::ReadAllText($corruptPath) -eq '{broken'
    Write-Output ('Fast preference unreadable-settings check: choiceReverted=' + $choiceReverted + '; errorReported=' + $errorReported + '; originalKept=' + $originalKept)
    if (-not $choiceReverted -or -not $errorReported -or -not $originalKept) { throw 'A failed preference save did not preserve the previous choice and settings.' }
    if (-not [WallpaperWindowProbe]::ClickControl($corruptWindow, 110) -or -not [WallpaperWindowProbe]::ClickControl($corruptWindow, 118)) { throw 'Could not test pause preferences with unreadable settings.' }
    $pauseChoicesReverted = -not [WallpaperWindowProbe]::IsChecked($corruptWindow, 110) -and -not [WallpaperWindowProbe]::IsChecked($corruptWindow, 118)
    $pauseErrorReported = [WallpaperWindowProbe]::ControlStatus($corruptWindow) -match '^Settings are unavailable'
    $pauseOriginalKept = [System.IO.File]::ReadAllText($corruptPath) -eq '{broken'
    Write-Output ('Pause preferences unreadable-settings check: choicesReverted=' + $pauseChoicesReverted + '; errorReported=' + $pauseErrorReported + '; originalKept=' + $pauseOriginalKept)
    if (-not $pauseChoicesReverted -or -not $pauseErrorReported -or -not $pauseOriginalKept) { throw 'Unreadable settings were changed by pause preferences.' }
} finally {
    if (-not $corruptApp.HasExited) { $corruptApp.Kill(); $corruptApp.WaitForExit() }
}
$hostExe = (Resolve-Path -LiteralPath './target/release/video-experiment.exe').Path
$arguments = @('"' + $mpv + '"', '"' + $fixture + '"', '--seconds', '18', '--notify-ready', '--fit', 'fill', '--prepare-raised-desktop')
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
    if ($canAssertVisual -and ($process.ExitCode -ne 0 -or -not $output.StartsWith('R') -or $sequence -notmatch 'MGM|GMG')) {
        throw 'Desktop host did not render alternating frames despite working visual controls.'
    }
    if ($canAssertVisual -and ($afterExit.Magenta -gt ($baseline.Magenta + 100) -or
        $afterExit.Green -gt ($baseline.Green + 100))) {
        throw 'Synthetic wallpaper colors remained after host exit.'
    }
} finally {
    if (-not $process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
}
$scalingExpected = @{ fit='KKKRGB'; fill='GGGGGG'; stretch='RGBRGB' }
foreach ($mode in @('fit', 'fill', 'stretch')) {
    $scalingArguments = @('"' + $mpv + '"', '"' + $scalingFixture + '"', '--seconds', '10', '--fit', $mode, '--prepare-raised-desktop')
    $scalingHost = Start-Process -FilePath $hostExe -ArgumentList $scalingArguments -WindowStyle Hidden -PassThru
    try {
        $pattern = ''
        $patternHistory = @()
        $alive = $false
        $sample = @{ Detail='no samples' }
        for ($i = 0; $i -lt 14; $i++) {
            Start-Sleep -Milliseconds 500
            if ($scalingHost.HasExited) { break }
            $alive = $true
            $sample = Get-ScalingPattern
            $pattern = $sample.Pattern
            if ($patternHistory.Count -eq 0 -or $patternHistory[-1] -ne $pattern) { $patternHistory += $pattern }
            if ($pattern -eq $scalingExpected[$mode]) { break }
        }
        Write-Output ('Desktop scaling check: mode=' + $mode + '; observed=' + $pattern + '; history=' + ($patternHistory -join ',') + '; expected=' + $scalingExpected[$mode] + '; alive=' + $alive + '; samples=' + $sample.Detail)
        if (-not $canAssertVisual) { Write-Output ('INCONCLUSIVE: visual calibration did not enable assertions for scaling mode ' + $mode + '.') }
        if ($canAssertVisual -and ($pattern -ne $scalingExpected[$mode] -or -not $alive)) {
            throw ('Desktop scaling did not match mode ' + $mode)
        }
    } finally {
        if (-not $scalingHost.HasExited) { $scalingHost.Kill(); $scalingHost.WaitForExit() }
    }
}
} finally {
    [WallpaperWindowProbe]::RestoreTerminal($terminal)
}
