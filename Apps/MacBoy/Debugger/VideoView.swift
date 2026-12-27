import BoyKit
import SwiftUI

/// Video memory as it is now: the background and the window whole, their tiles, the
/// sprites and the colours.
struct VideoView: View {
    enum Tab: String, CaseIterable, Identifiable { case maps = "Maps", tiles = "Tiles", sprites = "Sprites", colours = "Colours"; var id: Self { self } }
    struct Drawn: Sendable { var image: CGImage?, width = 0, height = 0 }
    struct Sprite: Identifiable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, tile: Int, bank: Int, palette: Int, flips: String, visible: Bool }
    struct Info: Sendable { var console = "", colour = false, backgrounds: [(n: Int, name: String, on: Bool, scroll: [Int], tiles: Int, map: Int)] = [], sprites: [Sprite] = [], colours: [Int] = [] }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    @State private var drawn = Drawn()
    @State private var info = Info()
    @State private var bg = 0
    @State private var bank = 0
    @State private var palette = 0
    @State private var asSprites = false
    @State private var zoom = 2.0
    @State private var frame = true
    @State private var selected: Int?
    @State private var chosen = 0
    @State private var at: CGPoint?
    init(tab: Tab = .maps) { _tab = State(initialValue: tab) }

    private var what: (String, [String: Int]) {
        switch tab {
        case .maps: ("map", ["bg": bg])
        case .tiles: ("tiles", ["bank": bank, "palette": palette, "sprites": asSprites ? 1 : 0, "columns": 16, "rows": 24])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }

    var body: some View {
        HSplitView {
            Group { if tab == .colours { colours } else { picture } }
                .frame(minWidth: 460, maxWidth: .infinity, minHeight: 420, maxHeight: .infinity).background(Color(white: 0.12))
            side.frame(minWidth: 290, idealWidth: 310, maxWidth: 380)
        }
        .navigationTitle("Video Memory")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) }
            ToolbarItem { Picker("Zoom", selection: $zoom) { ForEach([0.5, 1, 2, 3, 4], id: \.self) { Text("\($0.formatted())×").tag($0) } } }
            ToolbarItem { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        }
        .onChange(of: machine.consoles) { (drawn, info, selected, bank, palette) = (Drawn(), Info(), nil, 0, 0) }
        .task(id: "\(machine.consoles) \(tab) \(bg) \(bank) \(asSprites) \(palette)") {
            while !Task.isCancelled {
                let (w, a) = what
                if let r = try? await machine.host?.answer({ s in (Self.draw(s, w, a), Self.look(s)) }) {
                    if Task.isCancelled { return }
                    (drawn, info) = r
                }
                try? await Task.sleep(for: .milliseconds(machine.paused ? 300 : 100))
            }
        }
        .overlay { if !machine.isOn { ContentUnavailableView("The console’s off", systemImage: "power") } }
    }

    nonisolated private static func draw(_ s: Boy, _ what: String, _ a: [String: Int]) -> Drawn {
        guard let p = s.picture(of: what, a) else { return Drawn() }
        return Drawn(image: CGImage.pixels(p.pixels, width: p.width, height: p.height, alpha: true), width: p.width, height: p.height)
    }
    nonisolated private static func look(_ s: Boy) -> Info {
        let h = s.object("hardware")
        var i = Info(console: s.object("status")["console"] as? String ?? "", colour: (h["picture"] as? JSON)?["colour"] as? Bool ?? false)
        i.backgrounds = (h["backgrounds"] as? [JSON] ?? []).map { ($0["number"] as? Int ?? 0, $0["name"] as? String ?? "", $0["on"] as? Bool ?? false, $0["scroll"] as? [Int] ?? [], $0["tiles"] as? Int ?? 0, $0["map"] as? Int ?? 0) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "") + (d["behind"] as? Bool == true ? "↓" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), tile: n("tile"), bank: n("bank"), palette: n("palette"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        return i
    }

    private var subtitle: String {
        guard machine.isOn else { return "" }
        guard let p = at, tab != .colours else { return info.console }
        let (x, y) = (Int(p.x), Int(p.y))
        switch tab {
        case .tiles: let n = y / 8 * 16 + x / 8; return String(format: "Tile $%02X, at %02X:%04X", n & 0xFF, bank, 0x8000 + n * 16)
        case .sprites: return "Sprite \(y / 16 * 10 + x / 16)"
        default: return String(format: "%d, %d: the map’s $%04X", x, y, (info.backgrounds.first { $0.n == bg }?.map ?? 0) + y / 8 * 32 + x / 8)
        }
    }

    private var picture: some View {
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                if let i = drawn.image { Image(decorative: i, scale: 1).resizable().interpolation(.none).frame(width: Double(drawn.width) * zoom, height: Double(drawn.height) * zoom) }
                if tab == .maps, frame { screen }
                if tab == .sprites, let n = selected {
                    Rectangle().strokeBorder(.tint, lineWidth: 2).frame(width: 16 * zoom, height: 16 * zoom).offset(x: Double(n % 10) * 16 * zoom, y: Double(n / 10) * 16 * zoom)
                }
            }
            .background(Color(white: 0.2))
            .contentShape(Rectangle())
            .onContinuousHover { if case .active(let p) = $0 { at = CGPoint(x: p.x / zoom, y: p.y / zoom) } else { at = nil } }
            .onTapGesture { p in
                if tab == .sprites, drawn.width > 0 { selected = min(39, Int(p.y / zoom) / 16 * 10 + Int(p.x / zoom) / 16) }
            }
            .clipped()
            .padding(16)
        }
        // (From the first of them; what all fits is in the middle.)
        .defaultScrollAnchor(.topLeading)
        .defaultScrollAnchor(.center, for: .alignment)
        .id("\(tab) \(drawn.width)")
    }

    /// What of it's on the screen. The background goes round; the window starts from its corner.
    private var screen: some View {
        let s = info.backgrounds.first { $0.n == bg }?.scroll ?? [], two = s.count == 2
        return ForEach(0..<(bg == 0 ? 4 : 1), id: \.self) { i in
            let w = bg == 0 ? 160 : max(0, 160 - max(0, two ? s[0] : 0)), h = bg == 0 ? 144 : max(0, 144 - (two ? s[1] : 0))
            let x = bg == 0 && two ? s[0] - i % 2 * 256 : 0, y = bg == 0 && two ? s[1] - i / 2 * 256 : 0
            Rectangle().strokeBorder(.yellow, lineWidth: 1.5).frame(width: Double(w) * zoom, height: Double(h) * zoom).offset(x: Double(x) * zoom, y: Double(y) * zoom)
        }.allowsHitTesting(false)
    }

    private var colours: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 3), count: 4), spacing: 3) {
            // (The background's, then the sprites': eight of each, or the three there are.)
            ForEach(Array(info.colours.enumerated()).filter { info.colour || $0.offset < 4 || (32..<40).contains($0.offset) }, id: \.offset) { n, c in
                RoundedRectangle(cornerRadius: 3).fill(colour(c)).frame(height: 24)
                    .overlay { if n == chosen { RoundedRectangle(cornerRadius: 3).strokeBorder(.white, lineWidth: 2.5) } }
                    .onTapGesture { chosen = n }.accessibilityLabel("Colour \(n)")
            }
        }.padding(20)
    }

    @ViewBuilder private var side: some View {
        switch tab {
        case .maps:
            Form {
                Section {
                    Picker("Map", selection: $bg) { ForEach(info.backgrounds, id: \.n) { Text($0.name).tag($0.n) } }.pickerStyle(.segmented)
                    if let b = info.backgrounds.first(where: { $0.n == bg }) {
                        LabeledContent("Shown", value: b.on ? "Yes" : "No")
                        LabeledContent("Kept at", value: Boy.hex(b.map))
                        LabeledContent("Its tiles", value: b.tiles == 0x8000 ? "$8000 up" : "$8800 up, or $9000")
                        if b.scroll.count == 2 { LabeledContent(bg == 0 ? "Scrolled" : "Starts at", value: "\(b.scroll[0]), \(b.scroll[1])") }
                    }
                    Toggle("Show what’s on the screen", isOn: $frame)
                }
                Section { LayerSwitches() } footer: { Text("The yellow frame’s where the screen is as the picture ends: a program can move it on the way down.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .tiles:
            Form {
                Section {
                    if info.colour { Picker("Bank", selection: $bank) { Text("0").tag(0); Text("1").tag(1) }.pickerStyle(.segmented) }
                    Picker("Drawn as", selection: $asSprites) { Text("Background").tag(false); Text("Sprites").tag(true) }
                    Stepper("Palette \(palette)", value: $palette, in: 0...(info.colour ? 7 : asSprites ? 1 : 0))
                }
                Section { Text("The first third’s for sprites, and the last for the background. Either can use the one in the middle.").foregroundStyle(.secondary) }
            }.formStyle(.grouped).onChange(of: asSprites) { palette = 0 }
        case .sprites:
            Table(info.sprites, selection: $selected) {
                TableColumn("") { s in Text("\(s.id)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(26)
                TableColumn("Where") { s in Text("\(s.x), \(s.y)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(62)
                TableColumn("Size") { s in Text("\(s.width)×\(s.height)") }.width(36)
                TableColumn("Tile") { s in Text(String(format: info.colour ? "%d:%02X" : "%2$02X", s.bank, s.tile)).monospaced() }.width(40)
                TableColumn("Pal") { s in Text("\(s.palette)") }.width(24)
                TableColumn("") { s in Text(s.flips) }.width(30)
            }.monospacedDigit()
        case .colours:
            Form {
                Section(chosen < 32 ? "The Background’s Palette \(chosen / 4), Colour \(chosen % 4)" : "The Sprites’ Palette \(chosen / 4 - 8), Colour \(chosen % 4)") {
                    let c = info.colours.indices.contains(chosen) ? info.colours[chosen] : 0, (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255)
                    RoundedRectangle(cornerRadius: 8).fill(colour(c)).frame(height: 70)
                    if info.colour {
                        LabeledContent("Red, green, blue", value: "\(r >> 3), \(g >> 3), \(b >> 3)")
                        LabeledContent("As it’s kept", value: String(format: "$%04X", r >> 3 | (g >> 3) << 5 | (b >> 3) << 10))
                        ColorPicker("Change it", selection: Binding(get: { colour(c) }, set: { change($0) }), supportsOpacity: false)
                    }
                }
                Section { Text(chosen >= 32 && chosen % 4 == 0 ? "A sprite’s first colour’s see-through, so this is never seen." : info.colour ? "The background’s eight palettes are above, and the sprites’ below." : "This one has only four greys to choose from: which are used is in Hardware ▸ The Rest.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        }
    }

    private func change(_ c: Color) {
        guard let n = NSColor(c).usingColorSpace(.sRGB) else { return }
        let v = [n.redComponent, n.greenComponent, n.blueComponent].enumerated().reduce(0) { $0 | Int(($1.element * 31).rounded()) << ($1.offset * 5) }
        machine.debugger.run("poke", ["space": "palette", "address": chosen * 2, "value": v, "size": 2])
    }
    private func copy() {
        guard let i = drawn.image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
    }
}

func colour(_ rgb: Int) -> Color { Color(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255) }
