param(
    [Parameter(Mandatory = $true)][long]$TargetWindow,
    [Parameter(Mandatory = $true)][string]$FilePath
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') {
    throw 'The drag test requires an STA PowerShell process.'
}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class DragInput {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    public static Point TargetPoint(IntPtr window) {
        Rect rect; IntPtr control = GetDlgItem(window, 102);
        if (control == IntPtr.Zero || !GetWindowRect(control, out rect)) throw new Exception("Wallpaper field is unavailable.");
        var point = new Point { X = (rect.Left + rect.Right) / 2, Y = (rect.Top + rect.Bottom) / 2 };
        if (GetAncestor(WindowFromPoint(point), 2) != window) throw new Exception("Wallpaper field is obscured or off screen.");
        return point;
    }
    public static void Start(int startX, int startY, int endX, int endY) {
        var thread = new Thread(() => {
            try {
                Thread.Sleep(1200);
                SetCursorPos(startX, startY);
                Thread.Sleep(250);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(350);
                for (int i = 1; i <= 30; i++) {
                    SetCursorPos(startX + (endX-startX)*i/30, startY + (endY-startY)*i/30);
                    Thread.Sleep(30);
                }
                Thread.Sleep(500);
            } finally {
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            }
        });
        thread.IsBackground = true;
        thread.Start();
    }
}
'@

$target = [IntPtr]::new($TargetWindow)
$destination = [DragInput]::TargetPoint($target)
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$source = [System.Windows.Forms.Form]::new()
$source.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedToolWindow
$source.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
$source.Size = [System.Drawing.Size]::new(120, 70)
$source.Location = [System.Drawing.Point]::new($bounds.Left + 5, $bounds.Top + 5)
$source.Text = 'Drag test'
$source.TopMost = $true
$script:dragFinished = $false
$script:dragEffect = 'none'
$script:dragFile = $FilePath
$source.add_MouseDown({
    param($sender, $eventArgs)
    if ($eventArgs.Button -eq [System.Windows.Forms.MouseButtons]::Left) {
        $data = [System.Windows.Forms.DataObject]::new()
        $data.SetData([System.Windows.Forms.DataFormats]::FileDrop, [string[]]@($script:dragFile))
        $script:dragEffect = [string]$sender.DoDragDrop($data, [System.Windows.Forms.DragDropEffects]::Copy)
        $script:dragFinished = $true
    }
})
try {
    $source.Show()
    [System.Windows.Forms.Application]::DoEvents()
    $origin = $source.PointToScreen([System.Drawing.Point]::new(40, 25))
    if ([Math]::Abs($origin.X - $destination.X) -lt 40 -and [Math]::Abs($origin.Y - $destination.Y) -lt 40) {
        throw 'The drag source overlaps the destination.'
    }
    [DragInput]::Start($origin.X, $origin.Y, $destination.X, $destination.Y)
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while (-not $script:dragFinished -and [DateTime]::UtcNow -lt $deadline) {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 20
    }
    if (-not $script:dragFinished) { throw 'The simulated mouse drag did not finish.' }
    Write-Output ('OLE drag source: finished=True; effect=' + $script:dragEffect)
} finally {
    $source.Close()
    $source.Dispose()
}
