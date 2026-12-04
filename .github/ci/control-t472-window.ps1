# For the branch ci-control/t253 alone: a click in QEMU's GTK window on Windows, with the package's machine as it
# was and with a tablet, and what makes that window larger. Only the firmware runs in it. It takes no
# picture of the screen: it draws the pointer's own picture into memory, and counts its pixels.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Edges { public int Left, Top, Right, Bottom; }
public struct Place { public int X, Y; }
public struct Pointer { public int Size, Flags; public IntPtr Cursor; public Place At; }
public static class Windows32 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Edges edges);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Edges edges);
    [DllImport("user32.dll")] public static extern bool GetClipCursor(out Edges edges);
    [DllImport("user32.dll")] public static extern bool GetCursorInfo(ref Pointer pointer);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr more);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint what, UIntPtr more);
    [DllImport("user32.dll")] public static extern bool DrawIconEx(IntPtr on, int x, int y, IntPtr icon, int wide, int high, uint step, IntPtr brush, uint how);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
}
'@
$qemu = 'C:\Program Files\qemu\qemu-system-x86_64.exe'

# How many pixels the pointer's own picture changes on a white ground and on a black one: 0 if it is empty.
function Drawn($cursor) {
    $changed = 0
    foreach ($ground in [System.Drawing.Color]::White, [System.Drawing.Color]::Black) {
        $picture = New-Object System.Drawing.Bitmap 48, 48
        $on = [System.Drawing.Graphics]::FromImage($picture)
        $on.Clear($ground)
        $place = $on.GetHdc()
        [void][Windows32]::DrawIconEx($place, 0, 0, $cursor, 0, 0, 0, [IntPtr]::Zero, 3)
        $on.ReleaseHdc($place)
        foreach ($x in 0..47) { foreach ($y in 0..47) { if ($picture.GetPixel($x, $y).ToArgb() -ne $ground.ToArgb()) { $changed++ } } }
    }
    $changed
}
function Look($when) {
    $script:one.Refresh()
    $outer = New-Object Edges; $inner = New-Object Edges; $clip = New-Object Edges
    $pointer = New-Object Pointer
    $pointer.Size = [System.Runtime.InteropServices.Marshal]::SizeOf($pointer)
    [void][Windows32]::GetWindowRect($one.MainWindowHandle, [ref]$outer)
    [void][Windows32]::GetClientRect($one.MainWindowHandle, [ref]$inner)
    [void][Windows32]::GetClipCursor([ref]$clip)
    [void][Windows32]::GetCursorInfo([ref]$pointer)
    $front = [Windows32]::GetForegroundWindow() -eq $one.MainWindowHandle
    "${when}: '$($one.MainWindowTitle)' from $($outer.Left),$($outer.Top) to $($outer.Right),$($outer.Bottom), inside $($inner.Right) by $($inner.Bottom), in front $front; pointer $($pointer.At.X),$($pointer.At.Y), shown $($pointer.Flags), its picture $(Drawn $pointer.Cursor) pixels, held in $($clip.Left),$($clip.Top) to $($clip.Right),$($clip.Bottom)"
}
function Front {
    foreach ($how in 6, 9) { [void][Windows32]::ShowWindow($one.MainWindowHandle, $how); Start-Sleep -Milliseconds 500 }
    [void][Windows32]::SetForegroundWindow($one.MainWindowHandle)
    Start-Sleep -Milliseconds 500
}
function Click {
    $outer = New-Object Edges
    [void][Windows32]::GetWindowRect($one.MainWindowHandle, [ref]$outer)
    [void][Windows32]::SetCursorPos([int](($outer.Left + [Math]::Min($outer.Right, 1900)) / 2), [int](($outer.Top + [Math]::Min($outer.Bottom, 1000)) / 2))
    Start-Sleep -Milliseconds 500
    Look 'before the click'
    foreach ($what in 2, 4) { [Windows32]::mouse_event($what, 0, 0, 0, [UIntPtr]::Zero) }
    Start-Sleep -Seconds 1
    Look 'after the click'
}
function Away {
    foreach ($step in 1..150) { [Windows32]::mouse_event(1, -10, -7, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    Look 'after a long movement to the upper left'
}
function Keys($name, [byte]$key) {
    foreach ($one_key in 0x11, 0x12, $key) { [Windows32]::keybd_event($one_key, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
    foreach ($one_key in $key, 0x12, 0x11) { [Windows32]::keybd_event($one_key, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
    Start-Sleep -Seconds 1
    Look "after Ctrl, Alt and $name"
}
function With($what, $display, $more) {
    "--- ${what}: -display $display $more"
    $arguments = "-machine q35,i8042=off -cpu max -m 256M -nodefaults -no-user-config -name `"Arnava OS`" -vga std -drive `"if=pflash,format=raw,readonly=on,file=C:/Program Files/qemu/share/edk2-x86_64-code.fd`" $more -display $display"
    $script:one = Start-Process $qemu $arguments -PassThru
    Start-Sleep -Seconds 12
    Front
    Look 'now'
}
function Over { Stop-Process -Id $one.Id -Force; $one.WaitForExit(); Start-Sleep -Seconds 1 }

Set-DisplayResolution -Width 1920 -Height 1080 -Force -ErrorAction SilentlyContinue
"screen: $([System.Windows.Forms.Screen]::PrimaryScreen.Bounds)"
$tablet = '-device virtio-tablet-pci,disable-legacy=on'
With 'as it was' 'gtk' ''
Click; Keys 'G' 0x47; Away
Over
foreach ($display in 'gtk', 'gtk,show-cursor=on') {
    With 'with a tablet' $display $tablet
    Click
    # A little further inside the window, where a person would look for the pointer.
    foreach ($step in 1..10) { [Windows32]::mouse_event(1, 5, 5, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30 }
    Look 'a little further'
    Away
    Over
}
exit 0
