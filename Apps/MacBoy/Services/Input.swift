import AppKit
import Carbon.HIToolbox
import CoreHaptics
import GameController
import BoyKit

/// What a key does.
enum KeyAction: String, CaseIterable, Identifiable, Codable {
    case up, down, left, right, a, b, start, select
    case tiltUp, tiltDown, tiltLeft, tiltRight
    case up2, down2, left2, right2, a2, b2, start2, select2
    static let first = Array(allCases[..<8]), leaning = Array(allCases[8..<12]), second = Array(allCases[12...])
    var id: String { rawValue }
    /// None if it's for leaning.
    var button: PadButtons? { rawValue.hasSuffix("2") ? PadButtons(name: "2:" + rawValue.dropLast()) : PadButtons(name: rawValue) }
    var lean: (x: Double, y: Double)? {
        switch self {
        case .tiltUp: (0, -1)
        case .tiltDown: (0, 1)
        case .tiltLeft: (-1, 0)
        case .tiltRight: (1, 0)
        default: nil
        }
    }
    var name: String {
        if rawValue.hasSuffix("2") { return KeyAction(rawValue: String(rawValue.dropLast()))!.name }
        return switch self {
        case .tiltUp, .tiltDown, .tiltLeft, .tiltRight: "Lean \(rawValue.dropFirst(4).lowercased())"
        case .up, .down, .left, .right: "D-pad \(rawValue)"
        case .start, .select: rawValue.capitalized
        default: rawValue.uppercased()
        }
    }

    /// Where they are on the console: B, then A to the right of it.
    static let standard: [UInt16: KeyAction] = {
        let l: [(Int, KeyAction)] = [
            (kVK_UpArrow, .up), (kVK_DownArrow, .down), (kVK_LeftArrow, .left), (kVK_RightArrow, .right), (kVK_ANSI_Z, .b), (kVK_ANSI_X, .a),
            (kVK_Return, .start), (kVK_Space, .select), (kVK_ANSI_I, .tiltUp), (kVK_ANSI_K, .tiltDown), (kVK_ANSI_J, .tiltLeft), (kVK_ANSI_L, .tiltRight),
        ]
        return Dictionary(uniqueKeysWithValues: l.map { (UInt16($0.0), $0.1) })
    }()

    static func load() -> [UInt16: KeyAction] {
        guard let d = AppSettings.store.data(forKey: "keyMap"), let m = try? JSONDecoder().decode([UInt16: KeyAction].self, from: d) else { return standard }
        return m
    }
    static func save(_ m: [UInt16: KeyAction]) { AppSettings.store.set(try? JSONEncoder().encode(m), forKey: "keyMap") }

    static func keyName(_ code: UInt16) -> String {
        let named: [Int: String] = [
            kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_Return: "Return", kVK_Space: "Space", kVK_Tab: "Tab",
            kVK_Delete: "Delete", kVK_Escape: "Esc", kVK_Shift: "Shift", kVK_RightShift: "Right Shift", kVK_Control: "Control", kVK_Option: "Option",
            kVK_RightOption: "Right Option", kVK_ANSI_KeypadEnter: "Enter",
        ]
        if let n = named[Int(code)] { return n }
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let p = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return "Key \(code)" }
        let data = Unmanaged<CFData>.fromOpaque(p).takeUnretainedValue() as Data
        var dead: UInt32 = 0, n = 0, chars = [UniChar](repeating: 0, count: 4)
        data.withUnsafeBytes {
            _ = UCKeyTranslate($0.bindMemory(to: UCKeyboardLayout.self).baseAddress!, code, UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                               OptionBits(kUCKeyTranslateNoDeadKeysBit), &dead, 4, &n, &chars)
        }
        let s = String(utf16CodeUnits: chars, count: n).uppercased()
        return s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Key \(code)" : s
    }
}

/// The keyboard and the Mac's game controllers, as the console's buttons.
@MainActor
final class InputCenter {
    static let shared = InputCenter()
    private var keys: Set<UInt16> = []
    private weak var host: EmulatorHost?
    private(set) var controllers: [GCController] = []

