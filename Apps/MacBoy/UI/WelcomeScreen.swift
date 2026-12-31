import BoyKit
import SwiftUI

/// The first thing MacBoy shows (unless Settings says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying. (After MacBeeb's and MacArch's.)
struct WelcomeScreen: View {
    static let title = "Welcome to MacBoy"
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    @State private var library = GameLibrary.shared
    @State private var unseen = WhatsNew.unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            hero
            HStack(alignment: .top, spacing: 18) { consoleCard; gamesCard; debugCard }
                .fixedSize(horizontal: false, vertical: true)
            explore
            footer
        }
        .padding(.horizontal, 36).padding(.top, 30).padding(.bottom, 22)
        .frame(width: 1060)
        .background(HomeBackground())
        .preferredColorScheme(.dark)
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first(where: Machine.canOpen) else { return false }
            go { Machine.shared.open(u) }
            return true
        }
    }

    private func go(_ action: () -> Void) {
        action()
        Windows.dismiss?(id: Windows.ID.welcome.rawValue)
    }

    // MARK: Hero

    private var hero: some View {
        HStack(alignment: .center, spacing: 32) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Welcome to").font(.title2.weight(.medium)).foregroundStyle(.secondary)
                Text("MacBoy")
                    .font(.system(size: 64, weight: .heavy, design: .rounded))
                    .foregroundStyle(LinearGradient(colors: [.white, Color(white: 0.78)], startPoint: .top, endPoint: .bottom))
                Text("The Game Boy and the Game Boy Color, on a screen you can see in the dark. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.")
                    .font(.title3).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 470, alignment: .leading)
                LittleButtons().padding(.top, 4)
            }
            Spacer(minLength: 0)
            LittleGarden().frame(width: 420, height: 264)
        }
    }

    // MARK: The three parts

    private var consoleCard: some View {
        WelcomeCard(colour: Look.berry, symbol: "gamecontroller", title: "The Console",
                    blurb: "Grey, Pocket, Color, or a Super Game Boy with its borders. Saves are kept, clocks keep time, and there’s a printer on the cable if you’d like one.") {
            CartridgeArt()
        } actions: {
            if let g = library.recent.first {
                Button { go { Machine.shared.open(g.url, resume: Machine.shared.hasResume(g.url)) } } label: {
                    Label("Continue \(g.title)", systemImage: "play.fill").lineLimit(1).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered).controlSize(.large)
                .help("Pick up where you left off")
            }
            Button { if let u = Included.all[0].url { go { Machine.shared.open(u) } } } label: { Label("Try a Demo", systemImage: "sparkles.tv").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
                .help("One of the programs that come with MacBoy")
            Button { let m = Machine.shared; m.openCartridge(); if m.isOn { go {} } } label: { Label("Open a Cartridge…", systemImage: "square.and.arrow.down").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Look.berry).controlSize(.large)
                .help("A ROM: GB, GBC or SGB, zipped or not. Or SM83 source")
        }
    }

    private var gamesCard: some View {
        WelcomeCard(colour: Look.moss, symbol: "books.vertical", title: "Game Library",
                    blurb: "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the Game Boy Classics, a Top 25 to look out on your shelves.") {
            CoverFan()
        } actions: {
            Button { go { Windows.open(.library) } } label: { Label("Browse Games", systemImage: "gamecontroller").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Look.moss).controlSize(.large)
        }
    }

    private var debugCard: some View {
        WelcomeCard(colour: Look.slate, symbol: "ladybug", title: "The Debugger",
                    blurb: "Step forwards, or backwards. Watch memory, look inside video memory, silence a channel, hide the window, patch code as it runs, and see which routine is eating the frame.") {
            CodeArt()
        } actions: {
            Button { go { Windows.open(.console); Windows.open(.video) } } label: { Label("Look at Video Memory", systemImage: "square.grid.3x3.square").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
            Button { go { Windows.open(.console); Windows.open(.debugger) } } label: { Label("Open the Debugger", systemImage: "hammer").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Look.slate).controlSize(.large)
        }
    }

    // MARK: Explore

    private var explore: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Things to Try").font(.headline).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ExploreTile(symbol: "brain", colour: Look.slate, title: "Let an AI drive", detail: "Connect an agent with MCP") { Windows.open(.agentSetup) }
                ExploreTile(symbol: "wind", colour: Look.berry, title: "Fly a kite", detail: "A new sky for every line") { if let u = Included.all[1].url { go { Machine.shared.open(u) } } }
                ExploreTile(symbol: "hammer", colour: .orange, title: "Write something", detail: "Open SM83 source, and it runs") {
                    if let u = Included.all[2].url { go { Machine.shared.open(u); Windows.open(.debugger) } }
                }
                ExploreTile(symbol: "gift", colour: Look.moss, title: "What’s new in \(WhatsNew.version)", detail: "Everything in this version", badge: unseen ? "New" : nil) {
                    unseen = false
                    Windows.open(.whatsNew)
                }
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("When MacBoy opens, show").foregroundStyle(.secondary)
            Picker("When MacBoy opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }.labelsHidden().fixedSize()
            Spacer()
            Text("Window ▸ Welcome to MacBoy brings this back.").font(.callout).foregroundStyle(.tertiary)
        }
    }
}

