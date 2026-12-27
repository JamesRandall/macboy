import CBoy
import Foundation

public typealias JSON = [String: Any]

public struct BoyError: LocalizedError, Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

public struct Picture: Sendable {
    /// The console's own screen. (A Super Game Boy's border goes round that, and makes it 256 by 224.)
    public static let width = 160, height = 144
    public private(set) var width = Self.width, height = Self.height
    /// RGBA, a byte each.
    public var pixels = [UInt32](repeating: 0xFF00_0000, count: width * height)
    /// Its dots were square.
    public var aspect: Double { Double(width) / Double(height) }
    public var number: UInt64 = 0
    public init() {}
    init(width: Int, height: Int, from p: UnsafePointer<UInt32>, number: UInt64) {
        (self.width, self.height, self.number) = (width, height, number)
        pixels = Array(UnsafeBufferPointer(start: p, count: width * height))
    }
}

/// The buttons, as the core numbers them.
public struct PadButtons: OptionSet, Sendable, Hashable, Codable {
    public let rawValue: UInt16
    public init(rawValue: UInt16) { self.rawValue = rawValue }
    public static let names = ["a", "b", "select", "start", "right", "left", "up", "down"]
    public init?(name: String) {
        // (“2:a” is the second player's, which only a Super Game Boy has.)
        let second = name.hasPrefix("2:")
        guard let i = Self.names.firstIndex(of: String(name.lowercased().dropFirst(second ? 2 : 0))) else { return nil }
        self.init(rawValue: 1 << UInt16(second ? i + 8 : i))
    }
    /// The same, but the second player's.
    public var second: PadButtons { PadButtons(rawValue: rawValue << 8) }
    public static let a = PadButtons(rawValue: 1), b = PadButtons(rawValue: 2), select = PadButtons(rawValue: 4), start = PadButtons(rawValue: 8)
    public static let right = PadButtons(rawValue: 0x10), left = PadButtons(rawValue: 0x20), up = PadButtons(rawValue: 0x40), down = PadButtons(rawValue: 0x80)
}

/// A console with a cartridge in: the Rust core's session. Not thread-safe: use it from one thread at a time.
public final class Boy: @unchecked Sendable {
    public enum Stop: Int32 { case ran, frame, debugger }
    public static let soundRate = Double(BOY_SOUND_RATE)
    public static let thumbnailSize = (width: Int(BOY_THUMB_WIDTH), height: Int(BOY_THUMB_HEIGHT))

    private let s: OpaquePointer
    /// Its clocks, a second: they're what time's counted in.
    public let hz: Double
    public let refreshRate: Double

    /// How it's to be set up. See the core's Session::new.
    public struct Setup: Sendable {
        /// "auto" (whichever suits the cartridge), "dmg", "pocket", "super" or "color".
        public var model = "auto"
        /// Files with consoles' own boot ROMs: whichever's for this model is used, or MacBoy's own if none is.
        public var boots: [String] = []
        /// Whether to see it start.
        public var opening = false
        /// The colours a grey game has on a Color: by its name, or whichever its title comes to.
        public var scheme = ""
        /// The four greys, lightest first, as 0xRRGGBB.
        public var shades: [Int] = [0xFFFFFF, 0xAAAAAA, 0x555555, 0x000000]
        public var border = true
        public var printer = false
        public var time = Date.now
        public init() {}
    }

    /// A ROM, or a program's source, which is assembled.
    public init(path: String, _ setup: Setup = .init()) throws {
        var error: UnsafeMutablePointer<CChar>?
        // (Cartridges' clocks have the time it is here.)
        var how: JSON = ["path": path, "model": setup.model, "boots": setup.boots, "opening": setup.opening, "shades": setup.shades, "border": setup.border, "printer": setup.printer,
                         "time": Int(setup.time.timeIntervalSince1970) + TimeZone.current.secondsFromGMT(for: setup.time)]
        if !setup.scheme.isEmpty { how["scheme"] = setup.scheme }
        let json = String(decoding: try JSONSerialization.data(withJSONObject: how), as: UTF8.self)
        guard let made = boy_new(json, &error) else { throw BoyError(Self.take(error) ?? "The console couldn’t start.") }
        s = made
        hz = boy_hz(made)
        refreshRate = boy_refresh_rate(made)
    }

    deinit { boy_free(s) }

