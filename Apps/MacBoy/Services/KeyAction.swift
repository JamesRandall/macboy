import BoyKit
import Foundation
#if os(macOS)
import Carbon.HIToolbox
#endif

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
}
