import BoyKit
import Foundation
import Observation

/// What Settings remembers.
@MainActor @Observable
final class AppSettings {
    static let shared = AppSettings()
    /// Self-tests keep their settings (and files) apart from the user's.
    nonisolated static let selfTestFolder: URL? = ProcessInfo.processInfo.environment["MACBOY_SELFTEST"].map { URL(fileURLWithPath: $0) }
    nonisolated static var isSelfTest: Bool { selfTestFolder != nil }
    nonisolated(unsafe) static let store: UserDefaults = {
        #if os(Linux)
        guard isSelfTest else { return KeptDefaults(suiteName: nil)! }
        #else
        guard isSelfTest else { return .standard }
        #endif
        let d = UserDefaults(suiteName: "com.accidentalfish.macboy.selftest")!
        d.removePersistentDomain(forName: "com.accidentalfish.macboy.selftest")
        return d
    }()
    /// Application Support/MacBoy.
    nonisolated static let folder: URL = {
        let base = selfTestFolder?.appendingPathComponent("Support")
            ?? URL.applicationSupportDirectory.appendingPathComponent("MacBoy")
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return base
    }()
    nonisolated static func folder(_ name: String) -> URL {
        let u = folder.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }

    private static func get<T>(_ key: String, _ or: T) -> T { store.object(forKey: key) as? T ?? or }
    private static func set(_ key: String, _ v: Any?) { store.set(v, forKey: key) }

    var displayStyle = DisplayStyle(rawValue: get("displayStyle", "")) ?? .lcd { didSet { Self.set("displayStyle", displayStyle.rawValue) } }
    /// A Color's colours duller, as its own screen had them, and as many games allow for.
    var screenColours = get("screenColours", false) { didSet { Self.set("screenColours", screenColours) } }
    /// What the four greys look like, on the consoles that have only those.
    var greys = Greys(rawValue: get("greys", "")) ?? .green { didSet { Self.set("greys", greys.rawValue) } }
    /// Which console it is: "auto" is whichever suits the cartridge.
    var model = get("model", "auto") { didSet { Self.set("model", model) } }
    /// The colours a grey game has on a Color, or none if they're to go by its name.
    var scheme = get("scheme", "") { didSet { Self.set("scheme", scheme) } }
    var border = get("border", true) { didSet { Self.set("border", border) } }
    /// Whether there's a printer on the end of the cable.
    var printer = get("printer", false) { didSet { Self.set("printer", printer) } }
    var volume = get("volume", 0.8) { didSet { Self.set("volume", volume) } }
    var muted = get("muted", false) { didSet { Self.set("muted", muted) } }
    /// Whether games begin with the console starting, or go straight in.
    var showsOpening = get("showsOpening", false) { didSet { Self.set("showsOpening", showsOpening) } }
    var rewindEnabled = get("rewind", true) { didSet { Self.set("rewind", rewindEnabled) } }
    var pauseInBackground = get("pauseInBackground", false) { didSet { Self.set("pauseInBackground", pauseInBackground) } }
    var servesAgents = get("servesAgents", true) { didSet { Self.set("servesAgents", servesAgents) } }
    var recentGames: [String] = get("recentGames", []) { didSet { Self.set("recentGames", recentGames) } }
    var keyMap: [UInt16: KeyAction] = KeyAction.load() { didSet { KeyAction.save(keyMap) } }

    func remember(_ game: URL) {
        recentGames = Array(([game.path] + recentGames.filter { $0 != game.path }).prefix(12))
    }

    // MARK: The console

    static let models = [("auto", "Whichever suits the cartridge"), ("dmg", "The first, grey one"), ("pocket", "The Pocket"), ("super", "Super Game Boy"), ("color", "Game Boy Color")]
    /// The colours there are for grey games on a Color, and the ones for each one's background.
    static let schemes: [(name: String, colours: [Int])] = ((try? Boy.command("schemes")) as? [JSON] ?? []).map { ($0["name"] as? String ?? "", ($0["colours"] as? [[Int]])?.first ?? []) }

    /// Consoles' own boot ROMs, that the user's copied from theirs.
    static var bootFolder: URL { folder("Boot ROMs") }
    struct BootROM: Identifiable, Hashable { let url: URL, name: String; var id: String { url.lastPathComponent } }
    private static func look(_ u: URL) -> JSON? { (try? Boy.command("boot", ["path": u.path])) as? JSON }
    var bootROMs: [BootROM] {
        let files = (try? FileManager.default.contentsOfDirectory(at: Self.bootFolder, includingPropertiesForKeys: nil)) ?? []
        return files.compactMap { u in
            guard let r = Self.look(u), r["valid"] as? Bool == true else { return nil }
            return BootROM(url: u, name: r["name"] as? String ?? u.lastPathComponent)
        }.sorted { $0.id < $1.id }
    }
    func addBootROM(_ u: URL) throws {
        guard Self.look(u)?["valid"] as? Bool == true else { throw BoyError("“\(u.lastPathComponent)” isn’t a boot ROM: they’re 256 bytes, or 2,304 for a Game Boy Color’s.") }
        let to = Self.bootFolder.appendingPathComponent(u.lastPathComponent)
        if to.standardizedFileURL != u.standardizedFileURL {
            try? FileManager.default.removeItem(at: to)
            try FileManager.default.copyItem(at: u, to: to)
        }
        showsOpening = true
    }

    /// How to set the console up. (An assembled program has no logo, so somebody's own boot ROM would stop there: and going round again's quicker without.)
    func setup(isSource: Bool) -> Boy.Setup {
        var s = Boy.Setup()
        (s.model, s.boots, s.opening) = (model, bootROMs.map(\.url.path), showsOpening && !isSource)
        (s.scheme, s.shades, s.border, s.printer) = (scheme, greys.shades, border, printer)
        return s
    }

    /// Something that comes with the app: in its Resources, or in the source tree's.
    nonisolated static func resource(_ name: String) -> URL? {
        #if os(Linux)
        Files.shared(name, source: "resources/" + name)
        #else
        [Bundle.main.resourceURL, URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../resources").standardized]
            .compactMap { $0?.appendingPathComponent(name) }.first { FileManager.default.fileExists(atPath: $0.path) }
        #endif
    }
}

enum DisplayStyle: String, CaseIterable, Identifiable {
    case sharp, smooth, lcd
    var id: Self { self }
    var name: String {
        switch self {
        case .sharp: "Sharp Pixels"
        case .smooth: "Smooth"
        case .lcd: "LCD"
        }
    }
}

/// What the four greys look like: a screen of each sort, and one without any opinions.
enum Greys: String, CaseIterable, Identifiable {
    case green, pocket, light, plain
    var id: Self { self }
    var name: String {
        switch self {
        case .green: "Green, as the first one’s"
        case .pocket: "Silver, as the Pocket’s"
        case .light: "Lit up, blue-green"
        case .plain: "Plain greys"
        }
    }
    /// Lightest first.
    var shades: [Int] {
        switch self {
        case .green: [0xB4BD32, 0x86983A, 0x4F6B3C, 0x243F33]
        case .pocket: [0xD9DACB, 0xA5A799, 0x62665D, 0x23271F]
        case .light: [0x62E0C4, 0x36B098, 0x187465, 0x07362F]
        case .plain: [0xFFFFFF, 0xAAAAAA, 0x555555, 0x000000]
        }
    }
}
