# MacBoy

A Game Boy and Game Boy Color emulator for the Mac and Linux: a Rust core with a native app for each (SwiftUI and Metal, or GTK 4 and libadwaita), a Game Library, a debugger that steps backwards, and an MCP server for AI agents.

![The welcome screen](docs/welcome.jpg)

It comes with three small programs of its own, so there's something to run. It doesn't come with games: use cartridges you own.

MacBoy is a sibling of the [Acorn Playground](https://acornplayground.org) emulators, and is built the way they are:

- **[MacBeeb](https://github.com/acorn-playground/macbeeb)**: the BBC Micro
- **[MacElk](https://github.com/acorn-playground/macelk)**: the Acorn Electron
- **[MacArch](https://github.com/acorn-playground/macarch)**: the Acorn Archimedes

You can try all three in your browser at [acornplayground.org](https://acornplayground.org).

## Build and run

You need macOS 26, Xcode 26 and Rust (`rustup`, with the `aarch64-apple-darwin` target, and `x86_64-apple-darwin` for universal builds).

```sh
scripts/build-app.sh && open build/MacBoy.app
DEV=1 scripts/build-app.sh      # while working on it: quicker
```

`scripts/release.sh` makes a signed and notarised release.

### On Linux

MacBoy is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh           # what it builds against
scripts/install-linux.sh        # builds it, and installs it in ~/.local
```

Shortcuts use Ctrl where this page has ⌘. [docs/linux.md](docs/linux.md) has the rest.

## The app

![Kite, one of the programs that come with it](docs/console.jpg)

- **Welcome screen**, with ways into the console, the library and the debugger. Choose what opens first at its foot.
- **Consoles**: Game Boy, Pocket, Super Game Boy (with borders, colours and a second player) and Game Boy Color. MacBoy picks whichever suits the cartridge, or you can.
- **Cartridges**: `.gb`, `.gbc` and `.sgb` files, zipped or not. With no chip, or MBC1 (and its multicarts), MBC2, MBC3 with its clock, MBC5 with its motor, MBC7 with its tilt sensor, HuC1, HuC3, or the Camera's. **Source**: `.asm` files, written as for RGBDS, are assembled and run. Open one, drop it on the window, or double-click it in the Finder.
- **Game Library** (⌘L): drag in ROMs or whole folders. They stay where they are. Covers are yours to choose. The Classics shelf is a Top 25 that lights up as you add your own.
- **States**: Quick Save ⌘S, Quick Load ⌥⌘S, four slots, or files. Games continue where you left them.
- **Saved games**: kept as `.sav` files, with the clock's time at the end if there is one, as other emulators do. You can copy them in and out.
- **Rewind** (⌘Z, or ⌥⌘Z for the timeline) over the last minute.
- **Controllers**: anything that works with your Mac, and the second is the second player's on a Super Game Boy. Or the keyboard: change the keys in Settings.
- Sharp, smooth or LCD display, in the first console's green, the Pocket's grey or plain greys; a Color's own softer colours; and a dozen sets of colours for grey games on a Color. Screenshots, movies, full speed.
- **A printer** on the cable, if you plug it in, whose paper you can keep; and pictures to hold up to the Camera.

![Pollen: a small game about a bee](docs/pollen.jpg)

### The boot ROM

Every console starts with a little program of Nintendo's, which can't be included here. MacBoy has its own, written from scratch (`resources/boot/Boot.asm`), with its own colours for grey games on a Color. If you've copied the boot ROM from a console of yours, add it in Settings ▸ Console (or give `macboy-cli` and `macboy-mcp` `--boot FILE`), and it's used in its place.

The logo that a real console looks for isn't in here either. So programs that MacBoy assembles don't have it, and won't start on a real console, or with its boot ROM, until something like `rgbfix` puts it in.

## The debugger (⌘D)

![The debugger, stopped at the end of a picture](docs/debugger.png)

Disassembly, with your source lines; an editor for every kind of memory and every bank; registers, what the processor sees where, the call stack and the hardware. Breakpoints on code, reads, writes, interrupts, crashes and lines of the picture, with conditions, counts, and messages instead of stopping. Step over F6, into F7, out F8, a frame F9, **back ⇧F7**, and run backwards to a breakpoint ⇧F5. Trace, profile, and change instructions as it runs.

**Video Memory** (⇧⌘D) shows the maps, tiles, sprites and colours. **Hardware** shows each register written on the way down the picture, the four sound channels (click one to silence it), copying and the timers.

Expressions work wherever an address does: `hl + 1`, `w[$C010]`, `Main`; and `03:4120` is an address with its bank. Symbols come from the assembler, from RGBDS's `.sym` files (one beside a ROM is found by itself) or GBDK's `.noi`.

**VS Code**: `Tools/vscode` is an extension that debugs in the app's window. Any editor with DAP can use `macboy-mcp --dap --attach`.

## AI agents (MCP)

MCP ▸ Connect an AI Agent… has the command for Claude Code or Codex. With `--attach` agents use the console in the window as you watch, and the Activity Log shows what they did; without it, `macboy-mcp` has a hidden one of its own. There are tools to play, look, search memory, set breakpoints, step, patch, trace and profile.

## Layout

| | |
|---|---|
| `core/` | The console, in Rust: the SM83, the picture, copying and timers, sound, cartridges and their chips, the Super Game Boy, the printer; rewind, debugger, assembler, symbols. `session.rs` puts them behind named commands |
| `ffi/` | The C interface Swift uses |
| `cli/` | `macboy-cli`: runs, inspects and measures without a window |
| `resources/programs/` | Hello, Kite and Pollen, in SM83 source |
| `resources/boot/` | The boot ROM |
| `Apps/BoyKit` | Swift over the C interface |
| `Apps/MacBoy` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/BoyAgent`, `Tools/macboy-mcp` | MCP and DAP |

The core is deterministic: the same input gives the same machine to the cycle, which is what makes rewind and stepping backwards work.

## Tests

```sh
cargo test --profile quick                    # the core
swift test                                    # the agent tools (after scripts/build-core.sh)
Tests/scripts/agents.py mcp build/MacBoy.app/Contents/MacOS/macboy-mcp resources/programs/Pollen.asm
Tests/scripts/agents.py dap build/MacBoy.app/Contents/MacOS/macboy-mcp resources/programs/Pollen.asm
MACBOY_SELFTEST=FOLDER build/MacBoy.app/Contents/MacOS/MacBoy
scripts/build-wasm.sh && node Tests/scripts/wasm.mjs WEBSITE
```

The app's own goes through its windows, and leaves pictures and `results.txt` in the folder. It keeps its settings and files apart from yours, and needs the screen unlocked: macOS doesn’t draw windows otherwise. The last runs the included programs in the core built for browsers, with the player from the website whose folder it's given.

The core's own tests cover stepping and going back, states, breakpoints, each cartridge chip, clocks, the printer, the Super Game Boy, and a boot ROM of the user's own. Two more need files that aren't included: `MACBOY_SM83_TESTS` says where SingleStepTests' are, and `MACBOY_TEST_ROMS` where [game-boy-test-roms](https://github.com/c-sp/game-boy-test-roms) is unpacked. Without them, those two pass having done nothing.

How it does on public tests:

| | |
|---|---|
| [SingleStepTests, sm83](https://github.com/SingleStepTests/sm83) | 500,000 of 500,000 |
| [mooneye-test-suite](https://github.com/Gekkio/mooneye-test-suite) | 190 of 190 |
| …and [wilbertpol's](https://github.com/wilbertpol/mooneye-gb) | 186 of 192 |
| [dmg-acid2](https://github.com/mattcurrie/dmg-acid2), [cgb-acid2](https://github.com/mattcurrie/cgb-acid2) and their relations | 4 of 4 |
| Blargg's | 14 of 16: the two that aren't are the pictures of all of `oam_bug` at once |
| [SameSuite](https://github.com/LIJI32/SameSuite) | 66 of 71 |
| [Gambatte's](https://github.com/pokemon-speedrunning/gambatte-core) | 4,686 of 5,225 |
| [GBMicrotest](https://github.com/aappleby/GBMicrotest) | 479 of 513 |
| [AGE's](https://github.com/c-sp/age-test-roms) | 30 of 39 |
| [Mealybug Tearoom](https://github.com/mattcurrie/mealybug-tearoom-tests) | 35 of 53 |
| Other people's pictures | 10 of 13 |

## What it doesn't do yet

- Two consoles on a cable, or by infra-red: no trading, and no games for two except on a Super Game Boy.
- Cartridges with an MMM01, MBC6 or TAMA5. There are only a few of them.
- The last few dots of timing: registers changed in the middle of a line don't always take at quite the right one, which is most of what's missing from the tests above.
- The Super Game Boy's own sounds, and programs that games send to the console it sits in.

## Thanks

To Lior Halphon and SameBoy's contributors: the picture, the sound, the bug in sprite memory and the timing at the start follow [SameBoy](https://github.com/LIJI32/SameBoy)'s source, reworked in Rust, under the Expat licence. To the authors of the tests above, and of [Pan Docs](https://gbdev.io/pandocs/). Licences are in `Licences/`.

MacBoy is free under the GPL, version 3 or later. Game Boy and Game Boy Color are trademarks of Nintendo, which has nothing to do with this.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.

The parts that follow SameBoy's source remain subject to its licence too: see [Licences](Licences).
