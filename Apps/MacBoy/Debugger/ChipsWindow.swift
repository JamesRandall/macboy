import BoyKit
import SwiftUI

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
struct ChipsWindow: View {
    enum Tab: String, CaseIterable, Identifiable { case raster = "Raster", sound = "Sound", copying = "DMA and Timers", everything = "The Rest"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    init(tab: Tab = .raster) { _tab = State(initialValue: tab) }
    private var d: DebuggerModel { machine.debugger }

    var body: some View {
        let _ = d.hardwareNumber
        Group {
            switch tab {
            case .raster: RasterView(h: d.hardware)
            case .sound: SoundView(h: d.hardware)
            case .copying: CopyingView(h: d.hardware)
            case .everything:
                ScrollView { HStack(alignment: .top, spacing: 40) {
                    VStack(alignment: .leading, spacing: 16) { PictureRows(h: d.hardware) }
                    VStack(alignment: .leading, spacing: 16) { BackgroundRows(h: d.hardware) }
                    VStack(alignment: .leading, spacing: 16) { InterruptRows(h: d.hardware) }
                }.padding(20) }
            }
        }
        .frame(minWidth: 760, maxWidth: .infinity, minHeight: 480, maxHeight: .infinity)
        .navigationTitle("Hardware")
        .navigationSubtitle(machine.isOn ? machine.paused ? "Paused" : "Running" : "The console’s off")
        .toolbar { ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) } }
        .onAppear { d.watchers += 1; d.wantsHardware += 1; d.refresh() }
        .onDisappear { d.watchers -= 1; d.wantsHardware -= 1 }
        .disabled(!machine.isOn)
    }
}

/// Asks for something again and again, while it's looked at.
struct Polling<T: Sendable>: ViewModifier {
    let every: Duration
    let ask: @Sendable (Boy) throws -> T
    let take: (T) -> Void
    func body(content: Content) -> some View {
        content.task(id: Machine.shared.consoles) {
            while !Task.isCancelled {
                if let v = try? await Machine.shared.host?.answer(ask), !Task.isCancelled { take(v) }
                try? await Task.sleep(for: every)
            }
        }
    }
}
extension View {
    func polling<T: Sendable>(_ every: Duration, _ ask: @escaping @Sendable (Boy) throws -> T, _ take: @escaping (T) -> Void) -> some View { modifier(Polling(every: every, ask: ask, take: take)) }
}

private func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
private func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
private func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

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
    var colour: Color { switch self { case .scroll: .cyan; case .window: .pink; case .colour: .orange; case .control: .green; case .other: .white } }
}

/// The last frame, with a dot wherever a register was written.
private struct RasterView: View {
    let h: JSON
    struct Write: Identifiable, Sendable { var id: Int, line: Int, dot: Int, register: Int, name: String, value: Int }
    struct Shot: Sendable { var image: CGImage?, writes: [Write], total: Int }
    @State private var shot: Shot?
    @State private var dots = 1.0
    @State private var selection: Int?
    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                GeometryReader { g in
                    ZStack(alignment: .topLeading) {
                        if let s = shot, let i = s.image {
                            Image(decorative: i, scale: 1).resizable().interpolation(.none)
                            Canvas { c, size in
                                let (x, y) = (size.width / 160, size.height / 144)
                                for w in s.writes where w.line < 144 {
                                    // (The picture begins some 90 dots along, after the sprites are looked for. Those off the sides are between the lines.)
                                    let r = w.id == selection ? 6.0 : 2.5, px = min(max(Double(w.dot) - 92, 0), 160) * x - r
                                    c.fill(Path(ellipseIn: CGRect(x: px, y: (Double(w.line) + 0.5) * y - r, width: r * 2, height: r * 2)), with: .color(WriteKind(w.register).colour))
                                }
                            }.opacity(dots)
                        }
                    }.frame(width: g.size.width, height: g.size.height)
                }.aspectRatio(10 / 9, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity).background(.black)
                HStack {
                    ForEach(WriteKind.allCases, id: \.self) { k in Label { Text(k.rawValue) } icon: { Circle().fill(k.colour).frame(width: 9, height: 9) }.font(.caption) }
                    Spacer()
                    Slider(value: $dots, in: 0...1) { Text("Dots") }.frame(width: 150)
                }.padding(10)
            }.frame(minWidth: 460, maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    LayerSwitches()
                    Text(verbatim: "\(shot?.total ?? 0) writes to the picture’s registers last frame").font(.caption).foregroundStyle(.secondary)
                }.padding(12)
                Table(shot?.writes ?? [], selection: $selection) {
                    TableColumn("Line, dot") { w in Text("\(w.line), \(w.dot)").monospacedDigit() }.width(70)
                    TableColumn("Register") { w in Text(w.name) }.width(80)
                    TableColumn("Value") { w in Text(String(format: "%02X", w.value)).monospaced() }.width(44)
                }
            }.frame(minWidth: 280, idealWidth: 310, maxWidth: 380)
        }
        .polling(.milliseconds(200), { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).enumerated().map { i, w in
                Write(id: i, line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0)
            }
            // (Without a Super Game Boy's border.)
            return Shot(image: p.width == 256 ? p.image?.cropping(to: CGRect(x: 48, y: 40, width: 160, height: 144)) : p.image, writes: w, total: l["total"] as? Int ?? w.count)
        }, { shot = $0 })
        .onDisappear { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}

