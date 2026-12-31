import BoyKit
import CGtk
import Foundation

@MainActor
enum SettingsWindow {
    private static var s: AppSettings { .shared }
    private static var m: Machine { .shared }
    private(set) static var open: Dialog?

    static func show() {
        if open != nil { return }
        let pages = ViewStack().add(general(), name: "general", title: "General", icon: "preferences-system-symbolic").add(console(), name: "console", title: "Console", icon: "applications-games-symbolic")
            .add(picture(), name: "picture", title: "Picture & Sound", icon: "video-display-symbolic").add(controllers(), name: "controllers", title: "Controllers", icon: "input-gaming-symbolic")
        let d = Dialog(title: "Preferences", content: ToolbarView(content: pages).top(HeaderBar(title: pages.switcher(narrow: true))), width: 740, height: 620)
        open = d
        d.onClosed { open = nil }
        d.present(over: Ask.parent)
    }

    /// A switch for a setting, that follows it wherever it's changed.
    static func toggle(_ title: String, _ about: String? = nil, _ path: ReferenceWritableKeyPath<AppSettings, Bool>, _ then: @escaping () -> Void = {}) -> SwitchRow {
        let r = SwitchRow(title, subtitle: about, isOn: s[keyPath: path]) { if s[keyPath: path] != $0 { s[keyPath: path] = $0; then() } }
        r.track { r.isOn = s[keyPath: path] }
        return r
    }
    static func pick<T: Equatable>(_ title: String, _ about: String? = nil, _ all: [(T, String)], _ path: ReferenceWritableKeyPath<AppSettings, T>, _ then: @escaping () -> Void = {}) -> ComboRow {
        let r = ComboRow(title, subtitle: about, items: all.map(\.1), selected: all.firstIndex { $0.0 == s[keyPath: path] } ?? 0) { if s[keyPath: path] != all[$0].0 { s[keyPath: path] = all[$0].0; then() } }
        linux_preferences_combo_row_full_labels(cast(r.widget))
        r.track { r.selected = all.firstIndex { $0.0 == s[keyPath: path] } ?? 0 }
        return r
    }
    static func choose(scheme: String) {
        s.scheme = scheme
        schemeChanged()
    }
    private static func schemeChanged() { if m.model == "color", m.cartridge?.json["colour"] as? String == "no" { m.consoleChanged() } }

