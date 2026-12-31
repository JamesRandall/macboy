import Foundation
import BoyKit

/// What agent tools and the debug adapter drive: a console of their own, or the app's.
public protocol AgentMachine: AnyObject {
    /// Uses the console between slices of emulation. Fails if there's no cartridge in.
    func use<T>(_ body: @escaping (Boy) throws -> T) throws -> T
    /// Runs on for up to so many emulated seconds, with these buttons held, if it's said.
    /// Returns why the debugger stopped it, if it did.
    func advance(seconds: Double, buttons: PadButtons?) throws -> [String: Any]?
    /// The console's its own to run, between calls. (An app can be paused.)
    func setRunning(_ running: Bool) throws
    var isRunning: Bool { get }
    /// Runs at its own speed for as long as `going` says (it’s asked many
    /// times a second), or until it’s stopped. Returns why the debugger did.
    func runOn(while going: () -> Bool) throws -> [String: Any]?
    /// Ends an `advance` early.
    func interrupt()
    /// Puts a cartridge in and switches on, as the user would. Says what it is.
    func open(_ path: String, _ how: OpenOptions) throws -> Any
}

/// What can be asked for as a cartridge goes in. (Otherwise it's as it was.)
public struct OpenOptions {
    public var model: String?, colours: String?, printer: Bool?
    public init(_ a: [String: Any] = [:]) { (model, colours, printer) = (a["model"] as? String, a["colours"] as? String, a["printer"] as? Bool) }
    public static let models = ["auto", "dmg", "pocket", "super", "color"]
}

public let noCartridge = BoyError("There’s no cartridge in: use “open” first.")

/// A console without a window, which only runs when asked.
public final class HeadlessMachine: AgentMachine, @unchecked Sendable {
    private var boy: Boy?
    private let lock = NSRecursiveLock()

    private var setup: Boy.Setup
    public init(_ setup: Boy.Setup = .init()) { self.setup = setup }

    public func use<T>(_ body: @escaping (Boy) throws -> T) throws -> T {
        lock.lock(); defer { lock.unlock() }
        guard let boy else { throw noCartridge }
        return try body(boy)
    }

    /// (From another thread, to stop a long run.)
    private var interrupted = false
    public func interrupt() { interrupted = true }

    public func advance(seconds: Double, buttons: PadButtons?) throws -> [String: Any]? {
        lock.lock(); defer { lock.unlock() }
        guard let boy else { throw noCartridge }
        interrupted = false
        if let buttons { boy.input(buttons) }
        defer { if buttons != nil { boy.input([]) } }
        let end = boy.now + UInt64(max(0, seconds) * boy.hz)
        var sound = [Int16](repeating: 0, count: 32768)
        while boy.now < end, !interrupted {
            let stop = boy.run(clocks: min(end - boy.now, 300_000))
            _ = boy.takeAudio(&sound)
            if stop == .debugger { return boy.object("stop_reason") }
        }
        return nil
    }

    public func runOn(while going: () -> Bool) throws -> [String: Any]? {
        var next = Date()
        while going() {
            if let why = try advance(seconds: 1 / 50.0, buttons: nil) { return why }
            next += 1 / 50.0
            let wait = next.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.5 { next = Date() }
        }
        return nil
    }

    public func setRunning(_ running: Bool) throws {
        if running { throw BoyError("This console has no window, so it only runs while a tool runs it: use “run”.") }
    }
    public var isRunning: Bool { false }

    public func open(_ path: String, _ how: OpenOptions) throws -> Any {
        if let m = how.model { setup.model = m }
        if let c = how.colours { setup.scheme = c }
        if let p = how.printer { setup.printer = p }
        setup.time = Date()
        let s = try Boy(path: path, setup)
        lock.lock(); defer { lock.unlock() }
        boy = s
        return try s.command("cartridge")
    }
}

/// Source that's assembled as it's opened.
public func isSource(_ path: String) -> Bool { ["asm", "s", "z80", "sm83"].contains((path as NSString).pathExtension.lowercased()) }

public enum AgentPaths {
    #if os(Linux)
    /// The XDG data folder's.
    public static var supportDirectory: String {
        let data = ProcessInfo.processInfo.environment["XDG_DATA_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? NSHomeDirectory() + "/.local/share"
        return data + "/MacBoy"
    }
    #else
    public static var supportDirectory: String { NSHomeDirectory() + "/Library/Application Support/MacBoy" }
    #endif
}