// MARK: - Pieces

private struct WelcomeCard<Art: View, Actions: View>: View {
    let colour: Color
    let symbol: String
    var fallback: String?
    let title: String
    let blurb: String
    @ViewBuilder var art: Art
    @ViewBuilder var actions: Actions
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            art.frame(height: 132).frame(maxWidth: .infinity).clipShape(RoundedRectangle(cornerRadius: 12))
            HStack(spacing: 8) {
                Image(systemName: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) == nil ? fallback ?? "square" : symbol).foregroundStyle(colour)
                Text(title).font(.title2.weight(.bold))
            }
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            VStack(spacing: 8) { actions }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { RoundedRectangle(cornerRadius: 18).fill(.white.opacity(hovering ? 0.085 : 0.055)) }
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(LinearGradient(colors: [colour.opacity(hovering ? 0.9 : 0.45), .white.opacity(0.06)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5)
        }
        .shadow(color: colour.opacity(hovering ? 0.35 : 0), radius: 22)
        .scaleEffect(hovering ? 1.012 : 1)
        .animation(.snappy(duration: 0.2), value: hovering)
        .onHover { hovering = $0 }
    }
}

private struct ExploreTile: View {
    let symbol: String, colour: Color, title: String, detail: String
    var badge: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.title2).foregroundStyle(colour).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let badge { Text(badge).font(.caption.weight(.bold)).padding(.horizontal, 7).padding(.vertical, 3).background(colour, in: Capsule()) }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(.white.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(colour.opacity(hovering ? 0.7 : 0), lineWidth: 1.5) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.snappy(duration: 0.15), value: hovering)
    }
}

private struct HomeBackground: View {
    var body: some View {
        ZStack {
            Look.plum
            RadialGradient(colors: [Look.berry.opacity(0.26), .clear], center: UnitPoint(x: 0.05, y: 0), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Look.moss.opacity(0.13), .clear], center: UnitPoint(x: 1, y: 0.15), startRadius: 0, endRadius: 560)
            RadialGradient(colors: [Look.slate.opacity(0.10), .clear], center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: 600)
        }
        .ignoresSafeArea()
    }
}

/// What there is to press: a cross, two round ones, and two little ones lying down.
struct LittleButtons: View {
    var size = 20.0
    var body: some View {
        HStack(alignment: .center, spacing: size * 0.9) {
            ZStack {
                ForEach([0.0, 90], id: \.self) { a in
                    RoundedRectangle(cornerRadius: size * 0.14).fill(Color(white: 0.30)).frame(width: size * 1.9, height: size * 0.64).rotationEffect(.degrees(a))
                }
                Circle().fill(.white.opacity(0.10)).frame(width: size * 0.42)
            }.frame(width: size * 1.9, height: size * 1.9)
            HStack(spacing: size * 0.4) { ForEach(0..<2) { _ in Capsule().fill(Color(white: 0.45)).frame(width: size * 0.95, height: size * 0.32) } }
            HStack(spacing: size * 0.4) { button("B"); button("A") }
        }
        .accessibilityHidden(true)
    }
    private func button(_ l: String) -> some View {
        Circle().fill(LinearGradient(colors: [Look.berry, Color(red: 0.50, green: 0.08, blue: 0.28)], startPoint: .top, endPoint: .bottom))
            .overlay { Circle().strokeBorder(.white.opacity(0.22), lineWidth: 1) }
            .overlay { Text(l).font(.system(size: size * 0.66, weight: .heavy, design: .rounded)).foregroundStyle(.white.opacity(0.85)) }
            .frame(width: size * 1.35, height: size * 1.35)
    }
}

