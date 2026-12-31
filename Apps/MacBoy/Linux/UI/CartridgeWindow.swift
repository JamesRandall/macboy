import BoyKit
import CGtk
import Foundation

/// What's in the slot: what the cartridge says about itself, and what it's kept.
@MainActor
enum CartridgeWindow {
    private static var m: Machine { .shared }

    static func make() -> Window {
        let bin = Bin()
        let bar = HeaderBar().end(Button(icon: "folder-symbolic") { Platform.open(Machine.savesFolder) }.tooltip("Show every game’s saves"))
        let w = toolWindow("Cartridge", 560, 680, header: bar, bin.expand())
        w.track {
            w.title = m.isOn ? m.title : "Cartridge"
            bin.child = m.cartridge.map(page) ?? StatusPage(icon: "applications-games-symbolic", title: "No cartridge", description: "Put one in, and this is where to see what’s inside it.")
        }
        return w
    }

    private static func fact(_ n: String, _ v: String) -> ActionRow { ActionRow(n, subtitle: v).property().subtitleSelectable() }

    private static func page(_ c: Machine.Cartridge) -> Widget {
        let j = c.json, ram = j["ram"] as? Int ?? 0, keeps = j["battery"] as? Bool == true, ok = j["checksumOK"] as? Bool ?? false
        return PreferencesPage {
            PreferencesGroup(title: "Cartridge") {
                fact("Calls itself", words(j["title"]))
                if let r = j["region"] as? String, !r.isEmpty { fact("Sold in", r) }
                if !words(j["code"]).isEmpty { fact("Code", words(j["code"])) }
                if !words(j["maker"]).isEmpty { fact("Maker’s code", words(j["maker"])) }
                fact("Version", "1.\(j["version"] as? Int ?? 0)")
                fact("File", c.url.lastPathComponent).suffix(Button(icon: "folder-open-symbolic") { Platform.reveal(c.url) }.style("flat").align(vertical: GTK_ALIGN_CENTER).tooltip("Show in Files"))
            }
            PreferencesGroup(title: "Inside") {
                fact("Made for", made(j))
                fact("ROM", size(j["size"] as? Int ?? 0) + (j["whole"] as? Bool == false ? ", and some of it’s missing" : ""))
                fact("Chip", words(j["chip"]))
                fact("Memory", ram == 0 ? "None" : size(ram) + (keeps ? ", kept by a battery" : ", forgotten when it’s off"))
                if !extras(j).isEmpty { fact("And", extras(j)) }
                fact("Clock", j["clock"] as? Bool == true ? "Yes, set by your computer’s" : "None")
                fact("Header’s checksum", String(format: "$%02X", j["checksum"] as? Int ?? 0) + (ok ? ", and it adds up" : ", which doesn’t add up. A real console would mind; \(App.name) doesn’t"))
            }
            if keeps {
                PreferencesGroup(title: "Saved Games", description: "Written as the game does it, and put back when it’s next played. The files are .sav, as other emulators use.") {
                    fact("Kept in", m.ramURL(c.url).lastPathComponent)
                    ButtonRow("Save a Copy…") { m.exportRAM() }
                    ButtonRow("Load…") { m.importRAM() }
                    ButtonRow("Clear…") {
                        Ask.confirm("Clear what this cartridge has saved?", "Every saved game in it is lost, and it’s switched off and on. This can’t be undone.", "_Clear") { m.clearRAM() }
                    }.style("destructive-action")
                }
            } else { PreferencesGroup(title: "Saved Games", description: "This one hasn’t anywhere to save.") }
        }
    }
    private static func made(_ j: JSON) -> String {
        let all = ["no": "The grey ones", "yes": "All of them, with colours on a Color", "only": "Only a Color"][j["colour"] as? String ?? ""] ?? ""
        return j["super"] as? Bool == true ? all + "; and more on a Super Game Boy" : all
    }
    private static func extras(_ j: JSON) -> String {
        [("rumble", "a motor"), ("tilt", "something to tell which way it’s leaning"), ("camera", "a camera")].filter { j[$0.0] as? Bool == true }.map(\.1).joined(separator: ", ")
    }
    private static func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    static func size(_ n: Int) -> String { n >= 1 << 20 ? "\((Double(n) / Double(1 << 20)).formatted(.number.precision(.fractionLength(0...1)))) MB" : n >= 1024 ? "\(n / 1024) KB" : "\(n) bytes" }
}

/// The strip that's come out of the printer.
@MainActor
enum PrinterWindow {
    private static var m: Machine { .shared }
    static func make() -> Window {
        let paper = DotView(), stack = Stack()
        var shown: CGImage?
        let none = StatusPage(icon: "printer-symbolic", title: "")
        let plug = Button("Plug One In") { AppSettings.shared.printer = true; m.consoleChanged() }.style("pill", "suggested-action").align(horizontal: GTK_ALIGN_CENTER)
        adw_status_page_set_child(cast(none.widget), plug.widget)
        none.track {
            let on = AppSettings.shared.printer
            none.title = on ? "Nothing printed yet" : "There’s no printer"
            none.detail = on ? "When a game prints something, this is where it comes out." : "Plug one into the cable, for the games that can print. The game starts again."
            plug.isVisible = !on
        }
        paper.zoom = 2
        stack.add(none, name: "none")
        stack.add(ScrolledWindow(Box(.vertical) { paper.area }.style("paper", "card").align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_START).margin(24)), name: "paper")
        let save = Button(icon: "document-save-symbolic") {
            guard let p = shown else { return }
            Platform.save(as: "\(m.title) Print.png") { u in do { try CGImage.enlarged(p, by: 4)?.png?.write(to: u) } catch { Ask.tell("Printer", error.localizedDescription) } }
        }.tooltip("Keep it, as a picture")
        func show(_ i: CGImage?) {
            shown = i
            paper.show(i)
            stack.visible = i == nil ? "none" : "paper"
        }
        let tear = Button(icon: "edit-cut-symbolic") { m.tearOff(); show(nil) }.tooltip("Tear it off, and throw it away")
        let w = toolWindow("Printer", 440, 560, header: HeaderBar().start(save).start(tear), stack.expand())
        poll(stack, { 500 }, { { $0.picture(of: "paper").flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height) } } }) { (i: CGImage?) in
            show(AppSettings.shared.printer ? i : nil)
            save.isEnabled = shown != nil
            tear.isEnabled = shown != nil
        }
        stack.track { if !m.isOn { show(nil) } }
        return w
    }
}
