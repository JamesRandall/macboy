import BoyKit
import SwiftUI

/// What's in the slot: what the cartridge says about itself, and what it's kept.
struct CartridgeWindow: View {
    @State private var machine = Machine.shared
    @State private var clearing = false

    var body: some View {
        Group {
            if let c = machine.cartridge {
                let j = c.json, ram = j["ram"] as? Int ?? 0, keeps = j["battery"] as? Bool == true
                Form {
                    Section("Cartridge") {
                        LabeledContent("Calls itself", value: words(j["title"]))
                        if let r = j["region"] as? String, !r.isEmpty { LabeledContent("Sold in", value: r) }
                        if !words(j["code"]).isEmpty { LabeledContent("Code", value: words(j["code"])) }
                        if !words(j["maker"]).isEmpty { LabeledContent("Maker’s code", value: words(j["maker"])) }
                        LabeledContent("Version", value: "1.\(j["version"] as? Int ?? 0)")
                        LabeledContent("File") { Button(c.url.lastPathComponent) { NSWorkspace.shared.activateFileViewerSelecting([c.url]) }.buttonStyle(.link).help("Show in Finder") }
                    }
                    Section("Inside") {
                        LabeledContent("Made for", value: made(j))
                        LabeledContent("ROM", value: size(j["size"] as? Int ?? 0) + (j["whole"] as? Bool == false ? ", and some of it’s missing" : ""))
                        LabeledContent("Chip", value: words(j["chip"]))
                        LabeledContent("Memory", value: ram == 0 ? "None" : size(ram) + (keeps ? ", kept by a battery" : ", forgotten when it’s off"))
                        if !extras(j).isEmpty { LabeledContent("And", value: extras(j)) }
                        LabeledContent("Clock", value: j["clock"] as? Bool == true ? "Yes, set by your Mac’s" : "None")
                        LabeledContent("Header’s checksum") {
                            let ok = j["checksumOK"] as? Bool ?? false
                            Label(String(format: "$%02X", j["checksum"] as? Int ?? 0), systemImage: ok ? "checkmark.circle.fill" : "questionmark.circle").foregroundStyle(ok ? Color.green : .secondary)
                                .help(ok ? "The header adds up" : "It doesn’t add up, which a real console would mind. MacBoy doesn’t")
                        }
                    }
                    Section {
                        if !keeps {
                            Text("This one hasn’t anywhere to save.").foregroundStyle(.secondary)
                        } else {
                            LabeledContent("Kept in", value: machine.ramURL(c.url).lastPathComponent)
                            HStack {
                                Button("Save a Copy…") { machine.exportRAM() }
                                Button("Load…") { machine.importRAM() }
                                Spacer()
                                Button("Clear…", role: .destructive) { clearing = true }
                            }
                        }
                    } header: { Text("Saved Games") } footer: {
                        if keeps { Text("Written as the game does it, and put back when it’s next played. The files are .sav, as other emulators use.").foregroundStyle(.secondary) }
                    }
                }.formStyle(.grouped)
            } else {
                ContentUnavailableView("No cartridge", systemImage: "gamecontroller", description: Text("Put one in, and this is where to see what’s inside it."))
            }
        }
        .frame(minWidth: 460, minHeight: 420)
        .navigationTitle(machine.isOn ? machine.title : "Cartridge")
        .toolbar { Button { NSWorkspace.shared.open(Machine.savesFolder) } label: { Label("Saves Folder", systemImage: "folder") }.help("Show every game’s saves in the Finder") }
        .confirmationDialog("Clear what this cartridge has saved?", isPresented: $clearing) { Button("Clear", role: .destructive) { machine.clearRAM() } } message: { Text("Every saved game in it is lost, and it’s switched off and on. This can’t be undone.") }
    }
    private func made(_ j: JSON) -> String {
        let all = ["no": "The grey ones", "yes": "All of them, with colours on a Color", "only": "Only a Color"][j["colour"] as? String ?? ""] ?? ""
        return j["super"] as? Bool == true ? all + "; and more on a Super Game Boy" : all
    }
    private func extras(_ j: JSON) -> String {
        [("rumble", "a motor"), ("tilt", "something to tell which way it’s leaning"), ("camera", "a camera")].filter { j[$0.0] as? Bool == true }.map(\.1).joined(separator: ", ")
    }
    private func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    private func size(_ n: Int) -> String { Int64(n).formatted(.byteCount(style: .memory)) }
}

/// The strip that's come out of the printer.
struct PrinterWindow: View {
    @State private var machine = Machine.shared
    @State private var paper: CGImage?
    var body: some View {
        Group {
            if let paper {
                ScrollView {
                    Image(decorative: paper, scale: 1).resizable().interpolation(.none).aspectRatio(contentMode: .fit).frame(width: 320)
                        .padding(.horizontal, 26).padding(.vertical, 18)
                        .background(Color(red: 0.98, green: 0.97, blue: 0.955)).shadow(radius: 8, y: 3).padding(24)
                }
            } else {
                ContentUnavailableView {
                    Label(AppSettings.shared.printer ? "Nothing printed yet" : "There’s no printer", systemImage: "printer")
                } description: {
                    Text(AppSettings.shared.printer ? "When a game prints something, this is where it comes out." : "Plug one into the cable, for the games that can print. The game starts again.")
                } actions: {
                    if !AppSettings.shared.printer { Button("Plug One In") { AppSettings.shared.printer = true; machine.consoleChanged() } }
                }
            }
        }
        .frame(minWidth: 400, minHeight: 380)
        .toolbar {
            Button { save() } label: { Label("Save…", systemImage: "square.and.arrow.down") }.disabled(paper == nil).help("Keep it, as a picture")
            Button { machine.tearOff(); paper = nil } label: { Label("Tear Off", systemImage: "scissors") }.disabled(paper == nil).help("Tear it off, and throw it away")
        }
        .task {
            while !Task.isCancelled {
                paper = machine.isOn && AppSettings.shared.printer ? machine.printed : nil
                try? await Task.sleep(for: .seconds(0.5))
            }
        }
    }
    private func save() {
        let p = NSSavePanel()
        p.nameFieldStringValue = "\(machine.title) Print.png"
        p.allowedContentTypes = [.png]
        guard p.runModal() == .OK, let u = p.url, let paper else { return }
        do { try CGImage.enlarged(paper, by: 4)?.png?.write(to: u) } catch { machine.error = error.localizedDescription }
    }
}
