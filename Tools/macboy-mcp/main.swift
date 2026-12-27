import Foundation
import BoyAgent
import BoyKit

let help = """
macboy-mcp: MacBoy for AI agents (MCP) and editors (DAP), over standard input and output.

  macboy-mcp --attach        Drive the console in the MacBoy window (the app must be open)
  macboy-mcp                 Drive a console of its own, without a window
  macboy-mcp --dap           Be a debug adapter, for VS Code and other editors
  macboy-mcp --dap --attach  …debugging in the MacBoy window

For a console of its own:
  --model MODEL              auto, dmg, pocket, super or color: auto’s whichever suits the cartridge
  --boot FILE                Use a real one’s boot ROM, copied from it, and not MacBoy’s. Repeatable, for different models
  --printer                  Have a printer on the end of the cable
"""

var arguments = Array(CommandLine.arguments.dropFirst())
func fail(_ s: String) -> Never { FileHandle.standardError.write(Data((s + "\n").utf8)); exit(1) }

var setup = Boy.Setup(), own = false
func value(_ option: String) -> String? {
    guard let i = arguments.firstIndex(of: option) else { return nil }
    guard arguments.indices.contains(i + 1) else { fail("\(option) needs something after it.") }
    own = true
    defer { arguments.removeSubrange(i...i + 1) }
    return arguments[i + 1]
}
if let m = value("--model") {
    guard OpenOptions.models.contains(m) else { fail("There’s no “\(m)” model: they’re \(OpenOptions.models.joined(separator: ", ")).") }
    setup.model = m
}
while let f = value("--boot") {
    guard (try? Boy.command("boot", ["path": f]) as? JSON)?["valid"] as? Bool == true else { fail("“\(f)” isn’t a Game Boy’s boot ROM: they’re 256 bytes, or 2304 for a Color’s.") }
    setup.boots.append(f)
}
if let i = arguments.firstIndex(of: "--printer") { arguments.remove(at: i); (setup.printer, own) = (true, true) }
if own, arguments.contains("--attach") { fail("The console in the window is as MacBoy’s settings say: --model, --boot and --printer are for one of its own.") }

if arguments.contains("--help") || arguments.contains("-h") {
    print(help)
} else if let odd = arguments.first(where: { !["--attach", "--dap"].contains($0) }) {
    fail("There’s no “\(odd)” option.\n\n\(help)")
} else if arguments.contains("--attach"), arguments.contains("--dap") {
    do { try DAPRelay.run() } catch { fail(error.localizedDescription) }
} else if arguments.contains("--attach") {
    MCPServer(tools: AppConnection(), instructions: agentInstructions).run()
} else if arguments.contains("--dap") {
    DAPServer(machine: HeadlessMachine(setup)).run()
} else {
    MCPServer(tools: BoyTools(machine: HeadlessMachine(setup)), instructions: agentInstructions).run()
}
