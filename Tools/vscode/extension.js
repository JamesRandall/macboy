// Connects VS Code's debugger to MacBoy: macboy-mcp, inside the app,
// is the debug adapter. With --attach it opens the app, and debugs the console
// in its window.

const vscode = require("vscode");
const { execFile } = require("child_process");
const fs = require("fs");
const path = require("path");

const bundleID = "com.accidentalfish.macboy";

function findServer() {
  const set = vscode.workspace.getConfiguration("macboy").get("server");
  if (set) return Promise.resolve(set);
  if (process.platform === "linux") {
    const places = [path.join(process.env.HOME || "", ".local/bin"), ...(process.env.PATH || "").split(path.delimiter), "/usr/bin"];
    const found = places.map((p) => path.join(p, "macboy-mcp")).find((p) => fs.existsSync(p));
    return found ? Promise.resolve(found) : Promise.reject(new Error("MacBoy isn't installed. Install it, or set the server setting to where macboy-mcp is."));
  }
  return new Promise((resolve, reject) => {
    execFile("mdfind", [`kMDItemCFBundleIdentifier == "${bundleID}"`], (error, out) => {
      const apps = ["/Applications/MacBoy.app", ...(out || "").split("\n").filter(Boolean)];
      const found = apps.map((a) => path.join(a, "Contents/MacOS/macboy-mcp")).find((p) => fs.existsSync(p));
      if (found) resolve(found);
      else reject(new Error("MacBoy isn't installed. Put it in Applications, or set macboy.server to where macboy-mcp is."));
    });
  });
}

function activate(context) {
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory("macboy", {
      async createDebugAdapterDescriptor(session) {
        const hidden = session.configuration.request === "launch" && session.configuration.window === false;
        return new vscode.DebugAdapterExecutable(await findServer(), hidden ? ["--dap"] : ["--dap", "--attach"]);
      },
    }),
    vscode.debug.registerDebugConfigurationProvider("macboy", {
      resolveDebugConfiguration(folder, config) {
        // F5 with no launch.json, on SM83 source.
        const file = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document.fileName;
        if (!config.type && !config.request && file && /\.(asm|sm83|z80)$/i.test(file)) {
          return { type: "macboy", request: "launch", name: "Run on MacBoy", program: file };
        }
        return config;
      },
    })
  );
}

module.exports = { activate, deactivate() {} };
