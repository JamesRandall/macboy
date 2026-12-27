import GameController
import BoyKit
import SwiftUI
import UniformTypeIdentifiers

struct SettingsView: View {
    var body: some View {
        TabView {
            Tab("General", systemImage: "gearshape") { GeneralSettings() }
            Tab("Console", systemImage: "powerplug") { ConsoleSettings() }
            Tab("Picture & Sound", systemImage: "display") { PictureSettings() }
            Tab("Controllers", systemImage: "gamecontroller") { ControllerSettings() }
        }
        .frame(width: 580)
    }
}

private struct GeneralSettings: View {
    @State private var s = AppSettings.shared
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    var body: some View {
        Form {
            Picker("When MacBoy opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }
            Section("Running") {
                Toggle(isOn: $s.rewindEnabled) { Text("Rewind"); Text("Keeps the last minute, to go back to and for the debugger’s backwards steps.") }.onChange(of: s.rewindEnabled) { Machine.shared.optionsChanged() }
                Toggle("Pause when MacBoy’s in the background", isOn: $s.pauseInBackground)
            }
            Section("AI Agents") {
                Toggle(isOn: $s.servesAgents) { Text("Let agents attach"); Text("Programs on this Mac, run by you, can work the console with MCP. Changes when MacBoy next opens.") }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

private struct PictureSettings: View {
    @State private var s = AppSettings.shared
    var body: some View {
        Form {
            Section("Picture") {
                Picker("Style", selection: $s.displayStyle) { ForEach(DisplayStyle.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented)
                Picker("The four greys", selection: $s.greys) { ForEach(Greys.allCases) { g in Label { Text(g.name) } icon: { Swatches(g.shades) }.tag(g) } }.onChange(of: s.greys) { Machine.shared.optionsChanged() }
                Toggle(isOn: $s.screenColours) { Text("A Color’s colours as its own screen had them"); Text("They ran into one another, so games were often drawn too bright to make up for it.") }
            }
            Section("Sound") {
                Slider(value: $s.volume, in: 0...1) { Text("Volume") } minimumValueLabel: { Image(systemName: "speaker") } maximumValueLabel: { Image(systemName: "speaker.wave.3") }
                    .onChange(of: s.volume) { Machine.shared.applyVolume() }
                Toggle("Mute", isOn: $s.muted).onChange(of: s.muted) { Machine.shared.applyVolume() }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

private struct ControllerSettings: View {
    @State private var s = AppSettings.shared
    @State private var waiting: KeyAction?
    @State private var monitor: Any?
    @State private var connected: [String] = []
    private let columns = [GridItem(.flexible(), spacing: 20), GridItem(.flexible())]

    var body: some View {
        Form {
            Section {
                LabeledContent("Connected", value: connected.isEmpty ? "None: use the keyboard" : connected.joined(separator: ", "))
            } header: { Text("Controllers") } footer: { Text("Any controller that works with your Mac works here. The two buttons nearest the bottom are B and A, and so are the two above them. The right stick leans the console, for the few cartridges that can tell. A second controller’s the second player’s, on a Super Game Boy.").foregroundStyle(.secondary) }
            Section {
                grid(KeyAction.first)
            } header: { HStack { Text("Keyboard"); Spacer(); Button("Restore Defaults") { s.keyMap = KeyAction.standard } } } footer: { Text("Delete clears a key.").foregroundStyle(.secondary) }
            Section("Leaning, for Cartridges That Can Tell") { grid(KeyAction.leaning) }
            Section("Second Player, on a Super Game Boy") { grid(KeyAction.second) }
        }
        .formStyle(.grouped).frame(height: 520)
        .onAppear { list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidConnect)) { _ in list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidDisconnect)) { _ in list() }
        .onDisappear { stop() }
    }
    private func grid(_ all: [KeyAction]) -> some View {
        LazyVGrid(columns: columns, spacing: 6) {
            ForEach(all) { a in
                HStack {
                    Text(a.name)
                    Spacer()
                    Button(waiting == a ? "Press a key…" : keys(a)) { wait(a) }.frame(minWidth: 90).foregroundStyle(waiting == a ? Color.accentColor : .primary)
                }.font(.callout)
            }
        }
    }
    private func list() { connected = GCController.controllers().map { $0.vendorName ?? "Controller" } }
    private func keys(_ a: KeyAction) -> String {
        let k = s.keyMap.filter { $0.value == a }.keys.sorted().map(KeyAction.keyName)
        return k.isEmpty ? "—" : k.joined(separator: ", ")
    }
    private func wait(_ a: KeyAction) {
        stop()
        waiting = a
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { e in
            if e.type == .flagsChanged, e.modifierFlags.isDisjoint(with: [.shift, .control, .option]) { return e }
            var m = s.keyMap.filter { $0.value != a }
            if e.keyCode != 51 { m[e.keyCode] = a }
            if e.keyCode != 53 { s.keyMap = m }
            stop()
            return nil
        }
    }
    private func stop() { if let monitor { NSEvent.removeMonitor(monitor) }; monitor = nil; waiting = nil }
}

/// A few colours, side by side.
struct Swatches: View {
    let colours: [Int]
    init(_ c: [Int]) { colours = c }
    var body: some View {
        // (A picture, as menus leave out anything that isn't one.)
        Image(nsImage: NSImage(size: NSSize(width: 14 * colours.count, height: 14), flipped: false) { r in
            for (i, c) in colours.enumerated() {
                NSColor(srgbRed: Double(c >> 16 & 255) / 255, green: Double(c >> 8 & 255) / 255, blue: Double(c & 255) / 255, alpha: 1).setFill()
                NSRect(x: Double(i) * 14, y: 0, width: 14, height: 14).fill()
            }
            return true
        })
    }
}

private struct ConsoleSettings: View {
    @State private var s = AppSettings.shared
    var body: some View {
        Form {
            Section {
                Picker("Console", selection: $s.model) { ForEach(AppSettings.models, id: \.0) { Text($0.1).tag($0.0) } }.onChange(of: s.model) { Machine.shared.consoleChanged() }
                SchemePicker()
                Toggle(isOn: $s.border) { Text("Super Game Boy borders"); Text("The picture round the outside, for games that have one.") }.onChange(of: s.border) { Machine.shared.optionsChanged() }
            } footer: { Text("Changing the console starts the game again.").foregroundStyle(.secondary) }
            Section("On the Cable") {
                Toggle(isOn: $s.printer) { Text("A printer"); Text("What’s printed is in Console ▸ Printer. A few games are happier without one.") }.onChange(of: s.printer) { Machine.shared.consoleChanged() }
            }
            Section("When It’s Switched On") {
                Toggle(isOn: $s.showsOpening) { Text("See the console start"); Text("Otherwise it’s straight into the game.") }
                LabeledContent("Boot ROMs") { Button("Choose…") { Windows.open(.boot) } }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

/// The colours a grey game has on a Color.
struct SchemePicker: View {
    @State private var s = AppSettings.shared
    var body: some View {
        Picker("Grey games on a Color", selection: $s.scheme) {
            Text("By the game’s name").tag("")
            Divider()
            ForEach(AppSettings.schemes, id: \.name) { c in Label { Text(c.name) } icon: { Swatches(c.colours) }.tag(c.name) }
        }.onChange(of: s.scheme) { if Machine.shared.model == "color", Machine.shared.cartridge?.json["colour"] as? String == "no" { Machine.shared.consoleChanged() } }
    }
}

/// Boot ROMs copied from the user's own consoles.
struct BootView: View {
    @State private var s = AppSettings.shared
    @State private var list: [AppSettings.BootROM] = []
    @State private var error: String?
    var body: some View {
        Form {
            Section {
                LabeledContent { Text("Always here").foregroundStyle(.secondary) } label: { Text("MacBoy’s own"); Text("Written for MacBoy, for every sort of console") }
                ForEach(list) { b in
                    LabeledContent {
                        Button("Remove", role: .destructive) { try? FileManager.default.trashItem(at: b.url, resultingItemURL: nil); refresh() }
                    } label: { Text(b.name); Text(b.id) }
                }
                Button("Add a Boot ROM…") { choose() }
                if let error { Text(error).foregroundStyle(.red) }
            } header: { Text("Boot ROMs") } footer: {
                Text("The little program inside a console, that runs when it’s switched on. Nintendo’s can’t be included, but if you have a console you can copy its boot ROM to a file and add it here: it’s used for that sort of console, in place of MacBoy’s.").foregroundStyle(.secondary)
            }
            Section { Toggle(isOn: $s.showsOpening) { Text("See the console start"); Text("With a console’s own, a program without the logo it looks for won’t get past it.") } }
        }
        .formStyle(.grouped).frame(width: 540).fixedSize(horizontal: false, vertical: true)
        .onAppear { list = s.bootROMs }
        .dropDestination(for: URL.self) { u, _ in u.forEach(add); return true }
    }
    private func refresh() { list = s.bootROMs; Machine.shared.consoleChanged() }
    private func choose() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.message = "Choose a console’s boot ROM: 256 bytes, or 2,304 for a Game Boy Color’s"
        if p.runModal() == .OK { p.urls.forEach(add) }
    }
    private func add(_ u: URL) {
        do { try s.addBootROM(u); error = nil; refresh() } catch { self.error = error.localizedDescription }
    }
}
