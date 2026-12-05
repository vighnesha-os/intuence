// For the branch ci-control/t253 alone: QEMU's window on a Mac that a start file filled the screen with, and the two
// ways out of it, by the keys and the mouse of a program. It says what it finds in words, and nothing but those words
// leaves the job. `control-t473-window-mac.sh` calls it, and says what each answer has to be.
// For `page` it takes one picture of the runner's screen, reads it and deletes it at once. It lies on the runner's own
// disk for that moment, and is never kept, printed or uploaded. It runs on GitHub's runners alone, and never on a
// person's Mac.
import Cocoa
import IOKit.hidsystem

let what = CommandLine.arguments.dropFirst().first ?? ""
let screen = NSScreen.main!
let width = screen.frame.width, height = screen.frame.height, scale = screen.backingScaleFactor
/// The system's page, in points where it fills this screen: 1280 by 800 pixels of the machine's own, made as large as
/// the screen without its camera's strip has room for.
let room = height - screen.safeAreaInsets.top
let filled = CGSize(width: min(width, (room * 1.6).rounded()), height: min(room, (width / 1.6).rounded()))

func say(_ text: String) { print(text) }

func fail(_ text: String) -> Never {
    print(text)
    exit(1)
}

/// A pause in which this program's own loop runs, if it has anything to do.
func rest(_ seconds: Double) {
    let end = Date(timeIntervalSinceNow: seconds)
    RunLoop.main.run(until: end)
    let left = end.timeIntervalSinceNow
    if left > 0 { usleep(UInt32(left * 1_000_000)) }
}

/// The program `name` that has a window, by the system's list of windows. That list is made anew each time. The list of
/// programs is not: the first run of this job looked while the start file still asked QEMU for its version, and then
/// never saw the machine.
func running(_ name: String) -> NSRunningApplication? {
    let all = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
    for window in all where (window[kCGWindowOwnerName as String] as? String ?? "").hasPrefix(name) {
        guard let number = window[kCGWindowOwnerPID as String] as? Int32, kill(number, 0) == 0 else { continue }
        if let app = NSRunningApplication(processIdentifier: number) { return app }
    }
    return nil
}

func machine() -> NSRunningApplication? { running("qemu-system") }

// What another program shows, as the system tells a program that helps a person use it.

func value(_ of: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    return AXUIElementCopyAttributeValue(of, name as CFString, &found) == .success ? found : nil
}

func elements(_ of: AXUIElement, _ name: String) -> [AXUIElement] { value(of, name) as? [AXUIElement] ?? [] }

func text(_ of: AXUIElement, _ name: String) -> String { value(of, name) as? String ?? "" }

func frame(_ of: AXUIElement) -> CGRect? {
    guard let at = value(of, kAXPositionAttribute), let large = value(of, kAXSizeAttribute) else { return nil }
    var origin = CGPoint.zero, size = CGSize.zero
    guard AXValueGetValue(at as! AXValue, .cgPoint, &origin), AXValueGetValue(large as! AXValue, .cgSize, &size)
    else { return nil }
    return CGRect(origin: origin, size: size)
}

func windows(_ app: NSRunningApplication) -> [AXUIElement] {
    elements(AXUIElementCreateApplication(app.processIdentifier), kAXWindowsAttribute)
}

/// The largest window of `app` on the screen, as the system lists it.
func largest(_ app: NSRunningApplication) -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    let own = all.filter {
        ($0[kCGWindowOwnerPID as String] as? Int32) == app.processIdentifier
            && ($0[kCGWindowLayer as String] as? Int) == 0
    }
    let frames = own.compactMap { CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary) }
    return frames.max { $0.width * $0.height < $1.width * $1.height }
}

/// Its size, whether macOS says that it is in full screen, and where it is.
func seen(_ app: NSRunningApplication) -> String? {
    guard let at = largest(app) else { return nil }
    let full = windows(app).contains { value($0, "AXFullScreen") as? Bool == true }
    return "\(Int(at.width)) by \(Int(at.height)), \(full ? "in full screen" : "a window"), at \(Int(at.minX)),\(Int(at.minY))"
}

func front() -> String {
    let app = NSWorkspace.shared.frontmostApplication
    return app?.localizedName ?? app?.executableURL?.lastPathComponent ?? "nothing"
}