    private static func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { boy_string_free(p) }
        return String(cString: p)
    }

    public func run(clocks: UInt64) -> Stop { Stop(rawValue: boy_run(s, clocks)) ?? .ran }
    public var now: UInt64 { boy_now(s) }
    /// The program's gone wrong: there's no code where it is.
    public var isCrashed: Bool { boy_crashed(s) }

    public func picture() -> Picture {
        var n: UInt64 = 0, w: UInt32 = 0, h: UInt32 = 0
        guard let px = boy_frame(s, &w, &h, &n) else { return Picture() }
        return Picture(width: Int(w), height: Int(h), from: px, number: n)
    }

    /// Video memory as a picture: "tiles", "map", "sprites", "sprite", "palette", "paper" or "screen".
    public func picture(of what: String, _ arguments: JSON = [:]) -> (width: Int, height: Int, pixels: [UInt32])? {
        guard let json = try? JSONSerialization.data(withJSONObject: arguments) else { return nil }
        var w: UInt32 = 0, h: UInt32 = 0, n = 0
        guard let p = boy_picture(s, what, String(decoding: json, as: UTF8.self), &w, &h, &n) else { return nil }
        defer { boy_bytes_free(p, n) }
        let px = [UInt32](unsafeUninitializedCapacity: n / 4) { b, count in
            memcpy(b.baseAddress!, p, n / 4 * 4)
            count = n / 4
        }
        return (Int(w), Int(h), px)
    }

    /// `soundRate` a second, left and right.
    public func takeAudio(_ buffer: inout [Int16]) -> Int {
        buffer.withUnsafeMutableBufferPointer { boy_audio(s, $0.baseAddress, $0.count) }
    }

    public func input(_ b: PadButtons) { boy_input(s, b.rawValue) }
    /// Which way it's leaning, from -1 to 1, for a cartridge that can tell.
    public func tilt(x: Double, y: Double) { boy_tilt(s, Int16(max(-1, min(1, x)) * 16384), Int16(max(-1, min(1, y)) * 16384)) }
    /// How much of the time from then till now the cartridge's motor's been on.
    public func shaking(since: UInt64) -> Double { boy_shaking(s, since) }

    // MARK: Commands

    private static func command(_ s: OpaquePointer?, _ name: String, _ arguments: JSON) throws -> Any {
        let json = try JSONSerialization.data(withJSONObject: arguments)
        let reply = take(boy_command(s, name, String(decoding: json, as: UTF8.self))) ?? "{}"
        let r = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as? JSON ?? [:]
        if let e = r["error"] as? String { throw BoyError(e) }
        return r["ok"] ?? NSNull()
    }

    @discardableResult
    public func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try Self.command(s, name, arguments) }
    public func object(_ name: String, _ arguments: JSON = [:]) -> JSON { (try? command(name, arguments)) as? JSON ?? [:] }
    public func list(_ name: String, _ arguments: JSON = [:]) -> [JSON] { (try? command(name, arguments)) as? [JSON] ?? [] }
    /// The few commands that don't need a console: "look", "build", "buttons", "boot", "schemes".
    @discardableResult
    public static func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try command(nil, name, arguments) }

    /// Memory as the processor sees it, but without setting anything off.
    public func peek(_ address: UInt32, _ count: Int) -> [UInt8] {
        var b = [UInt8](repeating: 0, count: count)
        boy_peek(s, address, &b, count)
        return b
    }
    @discardableResult
    public func poke(_ address: UInt32, _ bytes: [UInt8]) -> Bool { boy_poke(s, address, bytes, bytes.count) }

    /// Somewhere in memory as people write it: which bank, and where the processor finds it. Other numbers are just hex.
    public static func hex(_ v: Any?) -> String {
        let n = UInt32(truncatingIfNeeded: (v as? NSNumber)?.int64Value ?? 0)
        guard n >> 28 == 1 else { return String(format: "$%04X", n) }
        return n >> 16 & 0xFFF == 0xFFF ? String(format: "BOOT:%04X", n & 0xFFFF) : String(format: "%02X:%04X", n >> 16 & 0xFFF, n & 0xFFFF)
    }

    // MARK: States, and what the cartridge keeps

    private func data(_ get: (UnsafeMutablePointer<Int>) -> UnsafeMutablePointer<UInt8>?) -> Data {
        var n = 0
        guard let p = get(&n) else { return Data() }
        defer { boy_bytes_free(p, n) }
        return Data(bytes: p, count: n)
    }
    public func saveState() -> Data { data { boy_save_state(s, $0) } }
    public func loadState(_ d: Data) throws {
        let e = d.withUnsafeBytes { boy_load_state(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        if let e = Self.take(e) { throw BoyError(e) }
    }
    /// What the cartridge keeps, clock and all: empty if it's nothing to keep it with.
    public var ram: Data { data { boy_ram(s, $0) } }
    @discardableResult
    public func loadRAM(_ d: Data) -> Bool {
        d.withUnsafeBytes { boy_load_ram(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
    }

    public func thumbnail(_ index: Int) -> (at: UInt64, pixels: [UInt32]) {
        var p = [UInt32](repeating: 0, count: Self.thumbnailSize.width * Self.thumbnailSize.height)
        return (boy_thumbnail(s, index, &p), p)
    }
}
