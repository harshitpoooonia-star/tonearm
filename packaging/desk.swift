// What the checks on real Macs need and a shell can't do: a real mouse, and what windows there are.
import AppKit
let a = Array(CommandLine.arguments.dropFirst()), v = a.compactMap(Double.init)
struct Window { let owner: String, id: Int, layer: Int, at: CGRect }
func windows() -> [Window] {
    (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]).map {
        Window(owner: $0["kCGWindowOwnerName"] as? String ?? "", id: $0["kCGWindowNumber"] as! Int, layer: $0["kCGWindowLayer"] as! Int, at: CGRect(dictionaryRepresentation: $0["kCGWindowBounds"] as! CFDictionary)!)
    }
}
func click(_ x: Double, _ y: Double) {
    for k in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: k, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!.post(tap: .cghidEventTap); usleep(100_000)
    }
}
let ours = windows().filter { $0.owner.lowercased() == "tonearm" }
let window = ours.first { $0.layer == 0 && $0.at.width > 900 }
switch a.first {
case "click": click(v[0], v[1])
case "desktop": // a place of the 2880 x 1800 room on the desktop, and for a closer view how near and around where
    let b = CGDisplayBounds(CGMainDisplayID()), near = v.count > 2 ? v[2...4].map { $0 } : [1, 1440, 900]
    let s = max(b.width / 2880, b.height / 1800) * near[0]
    click(b.width / 2 + (v[0] - near[1]) * s, b.height / 2 + (v[1] - near[2]) * s)
case "room": // the same in Tonearm's window, which the room fills
    let w = window!.at, s = w.width / 2880
    click(w.minX + v[0] * s, w.minY + v[1] * s)
case "display": // at least so many points, the smallest there is
    let modes = (CGDisplayCopyAllDisplayModes(CGMainDisplayID(), nil) as! [CGDisplayMode]).sorted { $0.width * $0.height < $1.width * $1.height }
    print("display modes", modes.map { "\($0.width)x\($0.height)" })
    if let m = modes.first(where: { Double($0.width) >= v[0] && Double($0.height) >= v[1] }) {
        var c: CGDisplayConfigRef?
        CGBeginDisplayConfiguration(&c); CGConfigureDisplayWithDisplayMode(c, CGMainDisplayID(), m, nil)
        print("now \(m.width)x\(m.height)", CGCompleteDisplayConfiguration(c, .forSession) == .success)
    }
case "sweep": // along the bottom of the screen
    let b = CGDisplayBounds(CGMainDisplayID())
    for x in stride(from: b.width * 0.08, to: b.width * 0.2, by: 8) {
        CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: x, y: b.maxY - 6), mouseButton: .left)!.post(tap: .cghidEventTap); usleep(45_000)
    }
case "window": print(window.map { "\($0.id)" } ?? "")
case "on-desktop": print(ours.contains { $0.layer < 0 } ? "yes" : "no")
case "dark": // whether a picture of the window is black at this place of the room
    let i = NSBitmapImageRep(data: try! Data(contentsOf: URL(fileURLWithPath: a[1])))!, k = Double(i.pixelsWide) / 2880
    let c = i.colorAt(x: Int(v[v.count - 2] * k), y: Int(v[v.count - 1] * k))!.usingColorSpace(.sRGB)!
    print("sleeve", c.redComponent, c.greenComponent, c.blueComponent)
    exit(c.redComponent + c.greenComponent + c.blueComponent < 0.24 ? 0 : 1)
case "dot": // a small picture turning like the record, for so many seconds: what the system takes for that alone
    _ = NSApplication.shared; NSApp.setActivationPolicy(.accessory)
    let w = NSWindow(contentRect: CGRect(x: 200, y: 200, width: 200, height: 200), styleMask: .borderless, backing: .buffered, defer: false)
    w.contentView!.wantsLayer = true
    let dot = CALayer(), turn = CABasicAnimation(keyPath: "transform.rotation.z")
    dot.frame = CGRect(x: 60, y: 60, width: 80, height: 80); dot.contents = NSImage(contentsOfFile: "tests/covers/sun.png")
    turn.toValue = Double.pi * 2; turn.duration = 1.8; turn.repeatCount = .infinity
    turn.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 30, preferred: 30)
    w.contentView!.layer!.addSublayer(dot); dot.add(turn, forKey: nil)
    w.orderFrontRegardless(); RunLoop.main.run(until: Date(timeIntervalSinceNow: v[0]))
case "dialog": // waits for the system's dialog for files, which another process draws
    for n in 0..<90 {
        if let w = windows().first(where: { $0.owner.hasPrefix("Open and Save") || $0.owner.lowercased() == "tonearm" && $0.layer >= 0 && $0.id != window?.id && $0.at.width > 300 && $0.at.height > 150 }) {
            print("the dialog came after \(n) s:", w)
            exit(0)
        }
        sleep(1)
    }
    print("no dialog came"); windows().forEach { print($0) }
    exit(1)
case "allow": // the button on the right of macOS's question about permission
    for _ in 0..<45 {
        if let w = windows().first(where: { $0.owner == "UserNotificationCenter" }) {
            print("macOS asks at \(w.at)")
            if a.count > 1 { click(w.at.midX + w.at.width / 4, w.at.maxY - 30) }
            exit(0)
        }
        sleep(1)
    }
    windows().forEach { print($0) }
    exit(1)
default: windows().forEach { print($0) }
}
