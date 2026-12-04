// For the branch ci-control/t253 alone: what a click in QEMU's window on a Mac does with the pointer, and how
// large that window is. It says what it sees in words, takes no picture, and nothing leaves the job.
import Cocoa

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