/// Chalky plastic, with a bit of a grain to it.
private struct Plastic: View {
    var radius = 20.0
    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: radius).fill(LinearGradient(colors: [Color(red: 0.91, green: 0.90, blue: 0.86), Color(red: 0.71, green: 0.70, blue: 0.67)], startPoint: .topLeading, endPoint: .bottomTrailing))
            Canvas { g, size in
                var seed: UInt64 = 7
                func next() -> Double { seed = seed &* 6364136223846793005 &+ 1442695040888963407; return Double(seed >> 40) / Double(1 << 24) }
                for _ in 0..<Int(size.width * size.height / 60) { g.fill(Path(CGRect(x: next() * size.width, y: next() * size.height, width: 1, height: 1)), with: .color((next() > 0.5 ? Color.white : .black).opacity(0.10))) }
            }.clipShape(RoundedRectangle(cornerRadius: radius))
            RoundedRectangle(cornerRadius: radius).strokeBorder(LinearGradient(colors: [.white.opacity(0.9), .black.opacity(0.28)], startPoint: .top, endPoint: .bottom), lineWidth: 1.4)
        }
    }
}

/// A cartridge, going in.
private struct CartridgeArt: View {
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate
            ZStack(alignment: .bottom) {
                LinearGradient(colors: [Look.berry.opacity(0.45), Look.slate.opacity(0.08)], startPoint: .topLeading, endPoint: .bottomTrailing)
                ZStack(alignment: .top) {
                    Plastic(radius: 6)
                    // Somewhere to put a thumb.
                    VStack(spacing: 3) { ForEach(0..<3) { _ in Capsule().fill(.black.opacity(0.18)).frame(width: 62, height: 2) } }.padding(.top, 7)
                    RoundedRectangle(cornerRadius: 4)
                        .fill(LinearGradient(colors: [Look.moss, Color(red: 0.13, green: 0.33, blue: 0.30)], startPoint: .top, endPoint: .bottom))
                        .overlay(alignment: .bottom) { Hills().clipShape(RoundedRectangle(cornerRadius: 4)) }
                        .overlay(alignment: .topTrailing) { Circle().fill(.white.opacity(0.75)).frame(width: 13).padding(8) }
                        .frame(width: 82, height: 66).padding(.top, 26)
                }
                .frame(width: 106, height: 112)
                .shadow(color: .black.opacity(0.5), radius: 10, y: 4)
                .offset(y: -10 + 5 * sin(t * 1.3))
                Rectangle().fill(Color(red: 0.24, green: 0.22, blue: 0.27)).frame(height: 24).overlay(alignment: .top) { Rectangle().fill(.black.opacity(0.7)).frame(width: 120, height: 5) }
            }
        }
        .accessibilityHidden(true)
    }
}

private struct Hills: View {
    var body: some View {
        Canvas { g, size in
            for (i, c) in [Color.black.opacity(0.18), Color.black.opacity(0.28)].enumerated() {
                g.fill(Path { p in
                    p.move(to: CGPoint(x: 0, y: size.height))
                    for x in stride(from: 0, through: size.width, by: 2) { p.addLine(to: CGPoint(x: x, y: size.height * (0.58 + 0.2 * Double(i)) - 6 * sin(x / (11 + 6 * Double(i)) + Double(i) * 2))) }
                    p.addLine(to: CGPoint(x: size.width, y: size.height))
                }, with: .color(c))
            }
        }
    }
}