// The keys and the mouse.

let source = CGEventSource(stateID: .hidSystemState)

func key(_ code: CGKeyCode, _ down: Bool, _ flags: CGEventFlags = []) {
    let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)
    event?.flags = flags
    event?.post(tap: .cghidEventTap)
    usleep(80_000)
}

/// Holds `held` down, presses `pressed` and lets both go, as a person does.
func press(_ held: CGKeyCode, _ flags: CGEventFlags, _ pressed: CGKeyCode) {
    key(held, true, flags)
    key(pressed, true, flags)
    key(pressed, false, flags)
    usleep(300_000)
    key(held, false)
}

func pointer() -> CGPoint { CGEvent(source: nil)?.location ?? .zero }

func post(_ type: CGEventType, _ at: CGPoint) {
    let before = pointer()
    let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: at, mouseButton: .left)
    event?.setIntegerValueField(.mouseEventDeltaX, value: Int64(at.x - before.x))
    event?.setIntegerValueField(.mouseEventDeltaY, value: Int64(at.y - before.y))
    event?.post(tap: .cghidEventTap)
    usleep(20_000)
}

/// In small steps, as a hand moves it.
func move(_ to: CGPoint) {
    let from = pointer()
    let steps = max(1, Int(hypot(to.x - from.x, to.y - from.y) / 12))
    for step in 1...steps {
        let part = CGFloat(step) / CGFloat(steps)
        post(.mouseMoved, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part))
    }
}

/// A mouse that is pushed up, as the mouse itself reports it: how far, and not where to. At the edge it goes on.
func push(_ steps: Int) -> String {
    var system: io_connect_t = 0
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
    let opened = IOServiceOpen(service, mach_task_self_, UInt32(kIOHIDParamConnectType), &system)
    var posted: kern_return_t = 0
    for _ in 0..<steps {
        var data = NXEventData()
        data.mouseMove.dy = -8
        posted = IOHIDPostEvent(system, UInt32(NX_MOUSEMOVED), IOGPoint(x: 0, y: -8), &data,
            UInt32(kNXEventDataVersion), 0, IOOptionBits(kIOHIDSetRelativeCursorPosition))
        usleep(15_000)
    }
    IOServiceClose(system)
    return opened == 0 && posted == 0 ? "taken" : "refused (\(opened), \(posted))"
}

func click(_ at: CGPoint) {
    move(at)
    usleep(300_000)
    post(.leftMouseDown, at)
    usleep(80_000)
    post(.leftMouseUp, at)
}

/// What is under `at` on the screen, by its kind.
func under(_ at: CGPoint) -> String {
    var found: AXUIElement?
    let all = AXUIElementCreateSystemWide()
    guard AXUIElementCopyElementAtPosition(all, Float(at.x), Float(at.y), &found) == .success, let found
    else { return "nothing that can be read" }
    let kind = text(found, kAXSubroleAttribute)
    return kind.isEmpty ? text(found, kAXRoleAttribute) : kind
}

/// Every sentence and every button of `element` and of what is in it.
func all(_ element: AXUIElement, _ depth: Int = 0) -> (said: [String], buttons: [(String, AXUIElement)]) {
    var said: [String] = [], buttons: [(String, AXUIElement)] = []
    switch text(element, kAXRoleAttribute) {
    case kAXStaticTextRole: said.append(text(element, kAXValueAttribute))
    case kAXButtonRole: buttons.append((text(element, kAXTitleAttribute), element))
    default: break
    }
    if depth < 8 {
        for child in elements(element, kAXChildrenAttribute) {
            let more = all(child, depth + 1)
            said += more.said
            buttons += more.buttons
        }
    }
    return (said, buttons)
}

/// A question that the machine's program asks: a window or a sheet of it whose buttons have names, which the three
/// buttons of a window's frame have not.
func question(_ app: NSRunningApplication) -> (said: [String], buttons: [(String, AXUIElement)])? {
    for window in windows(app) {
        var found = all(window)
        found.buttons.removeAll { $0.0.isEmpty }
        if !found.buttons.isEmpty { return found }
    }
    return nil
}

// The page, from one picture.

