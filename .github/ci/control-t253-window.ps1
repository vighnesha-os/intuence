# For the branch ci-control/t253 alone: how large the runner's screen and QEMU's window are. With
# `press`, first Ctrl, Alt and the minus key together in that window, as START-HERE.txt says.
param([string]$do = '')
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Edges { public int Left, Top, Right, Bottom; }
public static class Windows32 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Edges edges);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Edges edges);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr more);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint what, UIntPtr more);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
}
'@
'screen: ' + [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
foreach ($one in Get-Process qemu-system-x86_64 -ErrorAction SilentlyContinue) {
    $outer = New-Object Edges
    $inner = New-Object Edges
    if ($do -eq 'press') {
        # Made small and shown again, which brings it to the front, and a click in its title bar, as
        # a person makes a window theirs.
        foreach ($how in 6, 9) {
            [void][Windows32]::ShowWindow($one.MainWindowHandle, $how)
            Start-Sleep -Milliseconds 500
        }
        [void][Windows32]::SetForegroundWindow($one.MainWindowHandle)
        [void][Windows32]::GetWindowRect($one.MainWindowHandle, [ref]$outer)
        [void][Windows32]::SetCursorPos($outer.Left + 200, $outer.Top + 12)
        foreach ($what in 2, 4) { [Windows32]::mouse_event($what, 0, 0, 0, [UIntPtr]::Zero) }
        Start-Sleep -Milliseconds 500
        $owner = [uint32]0
        $front = [Windows32]::GetForegroundWindow()
        [void][Windows32]::GetWindowThreadProcessId($front, [ref]$owner)
        $program = Get-Process -Id $owner -ErrorAction SilentlyContinue
        "in front: $front, of $($program.ProcessName) '$($program.MainWindowTitle)'"
        foreach ($key in 0x11, 0x12, 0xBD) {
            [Windows32]::keybd_event($key, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 100
        }
        foreach ($key in 0xBD, 0x12, 0x11) {
            [Windows32]::keybd_event($key, 0, 2, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 100
        }
        Start-Sleep -Seconds 1
    }
    [void][Windows32]::GetWindowRect($one.MainWindowHandle, [ref]$outer)
    [void][Windows32]::GetClientRect($one.MainWindowHandle, [ref]$inner)
    "window $($one.MainWindowHandle) '$($one.MainWindowTitle)': from $($outer.Left),$($outer.Top) to $($outer.Right),$($outer.Bottom), inside $($inner.Right) by $($inner.Bottom)"
}
