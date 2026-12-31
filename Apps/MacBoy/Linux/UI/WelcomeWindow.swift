import BoyKit
import CGtk
import Foundation

/// The first thing MacBoy shows (unless Preferences says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying.
@MainActor
enum WelcomeWindow {
    private static var m: Machine { .shared }
    private static func go(_ run: () -> Void) { run(); Windows.dismiss(.welcome) }
    private static func play(_ n: Int) { if let u = Included.all[n].url { m.open(u) } }

    static func make() -> Window {
        let hero = Box(.horizontal, spacing: 32) {
            Box(.vertical, spacing: 12) {
                Label("Welcome to", style: "title-2", "dim-label").xalign(0)
                Label(App.name, style: "hero").xalign(0)
                Label("The Game Boy and the Game Boy Color, on a screen you can see in the dark. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.", style: "title-4", "dim-label").xalign(0).wrap().maxWidthChars(48)
                LittleButtons.make(20).align(horizontal: GTK_ALIGN_START)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            LittleGarden.make().align(vertical: GTK_ALIGN_CENTER)
        }
        let cards = Box(.horizontal, spacing: 18) {
            card("first", "The Console", "Grey, Pocket, Color, or a Super Game Boy with its borders. Saves are kept, clocks keep time, and there’s a printer on the cable if you’d like one.", Art.cartridge()) {
                if let g = GameLibrary.shared.recent.first { Button("Continue \(g.title)") { go { m.open(g.url, resume: m.hasResume(g.url)) } }.tooltip("Pick up where you left off") }
                Button("Try a Demo") { go { play(0) } }.tooltip("One of the programs that come with \(App.name)")
                Button("Open a Cartridge…") { m.openCartridge() }.style("first").tooltip("A ROM: GB, GBC or SGB, zipped or not. Or SM83 source")
            }
            card("second", "Game Library", "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Game Boy Classics, a Top 25 to look out on your shelves.", Art.covers()) {
                Button("Browse Games") { go { Windows.open(.library) } }.style("second")
            }
            card("third", "The Debugger", "Step forwards, or backwards. Watch memory, look inside video memory, silence a channel, hide the window, patch code as it runs, and see which routine is eating the frame.", Art.code()) {
                Button("Look at Video Memory") { go { Windows.open(.console); Windows.open(.video) } }
                Button("Open the Debugger") { go { Windows.open(.console); Windows.open(.debugger) } }.style("third")
            }
        }.homogeneous()
        let explore = Box(.horizontal, spacing: 12) {
            tile("network-server-symbolic", "Let an AI drive", "Connect an agent with MCP") { Windows.open(.agentSetup) }
            tile("weather-windy-symbolic", "Fly a kite", "A new sky for every line") { go { play(1) } }
            tile("document-edit-symbolic", "Write something", "Open SM83 source, and it runs") { go { play(2); Windows.open(.debugger) } }
            tile("starred-symbolic", "What’s new in \(WhatsNew.version)", "Everything in this version", new: WhatsNew.unseen) { Windows.open(.whatsNew) }
        }.homogeneous()
        let all = LaunchScreen.allCases
        let launch = DropDown(all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
        let footer = Box(.horizontal, spacing: 10) {
            Label("When \(App.name) opens, show", style: "dim-label")
            launch
            Spacer()
            Label("Menu ▸ Welcome to \(App.name) brings this back.", style: "dim-label")
        }
        let body = Box(.vertical, spacing: 24) { hero; cards; Label("Things to Try", style: "heading", "dim-label").xalign(0); explore; footer }.margin(top: 0, bottom: 22, start: 36, end: 36)
        let w = toolWindow("Welcome to \(App.name)", 1080, 960, header: HeaderBar(title: Label("")), ScrolledWindow(body, horizontal: GTK_POLICY_NEVER).expand())
        w.style("home")
        // (It's dark whatever the rest of the desktop is.)
        w.minimumSize(width: 900, height: 480)
        body.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            go { m.open(f) }
            return true
        }
        // A cartridge chosen from here has gone in.
        let before = m.consoles
        w.track { if m.consoles != before { MainLoop.after(0) { w.close() } } }
        return w
    }

    private static func card(_ style: String, _ title: String, _ blurb: String, _ art: Widget, @WidgetList _ actions: () -> [Widget]) -> Widget {
        Box(.vertical, spacing: 12) {
            art.size(height: 132)
            Label(title, style: "title-2").xalign(0)
            Label(blurb, style: "dim-label").xalign(0).wrap().align(vertical: GTK_ALIGN_START).expand(vertical: true)
            Box(.vertical, spacing: 8, actions)
        }.style("home-card", style)
    }
    private static func tile(_ icon: String, _ title: String, _ detail: String, new: Bool = false, _ run: @escaping () -> Void) -> Widget {
        Button(child: Box(.horizontal, spacing: 12) {
            Icon(icon, size: 22)
            Box(.vertical, spacing: 2) { Label(title, style: "heading").xalign(0).ellipsize(); Label(detail, style: "caption", "dim-label").xalign(0).ellipsize() }.expand(horizontal: true)
            if new { Label("New", style: "new").align(vertical: GTK_ALIGN_CENTER) }
        }, run).style("explore")
    }
}

/// Something that moves, drawn so many times a second while it can be seen.
@MainActor
func moving(_ width: Int32, _ height: Int32, _ perSecond: Double, _ draw: @escaping @MainActor (Cairo, Double, Double, Double) -> Void) -> DrawingArea {
    let from = Date.now.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600), started = CACurrentMediaTime()
    let d = DrawingArea(width: width, height: height) { c, w, h in draw(c, w, h, from + CACurrentMediaTime() - started) }
    var last = 0.0
    d.onTick { _ in
        let t = CACurrentMediaTime()
        if t - last >= 1 / perSecond - 0.004 { last = t; d.queueDraw() }
        return true
    }
    return d.canTarget(false)
}

