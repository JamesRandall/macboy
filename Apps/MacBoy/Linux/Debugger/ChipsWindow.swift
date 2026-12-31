import BoyKit
import CGtk
import Foundation

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", sound = "Sound", copying = "DMA and Timers", everything = "The Rest" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let tabs = Tabs([(Tab.raster.rawValue, RasterView().widget), (Tab.sound.rawValue, sound()), (Tab.copying.rawValue, copying()), (Tab.everything.rawValue, everything())], selected: Tab.allCases.firstIndex(of: tab)!)
        let title = WindowTitle("Hardware")
        let w = toolWindow("Hardware", 1040, 700, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 820, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The console’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    private static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    private static func page(_ w: Widget) -> Widget { ScrolledWindow(w.margin(20)) }

    /// The debugger's, at its side.
    static func little() -> Widget {
        let a = FactsView(), b = FactsView()
        let box = Box(.vertical, spacing: 16) {
            Button("All the Hardware…").action("app.hardware").align(horizontal: GTK_ALIGN_START)
            a.box
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); channels(compact: true) }
            b.box
        }
        follow(box) { a.show(picture($0)); b.show(interrupts($0)) }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }
    private static func everything() -> Widget {
        let all = [FactsView(), FactsView(), FactsView()], b = Box(.horizontal, spacing: 40) { all.map { $0.box.align(vertical: GTK_ALIGN_START) } }.homogeneous()
        follow(b) { all[0].show(picture($0)); all[1].show(console($0)); all[2].show(interrupts($0)) }
        return page(b)
    }

    // MARK: Facts

    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }
    private static let doing = ["between lines", "after the picture", "looking for sprites", "drawing"]

    static func picture(_ h: JSON) -> [Facts?] {
        let p = part(h, "picture"), s = part(h, "sprites"), lines = part(p, "lineInterrupts"), banks = part(p, "banks"), shades = p["shades"] as? JSON
        let four = { (v: Any?) in (v as? [Int] ?? []).map(String.init).joined(separator: " ") }
        return [Facts("The Picture", [
            ("Now", yes(p["on"]) ? doing[(p["mode"] as? Int ?? 0) & 3] : "off"),
            ("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)"),
            ("Frame", "\(p["frame"] ?? 0)"),
            ("Looking out for line", "\(p["compare"] ?? 0)\(yes(p["matches"]) ? ", which it’s at" : "")"),
            ("Interrupts at", names([("compare", "that line"), ("sprites", "each line’s start"), ("hblank", "each line’s end"), ("vblank", "the picture’s end")].filter { yes(lines[$0.0]) }.map(\.1))),
            ("Control", String(format: "$%02X", p["lcdc"] as? Int ?? 0)),
            yes(p["colour"]) ? ("Video memory, memory", "banks \(banks["vram"] ?? 0) and \(banks["wram"] ?? 1)") : nil]),
        !yes(p["colour"]) ? shades.map { s in Facts("Shades", [("Background", four(s["background"]))] + (s["sprites"] as? [[Int]] ?? []).enumerated().map { ("Sprites, \($0)", four($1)) }) } : nil,
        Facts("Sprites", [("Size", yes(s["on"]) ? "8×\(s["height"] ?? 8)" : "off"), ("In front", s["first"] as? String ?? "")])]
    }
    static func console(_ h: JSON) -> [Facts?] {
        let m = part(h, "memory"), s = part(h, "serial"), g = part(h, "super")
        return (h["backgrounds"] as? [JSON] ?? []).enumerated().map { n, b in
            let at = b["scroll"] as? [Int] ?? []
            return Facts("The \(b["name"] as? String ?? "")\(yes(b["on"]) ? "" : ", off")", [("Map, tiles", "\(Boy.hex(b["map"])), \(Boy.hex(b["tiles"]))"), at.count == 2 ? (n == 0 ? "Scrolled" : "Starts at", "\(at[0]), \(at[1])") : nil])
        } + [Facts("The Console", [("Speed", yes(m["doubleSpeed"]) ? "8.39 MHz" : "4.19 MHz"), ("Boot ROM", (m["boot"] as? String ?? "") + (yes(m["booting"]) ? ", running" : ""))]),
             Facts("The Cable", [("Byte", String(format: "$%02X", s["byte"] as? Int ?? 0)), ("Sending", yes(s["going"]) ? "yes" : "no"), (s["printer"] as? JSON).map { ("Printed", "\($0["lines"] ?? 0) lines") }]),
             g.isEmpty ? nil : Facts("Super Game Boy", [("Players", "\(g["players"] ?? 1)"), ("Border", yes(g["border"]) ? "the game’s" : "none"), ("Commands so far", "\(g["commands"] ?? 0)")])]
    }
    static func interrupts(_ h: JSON) -> [Facts?] {
        let i = part(h, "interrupts"), l = i["sources"] as? [JSON] ?? [], m = part(h, "memory"), pad = part(h, "pad")
        let which = { (k: String) in names(l.filter { yes($0[k]) }.map { $0["name"] as? String ?? "" }) }
        return [Facts("Interrupts", [("Now", yes(i["on"]) ? "on" : "off"), ("Wanted", which("enabled")), ("Waiting", which("pending"))]),
                Facts("Buttons", [("Down", names(pad["buttons"])), pad["players"] as? Int ?? 1 > 1 ? ("Second player’s", names(pad["second"])) : nil]),
                Facts("The Cartridge", [("Chip", m["chip"] as? String ?? "")]
                      + (m["banks"] as? [JSON] ?? []).filter { [0x4000, 0xA000].contains($0["address"] as? Int ?? 0) }.map { b in ("At \(Boy.hex(b["address"]))", "\(b["name"] as? String ?? "")\(b["name"] as? String == "Clock" ? "" : ", bank \(b["bank"] ?? 0)")\(yes(b["on"]) ? "" : ", shut")") }
                      + [((m["clock"] as? JSON)?["now"] as? [Int]).map { ("Clock", $0.map(String.init).joined(separator: " ")) }, yes(m["motor"]) ? ("Motor", "going") : nil])]
    }

    // MARK: Switches

    static let layerNames = ["Background", "Window", "Sprites"]
    /// The background, the window and the sprites, to take away and put back.
    static func layers() -> Widget {
        Box(.vertical, spacing: 5) {
            Label("Layers", style: "heading").xalign(0)
            Box(.horizontal, spacing: 5) {
                for (i, n) in layerNames.enumerated() {
                    let l = Label(n, style: "caption-heading"), b = Button(child: l) { m.hide(layers: m.hiddenLayers ^ 1 << i) }
                    b.track { let off = m.hiddenLayers >> i & 1 == 1; l.setStyle("off", off); b.tooltip(off ? "Draw the \(n.lowercased()) again" : "Don’t draw the \(n.lowercased())") }
                }
            }
        }
    }

    private static let short = ["1", "2", "Wave", "Noise"]
    /// The four channels, to look at and to silence.
    static func channels(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 5 : 14).homogeneous()
        var bars: [(area: DrawingArea, label: Label, button: Button)] = [], levels: [(Double, Bool)] = [], names: [String] = []
        follow(row) { h in
            let l = part(h, "sound")["channels"] as? [JSON] ?? [], new = l.map { $0["name"] as? String ?? "" }
            levels = l.map { v in (yes(v["on"]) ? min(1, abs(Double(v["level"] as? Int ?? 0)) / 15) : 0, yes(v["muted"])) }
            if new != names {
                names = new
                row.removeAll()
                bars = new.enumerated().map { n, name in
                    let area = DrawingArea(width: 36, height: compact ? 40 : 120) { c, w, h in
                        guard levels.indices.contains(n) else { return }
                        c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(0, 0, w, h, radius: 4); c.fill()
                        let up = h * levels[n].0
                        if up > 0 { if levels[n].1 { c.color(0.5, 0.5, 0.5) } else { c.paint(Look.berry) }; c.roundedRectangle(0, h - up, w, up, radius: min(4, up / 2)); c.fill() }
                    }
                    let label = Label(compact && short.indices.contains(n) ? short[n] : name, style: "caption-heading")
                    let b = Button(child: Box(.vertical, spacing: 3) { area; label }) { m.mute(voices: levels.enumerated().reduce(0) { $0 | ($1.element.1 ? 1 << $1.offset : 0) } ^ 1 << n) }.style("flat")
                    row.append(b)
                    return (area, label, b)
                }
            }
            for (n, b) in bars.enumerated() { b.area.queueDraw(); b.label.setStyle("off", levels[n].1); b.button.accessibleLabel(names[n] + (levels[n].1 ? ", silenced" : "")) }
        }
        return Box(.vertical, spacing: 6) { Label("Click a channel to silence it.", style: "caption", "dim-label").xalign(0); row }
    }

    // MARK: Sound, and copying

    private static func sound() -> Widget {
        let table = WordTable(), all = FactsView()
        var waves: [Int] = []
        let wave = DrawingArea(width: 300, height: 50) { c, _, h in c.paint(Look.berry); for (i, v) in waves.enumerated() { let up = 2 + Double(v) * 3; c.rectangle(Double(i) * 9, h - up, 7, up) }; c.fill() }
        let b = Box(.vertical, spacing: 18) {
            channels(compact: false)
            table.grid
            Box(.horizontal, spacing: 40) { all.box.size(width: 300).align(vertical: GTK_ALIGN_START); Box(.vertical, spacing: 5) { Label("The Wave Channel’s Wave", style: "heading").xalign(0); wave } }
        }
        follow(b) { h in
            let s = part(h, "sound")
            table.show([["Channel", "Now", "Pitch, or rate", "Volume", "Comes out", "Shape"]] + (s["channels"] as? [JSON] ?? []).enumerated().map { n, v in
                let sides = [yes(v["left"]) ? "left" : "", yes(v["right"]) ? "right" : ""].filter { !$0.isEmpty }
                return [v["name"] as? String ?? "", yes(v["on"]) ? "playing" : "quiet", "\(Int((v["hz"] as? Double ?? 0).rounded())) Hz", "\(v["volume"] as? Int ?? 0) of \(n == 2 ? 16 : 15)",
                        sides.isEmpty ? "nowhere" : sides.joined(separator: " and "), (v["duty"] as? Double).map { "up for \($0.formatted())% of the time" } ?? (yes(v["short"]) ? "short: more of a buzz" : "")]
            })
            all.show([Facts("All Together", [("Sound", yes(s["on"]) ? "on" : "off"), ("Volume", (s["volume"] as? [Int] ?? []).map(String.init).joined(separator: " left, ") + " right, of 7")])])
            waves = s["waves"] as? [Int] ?? []
            wave.queueDraw()
        }
        return page(b)
    }

    private static func copying() -> Widget {
        let dma = WordTable(), timers = WordTable(headed: false), lately = WordTable(headed: false)
        func group(_ n: String, _ t: WordTable) -> Widget { Box(.vertical, spacing: 6) { Label(n, style: "heading").xalign(0); t.grid } }
        let b = Box(.vertical, spacing: 22) { group("Copying", dma); group("Timers", timers); group("Copied Lately", lately) }
        follow(b) { h in
            dma.show([["", "Goes", "From", "To", "How much"]] + (h["dma"] as? [JSON] ?? []).map { c in
                [c["name"] as? String ?? "", yes(c["on"]) ? c["when"] as? String ?? "" : "off", Boy.hex(c["from"]), Boy.hex(c["to"]), "\(c["count"] ?? 0) bytes"]
            })
            timers.show((h["timers"] as? [JSON] ?? []).enumerated().map { n, t in
                let on = yes(t["on"]), at = t["count"] as? Int ?? 0
                return [t["name"] as? String ?? "", on ? n == 0 ? "always" : "counts at \(t["rate"] as? Int ?? 0) Hz" : "off",
                        n == 0 ? String(format: "at %02X", at) : String(format: "at %02X, from %02X", at, t["reload"] as? Int ?? 0), on ? "\((t["hz"] as? Double ?? 0).formatted(.number.precision(.fractionLength(0...2)))) times round a second" : ""]
            })
            let l = (h["copies"] as? [JSON] ?? []).prefix(80)
            lately.show(l.isEmpty ? [["Nothing"]] : l.map { c in ["line \(c["line"] ?? 0)", c["name"] as? String ?? "", "\(c["count"] ?? 0) bytes", Boy.hex(c["from"]), "to \(Boy.hex(c["to"]))"] })
        }
        return page(b)
    }
}