    private init() {
        for n in [Notification.Name.GCControllerDidConnect, .GCControllerDidDisconnect] {
            NotificationCenter.default.addObserver(forName: n, object: nil, queue: .main) { _ in MainActor.assumeIsolated { InputCenter.shared.refresh() } }
        }
        refresh()
    }

    func attach(_ h: EmulatorHost?) { host = h; update() }

    private func refresh() {
        controllers = GCController.controllers().filter { $0.extendedGamepad != nil }
        motors = []
        shaken = 0
        for c in controllers {
            c.extendedGamepad?.valueChangedHandler = { _, _ in MainActor.assumeIsolated { InputCenter.shared.update() } }
        }
        update()
    }

    func key(_ code: UInt16, down: Bool) -> Bool {
        guard AppSettings.shared.keyMap[code] != nil else { return false }
        if down { keys.insert(code) } else { keys.remove(code) }
        update()
        return true
    }
    func releaseKeys() { keys.removeAll(); update() }

    func update() {
        let map = AppSettings.shared.keyMap
        var b: PadButtons = [], lean = (x: 0.0, y: 0.0)
        for k in keys {
            guard let a = map[k] else { continue }
            if let x = a.button { b.insert(x) }
            if let l = a.lean { lean = (lean.x + l.x, lean.y + l.y) }
        }
        // (The second controller's the second player's, if it's a Super Game Boy: on the others it does nothing.)
        for (i, c) in controllers.prefix(2).enumerated() {
            guard let g = c.extendedGamepad else { continue }
            var held: PadButtons = []
            read(g, &held)
            b.insert(i == 0 ? held : held.second)
            if i == 0 { lean = (lean.x + Double(g.rightThumbstick.xAxis.value), lean.y - Double(g.rightThumbstick.yAxis.value)) }
        }
        host?.setInput(b, leaning: lean)
    }

    // MARK: Cartridges that shake

    private var motors: [(CHHapticEngine, CHHapticAdvancedPatternPlayer)] = []
    private var shaken = 0.0
    /// The first controller shakes as hard as the cartridge would, if it can.
    func shake(_ v: Double) {
        guard abs(v - shaken) > 0.05 || v == 0 && shaken != 0 else { return }
        shaken = v
        if motors.isEmpty, let h = controllers.first?.haptics, let e = h.createEngine(withLocality: .default) {
            let hum = CHHapticEvent(eventType: .hapticContinuous, parameters: [.init(parameterID: .hapticIntensity, value: 1), .init(parameterID: .hapticSharpness, value: 0.4)], relativeTime: 0, duration: 30)
            guard (try? e.start()) != nil, let p = try? CHHapticPattern(events: [hum], parameters: []), let player = try? e.makeAdvancedPlayer(with: p) else { return }
            player.loopEnabled = true
            motors = [(e, player)]
        }
        for (_, p) in motors {
            if v > 0 {
                try? p.sendParameters([.init(parameterID: .hapticIntensityControl, value: Float(v), relativeTime: 0)], atTime: 0)
                try? p.start(atTime: 0)
            } else { try? p.stop(atTime: 0) }
        }
    }

    private func read(_ g: GCExtendedGamepad, _ held: inout PadButtons) {
        // By where they are, and not what they're called.
        let buttons: [(GCControllerButtonInput?, PadButtons)] = [
            (g.buttonA, .b), (g.buttonB, .a), (g.buttonX, .b), (g.buttonY, .a), (g.buttonMenu, .start), (g.buttonOptions, .select), (g.dpad.up, .up), (g.dpad.down, .down), (g.dpad.left, .left), (g.dpad.right, .right),
        ]
        for (b, x) in buttons where b?.isPressed == true { held.insert(x) }
        let l = g.leftThumbstick
        if l.xAxis.value < -0.5 { held.insert(.left) }
        if l.xAxis.value > 0.5 { held.insert(.right) }
        if l.yAxis.value > 0.5 { held.insert(.up) }
        if l.yAxis.value < -0.5 { held.insert(.down) }
    }
}