func page() {
    let file = NSTemporaryDirectory() + "page.png"
    let run = Process()
    run.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    run.arguments = ["-x", "-m", file]
    do { try run.run() } catch { fail("no picture: the program for it did not start") }
    run.waitUntilExit()
    let data = FileManager.default.contents(atPath: file)
    try? FileManager.default.removeItem(atPath: file)
    if FileManager.default.fileExists(atPath: file) { fail("the picture could not be deleted") }
    guard let data, let picture = NSBitmapImageRep(data: data) else { fail("no picture") }

    // The page's own background is 0B111A and its letters are D0E0F0 (framekernel/src/fbconsole.rs). Around the page
    // a filled screen is black, which has less blue.
    enum Kind { case page, letter, black, other }
    func kind(_ x: Int, _ y: Int) -> Kind {
        guard let c = picture.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { return .other }
        let (r, g, b) = (c.redComponent * 255, c.greenComponent * 255, c.blueComponent * 255)
        if r > 110, g > 110, b > 110 { return .letter }
        if r < 30, g < 40, b > 14, b < 60, b > r + 5 { return .page }
        return r < 12 && g < 12 && b < 15 ? .black : .other
    }
    let points = Double(picture.pixelsWide) / Double(width)
    var rows = [Int](repeating: 0, count: picture.pixelsHigh), columns = [Int](repeating: 0, count: picture.pixelsWide)
    var letters: [(Int, Int)] = []
    var black = 0, other = 0
    for y in 0..<picture.pixelsHigh {
        for x in 0..<picture.pixelsWide {
            switch kind(x, y) {
            case .page:
                rows[y] += 1
                columns[x] += 1
            case .letter: letters.append((x, y))
            case .black: black += 1
            case .other: other += 1
            }
        }
    }
    // A row or a column is the page's if a third of what it can have is the page's background.
    guard let top = rows.firstIndex(where: { $0 * 3 > picture.pixelsWide }),
        let bottom = rows.lastIndex(where: { $0 * 3 > picture.pixelsWide }),
        let left = columns.firstIndex(where: { $0 * 3 > bottom - top }),
        let right = columns.lastIndex(where: { $0 * 3 > bottom - top })
    else {
        let middle = picture.colorAt(x: picture.pixelsWide / 2, y: picture.pixelsHigh / 2)?.usingColorSpace(.sRGB)
        fail("no page is seen; \(black) points are black, \(letters.count) light, \(other) neither; the middle is \(middle.map { "\($0.redComponent * 255), \($0.greenComponent * 255), \($0.blueComponent * 255)" } ?? "?")")
    }
    let wide = Double(right - left + 1), high = Double(bottom - top + 1)
    say("the page is \(Int((wide / points).rounded())) by \(Int((high / points).rounded())), at \(Int(Double(left) / points)),\(Int(Double(top) / points)), on a screen of \(Int(width)) by \(Int(height))")
    // Its letters, in parts of a hundred of its own width and height: a page that was cut off would have them at its
    // edge, or not all of them.
    let within = letters.filter { $0.0 >= left && $0.0 <= right && $0.1 >= top && $0.1 <= bottom }
    guard let first = within.map(\.0).min(), let last = within.map(\.0).max(),
        let upper = within.map(\.1).min(), let lower = within.map(\.1).max()
    else { fail("no letters are seen") }
    func part(_ at: Int, _ from: Int, _ of: Double) -> Int { Int((Double(at - from) * 100 / of).rounded()) }
    say("its letters are from \(part(first, left, wide)) to \(part(last, left, wide)) % of its width, and from \(part(upper, top, high)) to \(part(lower, top, high)) % of its height")
}

