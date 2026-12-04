# For the branch ci-control/t253 alone: how large the runner's screen and QEMU's window are.
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Edges { public int Left, Top, Right, Bottom; }
public static class Windows32 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Edges edges);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Edges edges);
}
'@
'screen: ' + [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
foreach ($one in Get-Process qemu-system-x86_64 -ErrorAction SilentlyContinue) {
    $outer = New-Object Edges
    $inner = New-Object Edges
    [void][Windows32]::GetWindowRect($one.MainWindowHandle, [ref]$outer)
    [void][Windows32]::GetClientRect($one.MainWindowHandle, [ref]$inner)
    "window $($one.MainWindowHandle) '$($one.MainWindowTitle)': from $($outer.Left),$($outer.Top) to $($outer.Right),$($outer.Bottom), inside $($inner.Right) by $($inner.Bottom)"
}