    private static func general() -> Widget {
        let all = LaunchScreen.allCases
        return PreferencesPage {
            PreferencesGroup {
                ComboRow("When \(App.name) opens, show", items: all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
                Updates.row()
            }
            PreferencesGroup(title: "Running") {
                toggle("Rewind", "Keeps the last minute, to go back to and for the debugger’s backwards steps.", \.rewindEnabled) { m.optionsChanged() }
                toggle("Pause when \(App.name)’s in the background", nil, \.pauseInBackground)
            }
            PreferencesGroup(title: "AI Agents") {
                toggle("Let agents attach", "Programs on this computer, run by you, can work the console with MCP. Changes when \(App.name) next opens.", \.servesAgents)
            }
        }
    }

    private static func console() -> Widget {
        PreferencesPage {
            PreferencesGroup(description: "Changing the console starts the game again.") {
                pick("Console", nil, AppSettings.models.map { ($0.0, $0.1) }, \.model) { m.consoleChanged() }
                pick("Grey games on a Color", nil, [("", "By the game’s name")] + AppSettings.schemes.map { ($0.name, $0.name) }, \.scheme) { schemeChanged() }
                toggle("Super Game Boy borders", "The picture round the outside, for games that have one.", \.border) { m.optionsChanged() }
            }
            PreferencesGroup(title: "On the Cable") {
                toggle("A printer", "What’s printed is in Console ▸ Printer. A few games are happier without one.", \.printer) { m.consoleChanged() }
            }
            PreferencesGroup(title: "When It’s Switched On") {
                toggle("See the console start", "Otherwise it’s straight into the game.", \.showsOpening)
                ActionRow("Boot ROMs").suffix(Button("Choose…") { open?.close(); Windows.open(.boot) }.align(vertical: GTK_ALIGN_CENTER))
            }
        }
    }

    private static func picture() -> Widget {
        let volume = Scale(value: s.volume, range: 0...1, step: 0.05) { s.volume = $0; m.applyVolume() }.drawValue(false).size(width: 240).accessibleLabel("Volume")
        return PreferencesPage {
            PreferencesGroup(title: "Picture") {
                pick("Style", nil, DisplayStyle.allCases.map { ($0, $0.name) }, \.displayStyle)
                pick("The four greys", nil, Greys.allCases.map { ($0, $0.name) }, \.greys) { m.optionsChanged() }.withSwatches { s.greys.shades }
                toggle("A Color’s colours as its own screen had them", "They ran into one another, so games were often drawn too bright to make up for it.", \.screenColours)
            }
            PreferencesGroup(title: "Sound") {
                ActionRow("Volume").suffix(volume)
                toggle("Mute", nil, \.muted) { m.applyVolume() }
            }
        }
    }

    private static func controllers() -> Widget {
        let connected = ActionRow("Connected")
        connected.track { let n = InputCenter.shared.names; connected.subtitle = n.isEmpty ? "None: use the keyboard" : n.joined(separator: ", ") }
        return PreferencesPage {
            PreferencesGroup(title: "Controllers", description: "Any controller that works with your computer works here. The two buttons nearest the bottom are B and A, and so are the two above them. The right stick leans the console, for the few cartridges that can tell. A second controller’s the second player’s, on a Super Game Boy.") { connected }
            PreferencesGroup(title: "Keyboard", description: "Click a key to change it. Backspace clears it, and Esc leaves it as it was.") { KeyRows.make(KeyAction.first) }.headerSuffix(Button("Restore Defaults") { s.keyMap = KeyAction.standard }.style("flat"))
            PreferencesGroup(title: "Leaning, for Cartridges That Can Tell") { KeyRows.make(KeyAction.leaning) }
            PreferencesGroup(title: "Second Player, on a Super Game Boy") { KeyRows.make(KeyAction.second) }
        }
    }
}

extension ComboRow {
    /// A few colours, side by side, beside what's chosen.
    @MainActor func withSwatches(_ colours: @escaping () -> [Int]) -> ComboRow {
        let d = DrawingArea(width: 56, height: 14) { c, _, h in
            for (i, v) in colours().enumerated() { c.paint(Paint(v)); c.rectangle(Double(i) * 14, 0, 14, h); c.fill() }
        }.align(vertical: GTK_ALIGN_CENTER)
        d.track { _ = colours(); d.queueDraw() }
        adw_action_row_add_suffix(cast(widget), d.widget)
        return self
    }
}

/// Which keys do what, to change.
@MainActor
enum KeyRows {
    private static var s: AppSettings { .shared }
    static func make(_ all: [KeyAction]) -> [Widget] { all.map(row) }
    private static func row(_ a: KeyAction) -> Widget {
        let b = Button().align(vertical: GTK_ALIGN_CENTER).size(width: 130)
        var waiting = false
        func label() {
            let k = s.keyMap.filter { $0.value == a }.keys.sorted().map(KeyAction.keyName)
            b.label = waiting ? "Press a key…" : k.isEmpty ? "—" : k.joined(separator: ", ")
        }
        b.track { label() }
        b.onClicked { waiting = true; b.grabFocus(); label() }
        let keys = KeyController()
        keys.phase(GTK_PHASE_CAPTURE)
        keys.onPressed { _, code, _ in
            guard waiting, let k = PCKeys.macCode(code) else { return false }
            waiting = false
            var m = s.keyMap.filter { $0.value != a }
            if k != 51 { m[k] = a }
            if k != 53 { s.keyMap = m }
            label()
            return true
        }
        b.add(keys)
        let focus = FocusController()
        focus.onLeave { waiting = false; label() }
        b.add(focus)
        return ActionRow(a.name).suffix(b)
    }
}

/// Boot ROMs copied from the user's own consoles.
@MainActor
enum BootWindow {
    static func make() -> Window {
        let s = AppSettings.shared
        let group = PreferencesGroup(title: "Boot ROMs", description: "The little program inside a console, that runs when it’s switched on. Nintendo’s can’t be included, but if you have a console you can copy its boot ROM to a file and add it here: it’s used for that sort of console, in place of \(App.name)’s.") {
            ActionRow("\(App.name)’s own", subtitle: "Written for \(App.name), for every sort of console").suffix(Label("Always here", style: "dim-label"))
        }
        var rows: [Widget] = []
        func list() {
            rows.forEach(group.remove)
            rows = s.bootROMs.map { b in
                ActionRow(b.name, subtitle: b.id).suffix(Button("Remove") { do { try Platform.trash(b.url); changed() } catch { Ask.tell("Boot ROMs", error.localizedDescription) } }.align(vertical: GTK_ALIGN_CENTER))
            }
            rows.forEach(group.add)
        }
        func changed() { list(); Machine.shared.consoleChanged() }
        func add(_ all: [URL]) { for u in all { do { try s.addBootROM(u); changed() } catch { Ask.tell("Boot ROMs", error.localizedDescription) } } }
        list()
        let page = PreferencesPage {
            group
            PreferencesGroup { ButtonRow("Add a Boot ROM…", icon: "list-add-symbolic") { Platform.chooseSeveral([], "Choose a console’s boot ROM: 256 bytes, or 2,304 for a Game Boy Color’s", add) } }
            PreferencesGroup { SettingsWindow.toggle("See the console start", "With a console’s own, a program without the logo it looks for won’t get past it.", \.showsOpening) }
        }
        page.onDropFiles { u, _, _ in add(u); return true }
        return toolWindow("Boot ROMs", 580, 520, page)
    }
}