switch what {
case "screen":
    let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
    let locked = session["CGSSessionScreenIsLocked"] as? Bool ?? false
    let asleep = CGDisplayIsAsleep(CGMainDisplayID()) != 0
    say("\(asleep ? "asleep" : "awake") and \(locked ? "locked" : "not locked")")
case "whole":
    say("\(Int(width)) by \(Int(height))")
case "pixels":
    say("\(scale) pixels a point")
case "usual":
    // The machine's 1280 by 800 pixels one to one, with the title above them.
    say("\(Int(1280 / scale)) by \(Int(800 / scale) + 32)")
case "filled":
    say("\(Int(filled.width)) by \(Int(filled.height))")
case "rights":
    say("a program may \(AXIsProcessTrusted() ? "" : "not ")use others here")
case "settled":
    // The window, once it has been the same for 3 seconds.
    var last = "", same = 0
    for _ in 0..<300 {
        let now = machine().flatMap(seen) ?? "no window"
        same = now == last ? same + 1 : 0
        last = now
        if same >= 15, now != "no window" { break }
        rest(0.2)
    }
    say(last)
case "front":
    say(front())
case "page":
    page()
case "switch":
    press(55, .maskCommand, 48)
case "enter":
    key(36, true)
    key(36, false)
case "control-c":
    press(59, .maskControl, 8)
case "full", "back":
    // Terminal's own window in full screen, or out of it.
    let wish: CFBoolean = what == "full" ? kCFBooleanTrue : kCFBooleanFalse
    guard let app = running("Terminal"),
        let window = windows(app).first(where: { what == "full" || value($0, "AXFullScreen") as? Bool == true })
    else { fail("Terminal has no such window") }
    let said = AXUIElementSetAttributeValue(window, "AXFullScreen" as CFString, wish)
    rest(4)
    say("\(said == .success ? "done" : "refused (\(said.rawValue))"): Terminal has \(seen(app) ?? "no window")")
case "top":
    // The mouse at the very top, held there until the red button is back. For the machine it is clicked then.
    let name = CommandLine.arguments.dropFirst(2).first ?? ""
    guard let app = running(name) else { fail("\(name) does not run") }
    move(CGPoint(x: width / 2, y: height / 2))
    let taken = push(Int(height / 2 / 8) + 20)
    say("the mouse was pushed up, which was \(taken), and is at \(Int(pointer().x)),\(Int(pointer().y))")
    var places: [String] = []
    for look in 0..<60 {
        // By turns as a mouse reports it and as a program says where it is.
        if look % 2 == 0 { _ = push(10) } else { move(CGPoint(x: width / 2 + CGFloat(look % 4), y: 0)) }
        rest(0.2)
        guard let window = windows(app).first(where: { value($0, "AXFullScreen") as? Bool == true }),
            let button = value(window, kAXCloseButtonAttribute), let at = frame(button as! AXUIElement)
        else { continue }
        let middle = CGPoint(x: at.midX, y: at.midY)
        let place = "\(Int(middle.x)),\(Int(middle.y)) with \(under(middle)) there"
        if places.last != place { places.append(place) }
        guard middle.y > 0, under(middle) == kAXCloseButtonSubrole, look > 4 else { continue }
        // Along the top first, so that the buttons stay.
        move(CGPoint(x: middle.x, y: 0))
        move(middle)
        rest(0.5)
        guard under(middle) == kAXCloseButtonSubrole else { continue }
        say("the buttons are back; the red one was at: \(places.joined(separator: "; "))")
        if name.hasPrefix("qemu") {
            click(middle)
            say("the red button was clicked")
        }
        exit(0)
    }
    fail("the buttons did not come back; the red one was at: \(places.isEmpty ? "no place that can be read" : places.joined(separator: "; "))")
case "question":
    // What the machine's program asks, in its own words, and a yes. It may ask nothing and end.
    for _ in 0..<50 {
        guard let app = machine() else {
            say("it asked nothing, and ended")
            exit(0)
        }
        if let asked = question(app) {
            say("it asks: \(asked.said.filter { !$0.isEmpty }.map { "'\($0)'" }.joined(separator: " "))")
            say("its buttons: \(asked.buttons.map { "'\($0.0)'" }.joined(separator: " "))")
            let yes = asked.buttons.first { one in
                ["quit", "yes", "ok"].contains { one.0.lowercased().hasPrefix($0) }
            }
            guard let yes, let at = frame(yes.1) else { fail("none of them is a yes") }
            click(CGPoint(x: at.midX, y: at.midY))
            say("'\(yes.0)' was clicked")
            exit(0)
        }
        rest(0.2)
    }
    let left = machine().map { windows($0).map { "\(text($0, kAXSubroleAttribute)) '\(text($0, kAXTitleAttribute))'" } } ?? []
    fail("it asked nothing that can be read, and did not end; its windows: \(left.joined(separator: ", "))")
default:
    fail("?")
}
