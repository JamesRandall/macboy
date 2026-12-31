import BoyKit
import CGtk
import Foundation

/// Video memory as it is now: the background and the window whole, their tiles, the
/// sprites and the colours.
@MainActor
enum VideoWindow {
    enum Tab: String, CaseIterable { case maps = "Maps", tiles = "Tiles", sprites = "Sprites", colours = "Colours" }
    private(set) static var subtitle = ""
    static func make() -> Window { make(.maps) }
    static func make(_ tab: Tab) -> Window { VideoView(tab).window }
}

@MainActor
private final class VideoView {
    struct Sprite: Equatable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, tile: Int, bank: Int, palette: Int, flips: String, visible: Bool }
    struct Ground: Equatable, Sendable { var n: Int, name: String, on: Bool, scroll: [Int], tiles: Int, map: Int }
    struct Info: Sendable { var console = "", colour = false, grounds: [Ground] = [], sprites: [Sprite] = [], colours: [Int] = [] }
    private var m: Machine { .shared }
    private var tab: VideoWindow.Tab { didSet { changed() } }
    private var info = Info(), bg = 0, bank = 0, palette = 0, asSprites = false, frame = true, chosen = 0
    private var selected: Int?, at: (x: Int, y: Int)?
    private let picture = DotView(), title = WindowTitle("Video Memory"), left = Stack(), right = Stack(), consoleOff = StatusPage(icon: "system-shutdown-symbolic", title: "The console’s off")
    private let facts = FactsView(), sprites = Table(), swatches: DrawingArea, one: DrawingArea, colourFacts = FactsView(), colourNote = Label("", style: "dim-label").xalign(0).wrap()
    private let maps = DropDown([]), banks = DropDown(["0", "1"]), palettes = SpinButton(value: 0, range: 0...7), picker = gtk_color_dialog_button_new(gtk_color_dialog_new())!
    private var settingColour = false
    private(set) var window: Window!

    init(_ t: VideoWindow.Tab) {
        tab = t
        weak var me: VideoView?
        swatches = DrawingArea { c, w, h in me?.drawColours(c, w, h) }
        one = DrawingArea(height: 70) { c, w, h in if let me { c.paint(Paint(me.colour)); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill() } }
        me = self
        picture.zoom = 2
        picture.over = { [unowned self] c, dot, _ in over(c, dot) }
        left.add(ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER).margin(16)), name: "picture").add(swatches.margin(20), name: "colours").expand()
        left.style("video-back")
        sides()
        let zooms = [0.5, 1, 2, 3, 4], zoom = DropDown(zooms.map { "\($0.formatted())×" }, selected: 2) { [unowned self] in picture.zoom = zooms[$0] }.tooltip("Zoom")
        let group = ToggleGroup(VideoWindow.Tab.allCases.map(\.rawValue), selected: VideoWindow.Tab.allCases.firstIndex(of: t)!) { [unowned self] in tab = VideoWindow.Tab.allCases[$0] }
        let copy = Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")
        let both = Paned(.horizontal, start: left, end: right.size(width: 310), position: 700).resizes(start: true, end: false)
        let bar = HeaderBar(title: title).start(group).end(copy).end(zoom)
        window = toolWindow("Video Memory", 1040, 700, header: bar, Overlay(both) { consoleOff }.expand())
        window.minimumSize(width: 820, height: 480)
        window.keep(self)

        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in at = picture.dot(x, y); say() }
        motion.onLeave { [unowned self] in at = nil; say() }
        picture.area.add(motion)
        picture.area.onClick { [unowned self] _, x, y in
            guard tab == .sprites, let d = picture.dot(x, y) else { return }
            selected = min(39, d.y / 16 * 10 + d.x / 16)
            sprites.select([selected!])
            picture.area.queueDraw()
        }
        swatches.onClick { [unowned self] _, x, y in
            if let (_, n) = places(Double(swatches.width)).first(where: { $0.0.contains(CGPoint(x: x, y: y)) }) { chosen = n; settle() }
        }
        window.track { [unowned self] in
            _ = m.consoles
            (info, selected, bank, palette) = (Info(), nil, 0, 0)
            consoleOff.isVisible = !m.isOn
            picture.show(nil)
            say()
        }
        poll(both, { Machine.shared.paused ? 300 : 100 }, { [unowned self] in
            let (w, a) = what
            return { s in (w, a, Self.draw(s, w, a), Self.look(s)) }
        }) { [unowned self] (w: String, a: [String: Int], i: CGImage?, n: Info) in
            // (Something else may have been asked for since.)
            guard w == what.0, a == what.1 else { return }
            if tab != .colours { picture.show(i) }
            let old = info.sprites
            info = n
            if n.sprites != old { sprites.reload(count: n.sprites.count) }
            settle()
        }
        changed()
    }

    private var what: (String, [String: Int]) {
        switch tab {
        case .maps: ("map", ["bg": bg])
        case .tiles: ("tiles", ["bank": bank, "palette": palette, "sprites": asSprites ? 1 : 0, "columns": 16, "rows": 24])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }
    nonisolated private static func draw(_ s: Boy, _ what: String, _ a: [String: Int]) -> CGImage? {
        s.picture(of: what, a).flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height, alpha: true) }
    }
    nonisolated private static func look(_ s: Boy) -> Info {
        let h = s.object("hardware")
        var i = Info(console: s.object("status")["console"] as? String ?? "", colour: (h["picture"] as? JSON)?["colour"] as? Bool ?? false)
        i.grounds = (h["backgrounds"] as? [JSON] ?? []).map { Ground(n: $0["number"] as? Int ?? 0, name: $0["name"] as? String ?? "", on: $0["on"] as? Bool ?? false, scroll: $0["scroll"] as? [Int] ?? [], tiles: $0["tiles"] as? Int ?? 0, map: $0["map"] as? Int ?? 0) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "") + (d["behind"] as? Bool == true ? "↓" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), tile: n("tile"), bank: n("bank"), palette: n("palette"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        return i
    }

    /// Another tab, or another thing in it.
    private func changed() {
        at = nil
        left.visible = tab == .colours ? "colours" : "picture"
        right.visible = tab.rawValue
        picture.show(nil)
        settle()
    }
    private var ground: Ground? { info.grounds.first { $0.n == bg } }
    private func say() {
        title.subtitle = !m.isOn ? "" : at.map { p in
            switch tab {
            case .tiles: let n = p.y / 8 * 16 + p.x / 8; return String(format: "Tile $%02X, at %02X:%04X", n & 0xFF, bank, 0x8000 + n * 16)
            case .sprites: return "Sprite \(p.y / 16 * 10 + p.x / 16)"
            default: return String(format: "%d, %d: the map’s $%04X", p.x, p.y, (ground?.map ?? 0) + p.y / 8 * 32 + p.x / 8)
            }
        } ?? info.console
        window?.title = title.subtitle.isEmpty ? "Video Memory" : "Video Memory: \(info.console)"
    }
    /// Brings everything at the side up to date.
    private func settle() {
        say()
        picture.area.queueDraw()
        switch tab {
        case .maps:
            if !info.grounds.isEmpty { maps.setItems(info.grounds.map(\.name), selected: info.grounds.firstIndex { $0.n == bg } ?? 0) }
            facts.show([ground.map { b in Facts("On the Screen", [("Shown", b.on ? "Yes" : "No"), ("Kept at", Boy.hex(b.map)), ("Its tiles", b.tiles == 0x8000 ? "$8000 up" : "$8800 up, or $9000"),
                                                                 b.scroll.count == 2 ? (bg == 0 ? "Scrolled" : "Starts at", "\(b.scroll[0]), \(b.scroll[1])") : nil]) }])
        case .tiles:
            gtk_widget_set_sensitive(banks.widget, info.colour ? 1 : 0)
            gtk_spin_button_set_range(cast(palettes.widget), 0, info.colour ? 7 : asSprites ? 1 : 0)
        case .sprites: break
        case .colours:
            let c = colour, (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255)
            colourFacts.show([Facts(chosen < 32 ? "The Background’s Palette \(chosen / 4), Colour \(chosen % 4)" : "The Sprites’ Palette \(chosen / 4 - 8), Colour \(chosen % 4)",
                                    info.colour ? [("Red, green, blue", "\(r >> 3), \(g >> 3), \(b >> 3)"), ("As it’s kept", String(format: "$%04X", r >> 3 | (g >> 3) << 5 | (b >> 3) << 10))] : [])])
            colourNote.text = chosen >= 32 && chosen % 4 == 0 ? "A sprite’s first colour’s see-through, so this is never seen." : info.colour ? "The background’s eight palettes are above, and the sprites’ below." : "This one has only four greys to choose from: which are used is in Hardware ▸ The Rest."
            gtk_widget_set_visible(cast(picker), info.colour ? 1 : 0)
            var v = GdkRGBA(red: Float(r) / 255, green: Float(g) / 255, blue: Float(b) / 255, alpha: 1)
            settingColour = true
            if let now = gtk_color_dialog_button_get_rgba(cast(picker)), gdk_rgba_equal(now, &v) == 0 { gtk_color_dialog_button_set_rgba(cast(picker), &v) }
            settingColour = false
            swatches.queueDraw()
            one.queueDraw()
        }
    }

    /// What of it's on the screen: the background goes round, and the window starts from its corner. Or the sprite that's chosen.
    private func over(_ c: Cairo, _ dot: Double) {
        if tab == .maps, frame, picture.image != nil {
            let s = ground?.scroll ?? [], two = s.count == 2
            c.rectangle(0, 0, 256 * dot, 256 * dot)
            c.clip()
            c.color(1, 0.85, 0.1)
            for i in 0..<(bg == 0 ? 4 : 1) {
                let w = bg == 0 ? 160 : max(0, 160 - max(0, two ? s[0] : 0)), h = bg == 0 ? 144 : max(0, 144 - (two ? s[1] : 0))
                let x = bg == 0 && two ? s[0] - i % 2 * 256 : 0, y = bg == 0 && two ? s[1] - i / 2 * 256 : 0
                c.rectangle(Double(x) * dot + 0.75, Double(y) * dot + 0.75, Double(w) * dot - 1.5, Double(h) * dot - 1.5)
                c.stroke(width: 1.5)
            }
        }
        if tab == .sprites, let n = selected { c.accent(); c.rectangle(Double(n % 10) * 16 * dot + 1, Double(n / 10) * 16 * dot + 1, 16 * dot - 2, 16 * dot - 2); c.stroke(width: 2) }
    }

    // MARK: Colours

    private var colour: Int { info.colours.indices.contains(chosen) ? info.colours[chosen] : 0 }
    /// (The background's, then the sprites': eight of each, or the three there are.)
    private func places(_ w: Double) -> [(CGRect, Int)] {
        let each = (w - 9) / 4
        return info.colours.indices.filter { info.colour || $0 < 4 || (32..<40).contains($0) }.enumerated().map { i, n in (CGRect(x: Double(i % 4) * (each + 3), y: Double(i / 4) * 27, width: each, height: 24), n) }
    }
    private func drawColours(_ c: Cairo, _ w: Double, _ h: Double) {
        for (r, n) in places(w) {
            c.paint(Paint(info.colours[n]))
            c.roundedRectangle(r.minX, r.minY, r.width, r.height, radius: 3)
            c.fill()
            if n == chosen { c.color(1, 1, 1); c.roundedRectangle(r.minX + 1.25, r.minY + 1.25, r.width - 2.5, r.height - 2.5, radius: 3); c.stroke(width: 2.5) }
        }
    }

    // MARK: The side

    private func sides() {
        func note(_ s: String) -> Widget { Label(s, style: "dim-label").xalign(0).wrap() }
        func page(_ w: [Widget]) -> Widget { ScrolledWindow(Box(.vertical, spacing: 14) { w }.margin(16), horizontal: GTK_POLICY_NEVER) }
        func line(_ n: String, _ w: Widget) -> Widget { Box(.horizontal, spacing: 8) { Label(n).xalign(0).expand(horizontal: true); w } }
        maps.object.onChange("selected") { [unowned self] in if info.grounds.indices.contains(maps.selected), bg != info.grounds[maps.selected].n { bg = info.grounds[maps.selected].n; changed() } }
        banks.object.onChange("selected") { [unowned self] in bank = banks.selected }
        palettes.object.on("value-changed") { [unowned self] in palette = Int(palettes.value) }
        right.add(page([line("Map", maps), facts.box, CheckButton("Show what’s on the screen", isOn: true) { [unowned self] in frame = $0; picture.area.queueDraw() }, ChipsWindow.layers(),
                        note("The yellow frame’s where the screen is as the picture ends: a program can move it on the way down.")]), name: "Maps")
        right.add(page([line("Bank", banks), line("Drawn as", DropDown(["Background", "Sprites"]) { [unowned self] in asSprites = $0 == 1; palettes.value = 0; settle() }), line("Palette", palettes),
                        note("The first third’s for sprites, and the last for the background. Either can use the one in the middle.")]), name: "Tiles")
        let s = { [unowned self] (n: Int) in info.sprites.indices.contains(n) ? info.sprites[n] : Sprite(id: 0, x: 0, y: 0, width: 0, height: 0, tile: 0, bank: 0, palette: 0, flips: "", visible: false) }
        sprites.column("", width: 34) { "\(s($0).id)" }
        sprites.column("Where", width: 80) { "\(s($0).x), \(s($0).y)" + (s($0).visible ? "" : " –") }
        sprites.column("Size", width: 48) { "\(s($0).width)×\(s($0).height)" }
        sprites.column("Tile", width: 54, monospace: true) { [unowned self] in info.colour ? String(format: "%d:%02X", s($0).bank, s($0).tile) : String(format: "%02X", s($0).tile) }
        sprites.column("Pal", width: 38) { "\(s($0).palette)" }
        sprites.column("", width: 34) { s($0).flips }
        sprites.onSelectionChanged { [unowned self] in if let n = $0.first { selected = n; picture.area.queueDraw() } }
        right.add(ScrolledWindow(sprites), name: "Sprites")
        GObjectRef(picker).onChange("rgba") { [unowned self] in
            guard !settingColour, let c = gtk_color_dialog_button_get_rgba(cast(picker))?.pointee else { return }
            let v = [c.red, c.green, c.blue].enumerated().reduce(0) { $0 | Int(($1.element * 31).rounded()) << ($1.offset * 5) }
            m.debugger.run("poke", ["space": "palette", "address": chosen * 2, "value": v, "size": 2])
        }
        right.add(page([one, colourFacts.box, Widget(cast(picker) as WidgetPointer).tooltip("Change it"), colourNote]), name: "Colours")
    }
}
