import Foundation
import BoyKit
import Testing
@testable import BoyAgent

private let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
private let pollen = root.appendingPathComponent("resources/programs/Pollen.asm").path

private func tools(_ open: Bool = true) throws -> BoyTools {
    let t = BoyTools(machine: HeadlessMachine())
    if open { #expect(t.call("open", ["path": pollen])["isError"] == nil) }
    return t
}
private func text(_ r: [String: Any]) -> String {
    (r["content"] as? [[String: Any]] ?? []).compactMap { $0["text"] as? String }.joined()
}

@Test func everyToolHasAGoodSchema() throws {
    let l = try tools(false).toolList
    #expect(Set(l.map { $0["name"] as! String }).count == l.count)
    #expect(JSONSerialization.isValidJSONObject(l))
    for t in l {
        let s = t["inputSchema"] as! [String: Any], p = s["properties"] as! [String: Any]
        for r in s["required"] as! [String] { #expect(p[r] != nil, "\(t["name"]!) requires \(r)") }
    }
}

@Test func debugsAProgram() throws {
    let t = try tools()
    #expect(text(t.call("run", ["seconds": 1.007])).contains("frame"))
    // A little loop in memory, that counts in B.
    #expect(t.call("assemble", ["address": "$DE00", "source": "di\nld b, 0\nloop: inc b\njr loop", "write": true])["isError"] == nil)
    _ = t.call("add_symbol", ["name": "counting", "address": 0xDE03])
    _ = t.call("set_register", ["name": "pc", "value": "$DE00"])
    _ = t.call("add_breakpoint", ["address": "counting", "condition": "b == 9"])
    let r = text(t.call("continue", [:]))
    #expect(r.contains("counting"), "\(r)")
    #expect(text(t.call("evaluate", ["expression": "b"])).contains("9"))
    #expect(text(t.call("disassemble", ["count": 1])).contains("inc"))
    #expect(t.call("step_back", ["count": 2])["isError"] == nil)
    #expect(text(t.call("evaluate", ["expression": "b"])).contains("8"))
    let shot = (t.call("screenshot", [:])["content"] as! [[String: Any]])[0]
    #expect(Data(base64Encoded: shot["data"] as! String)!.starts(with: [0x89, 0x50, 0x4E, 0x47]))
}

@Test func mistakesAreExplained() throws {
    let t = try tools()
    for (n, a) in [("nope", [:]), ("press", ["buttons": ["fire"]]), ("open", [:]), ("open", ["path": "/nowhere.gb"]), ("evaluate", ["expression": "1 +"])] as [(String, [String: Any])] {
        let r = t.call(n, a)
        #expect(r["isError"] as? Bool == true && !text(r).isEmpty, "\(n)")
    }
}

@Test func needsACartridge() throws {
    let r = try tools(false).call("run", ["seconds": 1])
    #expect(r["isError"] as? Bool == true && text(r).contains("artridge"))
}

@Test func opensInAnyOfTheConsoles() throws {
    let t = try tools(false), hello = root.appendingPathComponent("resources/programs/Hello.asm").path
    for (m, name) in [("dmg", "Game Boy"), ("pocket", "Game Boy Pocket"), ("super", "Super Game Boy"), ("color", "Game Boy Color")] {
        #expect(t.call("open", ["path": hello, "model": m])["isError"] == nil)
        #expect(text(t.call("status", [:])).contains("\"\(name)\""), "\(m)")
    }
    #expect(t.call("open", ["path": hello, "model": "pea"])["isError"] as? Bool == true)
}

@Test func theBootROMCanBeTheUsersOwn() throws {
    // (It sets the stack, puts something in memory to know it by, and goes.)
    let own = FileManager.default.temporaryDirectory.appendingPathComponent("macboy-\(UUID()).bin"), rom = own.appendingPathExtension("gb")
    defer { for u in [own, rom] { try? FileManager.default.removeItem(at: u) } }
    var b = Data(count: 256)
    b.replaceSubrange(0..<8, with: [0x31, 0xFE, 0xFF, 0x3E, 0x5A, 0xEA, 0x00, 0xDF])
    b.replaceSubrange(252..<256, with: [0x3E, 0x01, 0xE0, 0x50])
    try b.write(to: own)
    _ = try Boy.command("build", ["path": root.appendingPathComponent("resources/programs/Hello.asm").path, "to": rom.path])
    var setup = Boy.Setup()
    (setup.boots, setup.opening, setup.model) = ([own.path], true, "dmg")
    let t = BoyTools(machine: HeadlessMachine(setup))
    #expect(t.call("open", ["path": rom.path])["isError"] == nil)
    #expect(text(t.call("step", ["count": 3])).contains("frame"))
    #expect(text(t.call("read_memory", ["address": "$DF00", "length": 1])).contains("5A"))
}
