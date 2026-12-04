// For the branch ci-control/t253 alone: what a click in QEMU's window on a Mac does with the pointer, and how
// large that window is. It says what it sees in words, and nothing but those words leaves the job.
// To see whether the pointer is hidden it takes two pictures of the runner's screen, one with the pointer and one
// without, compares them and deletes both at once. They lie on the runner's own disk for that moment, and are
// never kept, printed or uploaded. It runs on GitHub's runners alone, and never on a person's Mac.
import Cocoa
import IOKit.hidsystem

let what = CommandLine.arguments.dropFirst().first ?? "look"

func number(_ rect: CGRect) -> String {
    "from \(Int(rect.minX)),\(Int(rect.minY)), \(Int(rect.width)) by \(Int(rect.height))"
}

guard let app = NSWorkspace.shared.runningApplications.first(where: {
    ($0.executableURL?.lastPathComponent ?? "").hasPrefix("qemu-system")
}) else {
    print("no QEMU runs")
    exit(1)
}
let program = AXUIElementCreateApplication(app.processIdentifier)

func value(_ of: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    return AXUIElementCopyAttributeValue(of, name as CFString, &found) == .success ? found : nil
}

func elements(_ of: AXUIElement, _ name: String) -> [AXUIElement] {
    value(of, name) as? [AXUIElement] ?? []
}

func frame() -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    let own = all.filter {
        ($0[kCGWindowOwnerPID as String] as? Int32) == app.processIdentifier
            && ($0[kCGWindowLayer as String] as? Int) == 0
    }
    let frames = own.compactMap { CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary) }
    return frames.max { $0.width * $0.height < $1.width * $1.height }
}

func pointer() -> CGPoint { CGEvent(source: nil)?.location ?? .zero }

func post(_ type: CGEventType, _ at: CGPoint, _ dx: Int64 = 0, _ dy: Int64 = 0) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: .left)
    event?.setIntegerValueField(.mouseEventDeltaX, value: dx)
    event?.setIntegerValueField(.mouseEventDeltaY, value: dy)
    event?.post(tap: .cghidEventTap)
    usleep(30_000)
}

func key(_ code: CGKeyCode, _ flags: CGEventFlags) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        event?.flags = flags
        event?.post(tap: .cghidEventTap)
        usleep(80_000)
    }
}

func menu(_ bar: String, _ item: String) -> Bool {
    guard let menus = value(program, kAXMenuBarAttribute) else { return false }
    for one in elements(menus as! AXUIElement, kAXChildrenAttribute)
    where value(one, kAXTitleAttribute) as? String == bar {
        for menu in elements(one, kAXChildrenAttribute) {
            for entry in elements(menu, kAXChildrenAttribute) {
                let title = value(entry, kAXTitleAttribute) as? String ?? ""
                if item.isEmpty { print("  menu \(bar): '\(title)'") }
                if title == item {
                    return AXUIElementPerformAction(entry, kAXPressAction as CFString) == .success
                }
            }
        }
    }
    return false
}

func look(_ when: String) {
    let windows = elements(program, kAXWindowsAttribute)
    let title = windows.first.flatMap { value($0, kAXTitleAttribute) as? String } ?? "(no title can be read)"
    let full = windows.first.flatMap { value($0, "AXFullScreen") as? Bool }
    let at = pointer()
    print("\(when): window \(frame().map(number) ?? "none"), '\(title)', full screen \(full.map { "\($0)" } ?? "?"); pointer \(Int(at.x)),\(Int(at.y)); in front: \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "?")")
}

/// How many points about the pointer differ between a picture with it and one without: 0 if it is hidden.
func pointerSeen() -> String {
    let folder = NSTemporaryDirectory()
    var pictures: [NSBitmapImageRep] = []
    for (name, more) in [("with", ["-C"]), ("without", [])] {
        let file = folder + "pointer-\(name).png"
        let run = Process()
        run.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        run.arguments = ["-x"] + more + [file]
        do { try run.run() } catch { return "no picture" }
        run.waitUntilExit()
        guard let data = FileManager.default.contents(atPath: file), let picture = NSBitmapImageRep(data: data)
        else { return "no picture" }
        pictures.append(picture)
        try? FileManager.default.removeItem(atPath: file)
    }
    let scale = Double(pictures[0].pixelsWide) / Double(NSScreen.main!.frame.width)
    let at = pointer()
    var differ = 0
    for dx in -20..<30 {
        for dy in -20..<30 {
            let x = Int((at.x + Double(dx)) * scale), y = Int((at.y + Double(dy)) * scale)
            guard x >= 0, y >= 0, x < pictures[0].pixelsWide, y < pictures[0].pixelsHigh else { continue }
            if pictures[0].colorAt(x: x, y: y) != pictures[1].colorAt(x: x, y: y) { differ += 1 }
        }
    }
    return "\(differ) points of it are seen"
}

let screen = NSScreen.main!
switch what {
case "screen":
    print("screen \(Int(screen.frame.width)) by \(Int(screen.frame.height)) points, \(screen.backingScaleFactor) pixels a point; may control others: \(AXIsProcessTrusted())")
case "look":
    look("now")
case "click":
    app.activate()
    usleep(700_000)
    guard let window = frame() else { print("no window"); exit(1) }
    let middle = CGPoint(x: window.midX, y: window.midY)
    post(.mouseMoved, middle)
    look("before the click")
    post(.leftMouseDown, middle)
    post(.leftMouseUp, middle)
    usleep(700_000)
    look("after the click")
case "away":
    // A person's movement: small steps from where the pointer is, to the left and up, for 1500 points.
    for _ in 0..<150 {
        let at = pointer()
        post(.mouseMoved, CGPoint(x: max(at.x - 10, 1), y: max(at.y - 7, 40)), -10, -7)
    }
    look("after a long movement to the upper left")
case "pointer":
    print("the pointer at \(Int(pointer().x)),\(Int(pointer().y)): \(pointerSeen())")
case "hand":
    // As a mouse reports it: how far, and not where to.
    var system: io_connect_t = 0
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
    let opened = IOServiceOpen(service, mach_task_self_, UInt32(kIOHIDParamConnectType), &system)
    var said: kern_return_t = 0
    let before = pointer()
    for _ in 0..<60 {
        var data = NXEventData()
        data.mouseMove.dx = -10
        data.mouseMove.dy = -7
        said = IOHIDPostEvent(system, UInt32(NX_MOUSEMOVED), IOGPoint(x: -10, y: -7), &data,
            UInt32(kNXEventDataVersion), 0, IOOptionBits(kIOHIDSetRelativeCursorPosition))
        usleep(20_000)
    }
    print("moved by hand (opened \(opened), posted \(said)): from \(Int(before.x)),\(Int(before.y)) to \(Int(pointer().x)),\(Int(pointer().y))")
    look("after it")
case "release":
    key(5, [.maskControl, .maskAlternate])
    usleep(500_000)
    look("after Control, Option and G")
case "menus":
    _ = menu("View", "")
case "fit":
    print("View, Zoom To Fit: \(menu("View", "Zoom To Fit"))")
    usleep(500_000)
    look("after it")
case "green":
    let windows = elements(program, kAXWindowsAttribute)
    if let window = windows.first, let button = value(window, kAXFullScreenButtonAttribute) ?? value(window, kAXZoomButtonAttribute) {
        print("the green button: \(AXUIElementPerformAction(button as! AXUIElement, kAXPressAction as CFString) == .success)")
    } else {
        print("the window has no green button that can be read")
    }
    sleep(3)
    look("after it")
default:
    print("?")
    exit(1)
}