/// What a write to the picture's registers changes.
private enum WriteKind: String, CaseIterable {
    case scroll = "Scrolling", window = "The window", colour = "Colours", control = "What’s on", other = "The rest"
    init(_ r: Int) {
        self = switch r & 0xFF {
        case 0x42, 0x43: .scroll
        case 0x4A, 0x4B: .window
        case 0x47...0x49, 0x68...0x6B: .colour
        case 0x40: .control
        default: .other
        }
    }
    var paint: Paint { switch self { case .scroll: Ink.cyan; case .window: Ink.pink; case .colour: Paint(1, 0.6, 0.1); case .control: Paint(0.3, 0.85, 0.4); case .other: Paint(1, 1, 1) } }
}

/// The last frame, with a dot wherever a register was written.
@MainActor
private final class RasterView {
    struct Write: Equatable, Sendable { var line: Int, dot: Int, register: Int, name: String, value: Int }
    struct Shot: Sendable { var image: CGImage?, writes: [Write], total: Int }
    private var writes: [Write] = [], selected: Int?, strength = 1.0
    private let picture = DotView(), table = Table(), total = Label("", style: "caption", "dim-label").xalign(0).wrap()
    private(set) var widget: Widget!

    init() {
        picture.area.expand()
        picture.over = { [unowned self] c, x, y in
            for (i, w) in writes.enumerated() where w.line < 144 {
                // (The picture begins some 90 dots along, after the sprites are looked for. Those off the sides are between the lines.)
                c.paint(WriteKind(w.register).paint, strength)
                c.circle(min(max(Double(w.dot) - 92, 0), 160) * x, (Double(w.line) + 0.5) * y, radius: i == selected ? 6 : 2.5)
                c.fill()
            }
        }
        let key = WrapBox(spacing: 12)
        for k in WriteKind.allCases {
            key.append(Box(.horizontal, spacing: 5) { DrawingArea(width: 9, height: 9) { c, _, _ in c.color(0, 0, 0, 0.4); c.circle(4.5, 4.5, radius: 4.5); c.fill(); c.paint(k.paint); c.circle(4.5, 4.5, radius: 3.7); c.fill() }.align(vertical: GTK_ALIGN_CENTER); Label(k.rawValue, style: "caption") })
        }
        let dots = Scale(value: 1, range: 0...1, step: 0.05) { [unowned self] in strength = $0; picture.area.queueDraw() }.drawValue(false).size(width: 130).tooltip("Dots")
        table.column("Line, dot", width: 90) { [unowned self] in "\(writes[$0].line), \(writes[$0].dot)" }
        table.column("Register", expand: true) { [unowned self] in writes[$0].name }
        table.column("Value", width: 60, monospace: true) { [unowned self] in String(format: "%02X", writes[$0].value) }
        table.onSelectionChanged { [unowned self] in selected = $0.first; picture.area.queueDraw() }
        let left = Box(.vertical) { picture.area.style("screen"); Box(.horizontal, spacing: 12) { key.expand(horizontal: true); dots }.margin(10) }
        let right = Box(.vertical) { Box(.vertical, spacing: 10) { ChipsWindow.layers(); total }.margin(12); ScrolledWindow(table).expand() }.size(width: 310)
        widget = Paned(.horizontal, start: left, end: right, position: 700).resizes(start: true, end: false).keep(self)
        poll(widget, { 200 }, { { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).map { w in Write(line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0) }
            // (Without a Super Game Boy's border.)
            return Shot(image: p.width == 256 ? p.image?.cropping(to: CGRect(x: 48, y: 40, width: 160, height: 144)) : p.image, writes: w, total: l["total"] as? Int ?? w.count)
        } }) { [unowned self] (s: Shot) in
            total.text = "\(s.total) writes to the picture’s registers last frame"
            if s.writes != writes { writes = s.writes; table.reload(count: writes.count) }
            picture.show(s.image)
        }
        widget.onUnmap { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}