/// The background, the window and the sprites, to take away and put back.
struct LayerSwitches: View {
    @State private var machine = Machine.shared
    var body: some View {
        ChipGroup("Layers") {
            HStack(spacing: 5) {
                ForEach(Array(["Background", "Window", "Sprites"].enumerated()), id: \.offset) { i, n in
                    let off = machine.hiddenLayers >> i & 1 == 1
                    Button { machine.hide(layers: machine.hiddenLayers ^ 1 << i) } label: { Text(n).font(.caption.bold()).strikethrough(off).foregroundStyle(off ? .red : .primary).padding(.horizontal, 6).padding(.vertical, 4).background(.quaternary, in: RoundedRectangle(cornerRadius: 5)) }
                        .buttonStyle(.plain).help(off ? "Draw the \(n.lowercased()) again" : "Don’t draw the \(n.lowercased())")
                }
            }
        }
    }
}

struct PictureRows: View {
    let h: JSON
    private static let doing = ["between lines", "after the picture", "looking for sprites", "drawing"]
    var body: some View {
        let p = part(h, "picture"), s = part(h, "sprites"), lines = part(p, "lineInterrupts"), banks = part(p, "banks")
        ChipGroup("The Picture") {
            ChipRow("Now", yes(p["on"]) ? Self.doing[(p["mode"] as? Int ?? 0) & 3] : "off")
            ChipRow("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)")
            ChipRow("Frame", "\(p["frame"] ?? 0)")
            ChipRow("Looking out for line", "\(p["compare"] ?? 0)\(yes(p["matches"]) ? ", which it’s at" : "")")
            ChipRow("Interrupts at", names([("compare", "that line"), ("sprites", "each line’s start"), ("hblank", "each line’s end"), ("vblank", "the picture’s end")].filter { yes(lines[$0.0]) }.map(\.1)))
            ChipRow("Control", String(format: "$%02X", p["lcdc"] as? Int ?? 0))
            if yes(p["colour"]) { ChipRow("Video memory, memory", "banks \(banks["vram"] ?? 0) and \(banks["wram"] ?? 1)") }
        }
        if !yes(p["colour"]), let shades = p["shades"] as? JSON {
            ChipGroup("Shades") {
                let four = { (v: Any?) in (v as? [Int] ?? []).map(String.init).joined(separator: " ") }
                ChipRow("Background", four(shades["background"]))
                ForEach(Array((shades["sprites"] as? [[Int]] ?? []).enumerated()), id: \.offset) { i, v in ChipRow("Sprites, \(i)", four(v)) }
            }
        }
        ChipGroup("Sprites") {
            ChipRow("Size", yes(s["on"]) ? "8×\(s["height"] ?? 8)" : "off")
            ChipRow("In front", s["first"] as? String ?? "")
        }
    }
}