/// Some covers, fanned out: the user's own, or the Classics'.
private struct CoverFan: View {
    @State private var library = GameLibrary.shared
    var body: some View {
        ZStack {
            LinearGradient(colors: [Look.moss.opacity(0.36), Look.berry.opacity(0.08)], startPoint: .topLeading, endPoint: .bottomTrailing)
            let mine = library.games.filter { library.cover($0) != nil }.prefix(5)
            ForEach(0..<5) { i in
                let place = Double(i) - 2
                Group {
                    if mine.count >= 5 { CoverView(game: mine[i]) } else { DrawnCover(classic: Classic.all[[5, 2, 0, 1, 12][i]]) }
                }
                .frame(width: 84, height: 84)
                .clipShape(RoundedRectangle(cornerRadius: 5))
                .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                .rotationEffect(.degrees(place * 9), anchor: .bottom)
                .offset(x: place * 42, y: abs(place) * 7 + 6)
                .zIndex(-abs(place))
            }
        }
        .accessibilityHidden(true)
    }
}

/// Code scrolling past a breakpoint.
private struct CodeArt: View {
    static let code = ["ld     hl, wPlayer", "ld     a, [hl+]", "add    [hl]", "ld     [hl-], a", "bit    7, a", "call   MoveSprites", "ldh    a, [rLY]", "cp     144", "jr     nz, Wait", "halt", "jr     Loop"]
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.8)) { c in
            let n = Int(c.date.timeIntervalSinceReferenceDate / 0.8)
            ZStack(alignment: .leading) {
                LinearGradient(colors: [Look.slate.opacity(0.36), Look.berry.opacity(0.08)], startPoint: .topLeading, endPoint: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<7) { row in
                        let i = (n + row) % Self.code.count
                        HStack(spacing: 8) {
                            Circle().fill(i == 5 ? Color.red : .clear).frame(width: 8, height: 8)
                            Text(String(format: "01:%04X", 0x4A40 + i * 2)).foregroundStyle(.white.opacity(0.35))
                            Text(Self.code[i]).foregroundStyle(row == 3 ? Color.black : .white.opacity(0.85))
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)
                        .background(row == 3 ? Look.slate : .clear)
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            }
        }
        .accessibilityHidden(true)
    }
}

/// A garden on a small green screen, and a bee; and now and then colour comes across it.
struct LittleGarden: View {
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)
            if let i = GardenPicture.draw(t) { Image(decorative: i, scale: 1).resizable().interpolation(.none) }
        }
        .overlay {
            // The gaps between its dots.
            Canvas { g, size in
                let px = size.width / Double(GardenPicture.across)
                for y in 0...GardenPicture.down { g.fill(Path(CGRect(x: 0, y: Double(y) * px, width: size.width, height: 0.6)), with: .color(.white.opacity(0.13))) }
                for x in 0...GardenPicture.across { g.fill(Path(CGRect(x: Double(x) * px, y: 0, width: 0.6, height: size.height)), with: .color(.white.opacity(0.13))) }
            }
        }
        .aspectRatio(Double(GardenPicture.across) / Double(GardenPicture.down), contentMode: .fit)
        .padding(14)
        .background(RoundedRectangle(cornerRadius: 10).fill(Color(red: 0.27, green: 0.26, blue: 0.33)))
        .padding(.horizontal, 20).padding(.vertical, 16)
        .background(Plastic(radius: 26).shadow(color: .black.opacity(0.6), radius: 18, y: 8))
        .shadow(color: Look.berry.opacity(0.35), radius: 34)
        .accessibilityElement()
        .accessibilityLabel("A bee over some flowers, on a small green screen, with colour coming across it")
    }
}

/// With the welcome screen as the opening screen, MacBoy's a place to
/// come back to: closing the last other window brings it back, and closing
/// that quits.
@MainActor
enum WelcomeReturn {
    static func start() {
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            let title = (note.object as? NSWindow)?.title
            MainActor.assumeIsolated {
                guard LaunchScreen.preference == .welcome, !AppSettings.isSelfTest else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !NSApp.windows.contains(where: { $0.isVisible && !($0 is NSPanel) && $0.styleMask.contains(.titled) }) else { return }
                    if title == WelcomeScreen.title { NSApp.terminate(nil) } else { Windows.open(.welcome) }
                }
            }
        }
    }
}
