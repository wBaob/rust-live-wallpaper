$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test may run only on an isolated GitHub-hosted runner.'
}
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class LegacyDesktopProbe {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder name, int size);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, UIntPtr wParam, IntPtr lParam, uint flags, uint timeout, out UIntPtr result);
    static string ClassName(IntPtr window) {
        var name = new StringBuilder(256);
        return GetClassNameW(window, name, name.Capacity) > 0 ? name.ToString() : "unknown";
    }
    public static string Snapshot() {
        var rows = new List<string>(); IntPtr previous = IntPtr.Zero;
        for (int i=0; i<512; i++) {
            IntPtr window = FindWindowExW(IntPtr.Zero, previous, null, null);
            if (window == IntPtr.Zero || window == previous) break;
            string cls = ClassName(window);
            if (cls == "Progman" || cls == "WorkerW") {
                uint pid; GetWindowThreadProcessId(window, out pid);
                bool icons = FindWindowExW(window, IntPtr.Zero, "SHELLDLL_DefView", null) != IntPtr.Zero;
                bool childWorker = FindWindowExW(window, IntPtr.Zero, "WorkerW", null) != IntPtr.Zero;
                rows.Add(cls + ":pid=" + pid + ":visible=" + IsWindowVisible(window) + ":icons=" + icons + ":childWorker=" + childWorker);
            }
            previous = window;
        }
        return String.Join(" | ", rows);
    }
    public static bool Request() {
        IntPtr shell = GetShellWindow(), progman = FindWindowW("Progman", null);
        uint shellPid, progmanPid; GetWindowThreadProcessId(shell, out shellPid); GetWindowThreadProcessId(progman, out progmanPid);
        if (shell == IntPtr.Zero || progman == IntPtr.Zero || shellPid == 0 || shellPid != progmanPid) return false;
        UIntPtr result;
        return SendMessageTimeoutW(progman, 0x052c, UIntPtr.Zero, IntPtr.Zero, 2, 1000, out result) != IntPtr.Zero;
    }
}
'@
Write-Output ('Legacy layer before: ' + [LegacyDesktopProbe]::Snapshot())
Write-Output ('Legacy layer request completed: ' + [LegacyDesktopProbe]::Request())
Start-Sleep -Seconds 1
Write-Output ('Legacy layer after: ' + [LegacyDesktopProbe]::Snapshot())
