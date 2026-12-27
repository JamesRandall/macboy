# MacBoy: Game Boy debugger

Debug Game Boy and Game Boy Color programs from VS Code, running in [MacBoy](../../README.md)'s window.

Press F5 in some SM83 source, or with a configuration like this in `launch.json`:

```json
{ "type": "macboy", "request": "launch", "name": "Run", "program": "${workspaceFolder}/main.asm" }
```

MacBoy assembles `.asm` files itself, written as for RGBDS. If you build with something else, make `program` the ROM and `symbols` its `.sym`, as `rgblink -n` makes (or a `.noi` from GBDK); one beside the ROM with the same name is found by itself. Those have names but no lines, so you’ll be stepping through the disassembly. `"model"` says which console: `dmg`, `pocket`, `super` or `color`. `"request": "attach"` joins whatever's running in the window.

There are breakpoints on lines, functions, instructions and data, with conditions, counts and log messages; stepping back and running backwards, over the last minute; registers (which you can change), memory and disassembly.

To install it from here: `npx @vscode/vsce package` in this folder, then *Install from VSIX…* in VS Code.