/// What there is to press: a cross, two round ones, and two little ones lying down.
@MainActor
enum LittleButtons {
    static func make(_ s: Double) -> Widget {
        DrawingArea(width: Int32(s * 9.6), height: Int32(s * 1.9)) { c, _, h in
            let y = h / 2
            c.color(0.30, 0.30, 0.30)
            c.roundedRectangle(0, y - s * 0.32, s * 1.9, s * 0.64, radius: s * 0.14); c.fill()
            c.roundedRectangle(s * 0.63, y - s * 0.95, s * 0.64, s * 1.9, radius: s * 0.14); c.fill()
            c.color(1, 1, 1, 0.1); c.circle(s * 0.95, y, radius: s * 0.21); c.fill()
            c.color(0.45, 0.45, 0.45)
            for i in 0..<2 { c.roundedRectangle(s * (2.8 + 1.35 * Double(i)), y - s * 0.16, s * 0.95, s * 0.32, radius: s * 0.16); c.fill() }
            for (i, l) in ["B", "A"].enumerated() {
                let x = s * (6.675 + 1.75 * Double(i)), font = "Sans Heavy \(Int(s * 0.66))px", r = s * 0.675
                c.circle(x, y, radius: r)
                c.shade((x, y - r), (x, y + r), [(Look.berry, 1), (Paint(0.50, 0.08, 0.28), 1)])
                let m = c.measure(l, font: font)
                c.color(1, 1, 1, 0.85)
                c.text(l, x: x - m.width / 2, y: y - m.height / 2, font: font)
            }
        }.align(horizontal: GTK_ALIGN_CENTER).canTarget(false)
    }
}

/// A garden on a small green screen, and a bee; and now and then colour comes across it.
@MainActor
enum LittleGarden {
    static func make() -> Widget {
        moving(420, 264, 30) { c, w, h, t in
            plastic(c, 0, 0, w, h, 26)
            c.color(0.27, 0.26, 0.33); c.roundedRectangle(20, 16, w - 40, h - 32, radius: 10); c.fill()
            let (across, down) = (GardenPicture.across, GardenPicture.down)
            let dot = min((w - 68) / Double(across), (h - 60) / Double(down)), x0 = (w - dot * Double(across)) / 2, y0 = (h - dot * Double(down)) / 2
            guard let i = GardenPicture.draw(t) else { return }
            c.image(PlatformImage(i), x: x0, y: y0, width: dot * Double(across), height: dot * Double(down), smooth: false)
            // The gaps between its dots.
            c.color(1, 1, 1, 0.13)
            for y in 0...down { c.rectangle(x0, y0 + Double(y) * dot, dot * Double(across), 0.6) }
            for x in 0...across { c.rectangle(x0 + Double(x) * dot, y0, 0.6, dot * Double(down)) }
            c.fill()
        }.accessibleLabel("A bee over some flowers, on a small green screen, with colour coming across it")
    }
    /// Chalky plastic.
    static func plastic(_ c: Cairo, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double) {
        c.roundedRectangle(x, y, w, h, radius: r)
        c.shade((x, y), (x + w, y + h), [(Paint(0.91, 0.90, 0.86), 1), (Paint(0.71, 0.70, 0.67), 1)])
        c.roundedRectangle(x + 0.7, y + 0.7, w - 1.4, h - 1.4, radius: r)
        c.color(1, 1, 1, 0.5)
        c.stroke(width: 1.4)
    }
}