private struct BackgroundRows: View {
    let h: JSON
    var body: some View {
        ForEach(Array((h["backgrounds"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, b in
            ChipGroup("The \(b["name"] as? String ?? "")\(yes(b["on"]) ? "" : ", off")") {
                ChipRow("Map, tiles", "\(Boy.hex(b["map"])), \(Boy.hex(b["tiles"]))")
                if let s = b["scroll"] as? [Int], s.count == 2 { ChipRow(n == 0 ? "Scrolled" : "Starts at", "\(s[0]), \(s[1])") }
            }
        }
        let m = part(h, "memory"), s = part(h, "serial"), g = part(h, "super")
        ChipGroup("The Console") {
            ChipRow("Speed", yes(m["doubleSpeed"]) ? "8.39 MHz" : "4.19 MHz")
            ChipRow("Boot ROM", (m["boot"] as? String ?? "") + (yes(m["booting"]) ? ", running" : ""))
        }
        ChipGroup("The Cable") {
            ChipRow("Byte", String(format: "$%02X", s["byte"] as? Int ?? 0))
            ChipRow("Sending", yes(s["going"]) ? "yes" : "no")
            if let p = s["printer"] as? JSON { ChipRow("Printed", "\(p["lines"] ?? 0) lines") }
        }
        if !g.isEmpty {
            ChipGroup("Super Game Boy") {
                ChipRow("Players", "\(g["players"] ?? 1)")
                ChipRow("Border", yes(g["border"]) ? "the game’s" : "none")
                ChipRow("Commands so far", "\(g["commands"] ?? 0)")
            }
        }
    }
}

struct InterruptRows: View {
    let h: JSON
    var body: some View {
        let i = part(h, "interrupts"), l = i["sources"] as? [JSON] ?? [], m = part(h, "memory"), pad = part(h, "pad")
        let which = { (k: String) in names(l.filter { yes($0[k]) }.map { $0["name"] as? String ?? "" }) }
        ChipGroup("Interrupts") {
            ChipRow("Now", yes(i["on"]) ? "on" : "off")
            ChipRow("Wanted", which("enabled"))
            ChipRow("Waiting", which("pending"))
        }
        ChipGroup("Buttons") {
            ChipRow("Down", names(pad["buttons"]))
            if pad["players"] as? Int ?? 1 > 1 { ChipRow("Second player’s", names(pad["second"])) }
        }
        ChipGroup("The Cartridge") {
            ChipRow("Chip", m["chip"] as? String ?? "")
            ForEach(Array((m["banks"] as? [JSON] ?? []).filter { [0x4000, 0xA000].contains($0["address"] as? Int ?? 0) }.enumerated()), id: \.offset) { _, b in
                ChipRow("At \(Boy.hex(b["address"]))", "\(b["name"] as? String ?? "")\(b["name"] as? String == "Clock" ? "" : ", bank \(b["bank"] ?? 0)")\(yes(b["on"]) ? "" : ", shut")")
            }
            if let c = m["clock"] as? JSON, let n = c["now"] as? [Int] { ChipRow("Clock", n.map(String.init).joined(separator: " ")) }
            if yes(m["motor"]) { ChipRow("Motor", "going") }
        }
    }
}

/// The four channels, to look at and to silence.
struct ChannelsView: View {
    let h: JSON
    var compact = false
    static let short = ["1", "2", "Wave", "Noise"]
    var body: some View {
        let l = part(h, "sound")["channels"] as? [JSON] ?? []
        Text("Click a channel to silence it.").font(.caption).foregroundStyle(.secondary)
        HStack(spacing: compact ? 5 : 14) {
            ForEach(Array(l.enumerated()), id: \.offset) { n, v in
                let muted = yes(v["muted"]), level = yes(v["on"]) ? abs(Double(v["level"] as? Int ?? 0)) / 15 : 0
                Button { Machine.shared.mute(voices: l.enumerated().reduce(0) { $0 | (yes($1.element["muted"]) ? 1 << $1.offset : 0) } ^ 1 << n) } label: {
                    VStack(spacing: 3) {
                        ZStack(alignment: .bottom) {
                            RoundedRectangle(cornerRadius: 4).fill(.quaternary)
                            RoundedRectangle(cornerRadius: 4).fill(muted ? Color.gray : Look.berry).frame(height: (compact ? 40 : 120) * min(1, max(0, level)))
                        }.frame(height: compact ? 40 : 120)
                        Text(compact ? Self.short[n] : v["name"] as? String ?? "").font(.caption.bold()).lineLimit(1).strikethrough(muted).foregroundStyle(muted ? .red : .primary)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain).accessibilityLabel("\(v["name"] as? String ?? "")\(muted ? ", silenced" : "")")
            }
        }
    }
}

private struct SoundView: View {
    let h: JSON
    struct Channel: Identifiable { var id: Int, d: JSON }
    var body: some View {
        let s = part(h, "sound")
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                ChannelsView(h: h)
                Grid(alignment: .leading, horizontalSpacing: 26, verticalSpacing: 5) {
                    GridRow { ForEach(["Channel", "Now", "Pitch, or rate", "Volume", "Comes out", "Shape"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                    Divider()
                    ForEach((s["channels"] as? [JSON] ?? []).enumerated().map { Channel(id: $0, d: $1) }) { v in
                        let sides = [yes(v.d["left"]) ? "left" : "", yes(v.d["right"]) ? "right" : ""].filter { !$0.isEmpty }
                        GridRow {
                            Text(v.d["name"] as? String ?? "")
                            Text(yes(v.d["on"]) ? "playing" : "quiet").foregroundStyle(yes(v.d["on"]) ? .primary : .secondary)
                            Text(verbatim: "\(Int((v.d["hz"] as? Double ?? 0).rounded())) Hz").monospacedDigit()
                            Text("\(v.d["volume"] as? Int ?? 0) of \(v.id == 2 ? 16 : 15)").monospacedDigit()
                            Text(sides.isEmpty ? "nowhere" : sides.joined(separator: " and "))
                            Text((v.d["duty"] as? Double).map { "up for \($0.formatted())% of the time" } ?? (yes(v.d["short"]) ? "short: more of a buzz" : ""))
                        }.font(.callout)
                    }
                }
                HStack(alignment: .top, spacing: 40) {
                    ChipGroup("All Together") {
                        ChipRow("Sound", yes(s["on"]) ? "on" : "off")
                        ChipRow("Volume", (s["volume"] as? [Int] ?? []).map(String.init).joined(separator: " left, ") + " right, of 7")
                    }.frame(width: 300)
                    ChipGroup("The Wave Channel’s Wave") {
                        HStack(alignment: .bottom, spacing: 2) { ForEach(Array((s["waves"] as? [Int] ?? []).enumerated()), id: \.offset) { _, v in Rectangle().fill(Look.berry).frame(width: 7, height: 2 + Double(v) * 3) } }.frame(height: 50, alignment: .bottom)
                    }
                }
            }.padding(20)
        }
    }
}

private struct CopyingView: View {
    let h: JSON
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                ChipGroup("Copying") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 5) {
                        GridRow { ForEach(["", "Goes", "From", "To", "How much"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                        ForEach(Array((h["dma"] as? [JSON] ?? []).enumerated()), id: \.offset) { _, c in
                            let on = yes(c["on"])
                            GridRow {
                                Text(c["name"] as? String ?? "")
                                Text(on ? c["when"] as? String ?? "" : "off").foregroundStyle(on ? Color.green : .secondary)
                                Text(Boy.hex(c["from"])).monospaced()
                                Text(Boy.hex(c["to"])).monospaced()
                                Text(verbatim: "\(c["count"] ?? 0) bytes").monospacedDigit()
                            }.font(.callout)
                        }
                    }
                }
                ChipGroup("Timers") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 5) {
                        ForEach(Array((h["timers"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, t in
                            let on = yes(t["on"])
                            GridRow {
                                Text(t["name"] as? String ?? "")
                                Text(on ? n == 0 ? "always" : "counts at \(t["rate"] as? Int ?? 0) Hz" : "off").foregroundStyle(on ? Color.green : .secondary)
                                Text(n == 0 ? String(format: "at %02X", t["count"] as? Int ?? 0) : String(format: "at %02X, from %02X", t["count"] as? Int ?? 0, t["reload"] as? Int ?? 0)).monospaced()
                                Text(on ? "\((t["hz"] as? Double ?? 0).formatted(.number.precision(.fractionLength(0...2)))) times round a second" : "").monospacedDigit()
                            }.font(.callout)
                        }
                    }
                }
                ChipGroup("Copied Lately") {
                    let l = (h["copies"] as? [JSON] ?? []).prefix(80)
                    if l.isEmpty { Text("Nothing").foregroundStyle(.secondary) }
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 4) {
                        ForEach(Array(l.enumerated()), id: \.offset) { _, c in
                            GridRow {
                                Text(verbatim: "line \(c["line"] ?? 0)").foregroundStyle(.secondary)
                                Text(c["name"] as? String ?? "")
                                Text(verbatim: "\(c["count"] ?? 0) bytes")
                                Text(Boy.hex(c["from"])).monospaced()
                                Text("to \(Boy.hex(c["to"]))")
                            }.font(.callout).monospacedDigit()
                        }
                    }
                }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(20)
        }
    }
}