@MainActor
private enum Art {
    private static func back(_ c: Cairo, _ w: Double, _ h: Double, _ a: Paint, _ b: Paint) {
        c.roundedRectangle(0, 0, w, h, radius: 12)
        c.clip()
        c.rectangle(0, 0, w, h)
        c.shade((0, 0), (w, h), [(a, 0.42), (b, 0.08)])
    }
    /// A cartridge, going in.
    static func cartridge() -> Widget {
        moving(200, 132, 30) { c, w, h, t in
            back(c, w, h, Look.berry, Look.slate)
            let x = w / 2 - 53, y = h - 122 + 5 * sin(t * 1.3)
            LittleGarden.plastic(c, x, y, 106, 112, 6)
            c.color(0, 0, 0, 0.18)
            for i in 0..<3 { c.roundedRectangle(x + 22, y + 7 + Double(i) * 5, 62, 2, radius: 1); c.fill() }
            c.save()
            c.roundedRectangle(x + 12, y + 26, 82, 66, radius: 4)
            c.clip()
            c.rectangle(x + 12, y + 26, 82, 66)
            c.shade((x, y + 26), (x, y + 92), [(Look.moss, 1), (Paint(0.13, 0.33, 0.30), 1)])
            for i in 0..<2 {
                c.move(x + 12, y + 92)
                for n in stride(from: 0.0, through: 82, by: 2) { c.line(x + 12 + n, y + 26 + 66 * (0.58 + 0.2 * Double(i)) - 6 * sin(n / (11 + 6 * Double(i)) + Double(i) * 2)) }
                c.line(x + 94, y + 92)
                c.color(0, 0, 0, i == 0 ? 0.18 : 0.28)
                c.fill()
            }
            c.color(1, 1, 1, 0.75); c.circle(x + 80, y + 41, radius: 6.5); c.fill()
            c.restore()
            c.color(0.24, 0.22, 0.27); c.rectangle(0, h - 24, w, 24); c.fill()
            c.color(0, 0, 0, 0.7); c.rectangle(w / 2 - 60, h - 24, 120, 5); c.fill()
        }
    }
    /// Some covers, fanned out: the user's own, or the Classics'.
    static func covers() -> Widget {
        let l = GameLibrary.shared, mine = l.games.filter { l.cover($0) != nil }.prefix(5)
        let all: [Cover.What] = mine.count >= 5 ? mine.map { .of($0) } : [5, 2, 0, 1, 12].map { .of(Classic.all[$0]) }
        return DrawingArea(width: 200, height: 132) { c, w, h in
            back(c, w, h, Look.moss, Look.berry)
            for i in [0, 4, 1, 3, 2] {
                let place = Double(i) - 2
                c.save()
                c.translate(w / 2 + place * 42, h / 2 + 48 + abs(place) * 7)
                cairo_rotate(c.context, place * 9 * .pi / 180)
                c.translate(-42, -84)
                c.color(0, 0, 0, 0.35); c.roundedRectangle(-2, 0, 88, 88, radius: 7); c.fill()
                c.roundedRectangle(0, 0, 84, 84, radius: 5)
                c.clip()
                Cover.draw(c, all[i], 84, 84)
                c.restore()
            }
        }.canTarget(false)
    }
    /// Code scrolling past a breakpoint.
    private static let lines = ["ld     hl, wPlayer", "ld     a, [hl+]", "add    [hl]", "ld     [hl-], a", "bit    7, a", "call   MoveSprites", "ldh    a, [rLY]", "cp     144", "jr     nz, Wait", "halt", "jr     Loop"]
    static func code() -> Widget {
        moving(200, 132, 4) { c, w, h, t in
            back(c, w, h, Look.slate, Look.berry)
            for row in 0..<7 {
                let i = (Int(t / 0.8) + row) % lines.count, y = h / 2 + (Double(row) - 3.5) * 18, font = "Monospace 12px"
                if row == 3 { c.paint(Look.slate); c.rectangle(0, y, w, 18); c.fill() }
                if i == 5 { c.color(1, 0.25, 0.25); c.circle(16, y + 9, radius: 4); c.fill() }
                c.color(1, 1, 1, 0.35); c.text(String(format: "01:%04X", 0x4A40 + i * 2), x: 28, y: y + 1, font: font)
                if row == 3 { c.color(0, 0, 0) } else { c.color(1, 1, 1, 0.85) }
                c.text(lines[i], x: 92, y: y + 1, font: font)
            }
        }
    }
}
