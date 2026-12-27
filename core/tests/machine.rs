//! The whole machine, run from the programs that come with it and from small ones made here.

use boy_core::board::Model;
use boy_core::cart::Cart;
use boy_core::console::buttons;
use boy_core::expr::Nothing;
use boy_core::session::Session;
use boy_core::{asm, place, Console, Setup, Stop};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

const PROGRAMS: [&str; 3] = ["Hello.asm", "Kite.asm", "Pollen.asm"];
fn program(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/programs").join(n).to_string_lossy().into()
}
fn session(n: &str) -> Session {
    Session::new(&json!({"path": program(n)})).unwrap()
}
#[track_caller]
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn frames(s: &mut Session, n: u64) {
    let end = s.console.board.ppu.frame_number + n;
    while s.console.board.ppu.frame_number < end {
        s.run(10_000_000);
    }
}
#[track_caller]
fn value(s: &mut Session, e: &str) -> u64 {
    ask(s, "evaluate", json!({"expression": e}))["value"].as_u64().unwrap()
}
/// Runs until the debugger stops it, and says why.
#[track_caller]
fn until(s: &mut Session) -> Value {
    for _ in 0..600 {
        if s.run(10_000_000) == Stop::Debugger {
            return ask(s, "stop_reason", Value::Null);
        }
    }
    panic!("it never stopped");
}
fn chances(mut seed: u64) -> impl FnMut(usize) -> usize {
    move |n| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    }
}

/// A small program: it begins at `start`, with interrupts off, and stays where it is when it's done.
fn rom(source: &str) -> Vec<u8> {
    let s = format!(" SECTION \"test\", ROM0\nStart: di\n ld sp, $E000\n{source}\ndone: jr done\n");
    asm::assemble(&s, "test.asm", 0, false, &Nothing).unwrap_or_else(|e| panic!("{e}")).rom().unwrap()
}
fn with(rom: &[u8], setup: Setup) -> Console {
    Console::new(Arc::new(Cart::new(rom).unwrap()), setup)
}
fn on(model: Model, source: &str) -> Console {
    with(&rom(source), Setup { model: Some(model), ..Setup::default() })
}
fn go(c: &mut Console, frames: u32) {
    for _ in 0..frames {
        while c.run(u64::MAX) != Stop::Frame {}
    }
    c.settle();
}
fn at(c: &Console, a: u16) -> u8 {
    c.board.peek8(a as u32)
}

// MARK: The programs

#[test]
fn the_same_every_time() {
    for n in PROGRAMS {
        for model in ["auto", "dmg", "super"] {
            if n == "Kite.asm" && model != "auto" {
                continue; // it's only for a Color
            }
            let run = || {
                let mut s = Session::new(&json!({"path": program(n), "model": model})).unwrap();
                for f in 0..240u16 {
                    s.input(if f > 60 { 1 | 0x10 << (f / 20 % 4) } else { 0 });
                    frames(&mut s, 1);
                }
                assert!(!s.console.cpu.locked && s.console.board.apu.output.iter().any(|v| v.abs() > 500), "{n} is heard");
                let p = &s.console.board.frame.pixels;
                assert!(p.iter().any(|v| *v != p[p.len() / 2]), "{n} has a picture");
                (s.console.save_state(), s.console.board.frame.pixels.clone(), std::mem::take(&mut s.console.board.apu.output))
            };
            assert!(run() == run(), "{n}");
        }
    }
}

/// Plays Pollen: to a flower, and back to the hive with what's there.
#[test]
fn a_little_game() {
    let mut s = session("Pollen.asm");
    s.input(buttons(&["start"]).unwrap());
    frames(&mut s, 30);
    s.input(0);
    frames(&mut s, 10);
    let fly = |s: &mut Session, x: i64, y: i64, done: &str| {
        for _ in 0..900 {
            let (a, b) = (value(s, "b[wX+1]") as i64, value(s, "b[wY+1]") as i64);
            let way = [(a < x - 2, 0x10), (a > x + 2, 0x20), (b > y + 2, 0x40), (b < y - 2, 0x80)];
            s.input(way.iter().filter(|w| w.0).map(|w| w.1).sum());
            frames(s, 1);
            if value(s, done) != 0 {
                return;
            }
        }
        panic!("it never got there: {done}");
    };
    fly(&mut s, 88, 80, "b[wLoad] == 1");
    assert_eq!(value(&mut s, "b[wShut] > 0"), 1, "the flower’s shut");
    fly(&mut s, 120, 64, "b[wLoad] == 2");
    fly(&mut s, 46, 42, "b[wHoney] == 2");
    assert_eq!((value(&mut s, "b[wScore]"), value(&mut s, "b[wLoad]")), (3, 0));
    // The rest of the day's work, done for it; and then the last heart goes.
    s.input(0);
    ask(&mut s, "poke", json!({"address": "wHoney", "hex": "0C"}));
    frames(&mut s, 200);
    assert_eq!((value(&mut s, "b[wDay]"), value(&mut s, "b[wMany]"), value(&mut s, "b[wHoney]")), (2, 2, 0));
    assert!(s.ram().is_empty() || !s.ram().starts_with(b"BUZZ"));
    ask(&mut s, "poke", json!({"address": "wScore", "hex": "7512"}));
    ask(&mut s, "poke", json!({"address": "wHearts", "hex": "00"}));
    frames(&mut s, 60);
    assert_eq!(&s.ram()[..6], b"BUZZ\x75\x12", "the best score’s saved");
    // Which another console has, after being turned off and on.
    let kept = s.ram();
    let mut t = session("Pollen.asm");
    assert!(t.load_ram(&kept));
    ask(&mut t, "power_cycle", Value::Null);
    frames(&mut t, 30);
    assert_eq!(value(&mut t, "b[wBest]") | value(&mut t, "b[wBest+1]") << 8, 0x1275);
}

#[test]
fn states_go_back_to_where_they_were() {
    let mut s = session("Pollen.asm");
    frames(&mut s, 40);
    s.run(100_000);
    let state = s.console.save_state();
    s.input(8);
    frames(&mut s, 30);
    let (after, picture) = (s.console.save_state(), s.console.board.frame.pixels.clone());
    s.load_state(&state).unwrap();
    s.input(8);
    frames(&mut s, 30);
    assert!(s.console.save_state() == after && s.console.board.frame.pixels == picture);
    // Ones that are no good are turned down, and nothing's changed.
    let mut bad = after.clone();
    bad.truncate(5000);
    assert!(s.load_state(&bad).is_err() && s.console.save_state() == after);
    assert!(s.load_state(b"nonsense").is_err());
    let other = session("Hello.asm").console.save_state();
    assert!(s.load_state(&other).unwrap_err().contains("different cartridge"));
    let mut grey = Session::new(&json!({"path": program("Pollen.asm"), "model": "dmg"})).unwrap();
    assert!(grey.load_state(&after).unwrap_err().contains("saved on a"));
}

/// States that have been damaged in any way at all do no harm: they're turned down, or they run.
#[test]
fn damaged_states() {
    let mut s = session("Pollen.asm");
    frames(&mut s, 30);
    let good = s.console.save_state();
    let mut chance = chances(12345);
    for _ in 0..150 {
        let mut b = good.clone();
        for _ in 0..1 + chance(8) {
            let at = 17 + chance(b.len() - 17);
            b[at] = chance(256) as u8;
        }
        if s.load_state(&b).is_ok() {
            (0..3).for_each(|_| { s.run(300_000); });
            for n in ["status", "hardware", "registers", "sprites", "call_stack"] {
                let _ = s.command(n, &Value::Null);
            }
        }
    }
    s.load_state(&good).unwrap();
    assert!(s.console.save_state() == good);
}

#[test]
fn going_back() {
    let mut s = session("Pollen.asm");
    for f in 0..240u16 {
        s.input(if f == 20 { 8 } else { 0x10 << (f / 30 % 4) });
        frames(&mut s, 1);
    }
    let (now, state, picture) = (s.console.board.now, s.console.save_state(), s.console.board.frame.pixels.clone());
    let line = ask(&mut s, "timeline", Value::Null);
    assert!(line["snapshots"].as_array().unwrap().len() >= 7);
    ask(&mut s, "rewind", json!({"seconds": 2}));
    assert!(s.console.seconds() < now as f64 / boy_core::board::HZ as f64 - 1.9);
    // And forward again: exactly, what was held and all.
    ask(&mut s, "go_to", json!({"at": now}));
    assert!(s.console.board.now == now && s.console.save_state() == state, "it's all as it was");
    assert!(s.console.board.frame.pixels == picture, "and so's the picture");

    // An instruction at a time.
    let regs = |s: &Session| (s.console.cpu.pc, s.console.cpu.a, s.console.cpu.hl(), s.console.cpu.sp, s.console.board.now);
    // (Not from a wait, as stepping can go on past the end of a frame in one of those.)
    ask(&mut s, "step", json!({"kind": "to", "address": "Fly"}));
    until(&mut s);
    let now = s.console.board.now;
    ask(&mut s, "step", json!({"kind": "into", "count": 25}));
    until(&mut s);
    let there = regs(&s);
    ask(&mut s, "step", json!({"kind": "into"}));
    until(&mut s);
    assert_ne!(regs(&s), there);
    ask(&mut s, "back", Value::Null);
    assert_eq!(regs(&s), there);
    ask(&mut s, "back", json!({"count": 25}));
    assert_eq!(s.console.board.now, now);

    // Back to when something was last written.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "wLeft"}));
    let r = ask(&mut s, "reverse_continue", Value::Null);
    assert!(r["reason"]["text"].as_str().unwrap().contains("to wLeft"), "{r}");
    assert!(s.console.board.now < now);
}

/// What's changed from outside is part of the past too.
#[test]
fn going_back_over_a_change() {
    let mut s = session("Hello.asm");
    frames(&mut s, 60);
    ask(&mut s, "assemble", json!({"address": "$D800", "source": " di\n xor a\nloop: inc a\n jr loop", "write": true}));
    ask(&mut s, "set_register", json!({"name": "ime", "value": 0}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$D800"}));
    ask(&mut s, "step", json!({"kind": "into", "count": 21}));
    until(&mut s);
    assert_eq!((s.console.cpu.pc, s.console.cpu.a), (0xD803, 10));
    ask(&mut s, "back", json!({"count": 2}));
    assert_eq!((s.console.cpu.pc, s.console.cpu.a), (0xD803, 9));
    ask(&mut s, "back", json!({"count": 19}));
    assert_eq!(s.console.cpu.pc, 0xD800);
}

#[test]
fn breakpoints() {
    let mut s = session("Kite.asm");
    // Its symbols and lines are known, from having been assembled.
    let b = ask(&mut s, "add_breakpoint", json!({"address": "Fly"}));
    assert!(b["file"].as_str().unwrap().ends_with("Kite.asm") && b["place"] == "Fly", "{b}");
    let r = until(&mut s);
    assert_eq!((r["breakpoint"].clone(), r["text"].clone()), (b["id"].clone(), json!("Reached Fly")));
    let calls = ask(&mut s, "call_stack", Value::Null);
    let names: Vec<&str> = calls.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names[0], "Fly");
    assert!(names[1].starts_with("Again"), "{names:?}");
    let clear = json!({"all": true});
    ask(&mut s, "delete_breakpoint", clear.clone());

    // Memory: written, read, and either; and by way of the bank that it's in.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "wTurn", "condition": "b[wTurn] > 3"}));
    let r = until(&mut s);
    assert!(r["text"].as_str().unwrap().contains(" wrote $"), "{r}");
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "read", "address": "wX+1"}));
    assert!(until(&mut s)["text"].as_str().unwrap().contains("read $"));
    ask(&mut s, "delete_breakpoint", clear.clone());
    let place = s.console.board.place(s.symbols.address("wGoY").unwrap() as u16);
    ask(&mut s, "add_breakpoint", json!({"kind": "access", "address": place}));
    let t = until(&mut s)["text"].as_str().unwrap().to_string();
    assert!(t.contains("wGoY"), "{t}");
    ask(&mut s, "delete_breakpoint", clear.clone());

    // A log point doesn't stop it; ignoring lets it pass; a line of the picture; an interrupt.
    ask(&mut s, "add_breakpoint", json!({"address": "Fly", "log": "at {b[wX+1]} {a:x}"}));
    ask(&mut s, "add_breakpoint", json!({"address": "Fly", "ignore": 3}));
    let from = s.console.board.ppu.frame_number;
    until(&mut s);
    assert!((3..=4).contains(&(s.console.board.ppu.frame_number - from)));
    assert_eq!(ask(&mut s, "log", Value::Null)["lines"].as_array().unwrap().len(), 4);
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "scanline", "address": 100}));
    until(&mut s);
    assert_eq!(s.console.board.ppu.line, 100);
    ask(&mut s, "delete_breakpoint", clear.clone());
    for (source, pc) in [("vblank", 0x40), ("stat", 0x48)] {
        ask(&mut s, "add_breakpoint", json!({"kind": "interrupt", "source": source}));
        let r = until(&mut s);
        assert_eq!(s.console.cpu.pc, pc, "{r}");
        ask(&mut s, "delete_breakpoint", clear.clone());
    }
    for bad in [json!({"address": "nowhere"}), json!({"address": "Main", "condition": "a +"}), json!({"kind": "odd"})] {
        assert!(s.command("add_breakpoint", &bad).is_err(), "{bad}");
    }
    // The program's own, which it has with ld b, b; and something gone wrong.
    ask(&mut s, "add_breakpoint", json!({"kind": "program"}));
    ask(&mut s, "add_breakpoint", json!({"kind": "crash"}));
    ask(&mut s, "assemble", json!({"address": "$D800", "source": " di\n ld b, b\n nop\n db $D3", "write": true}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$D800"}));
    let r = until(&mut s);
    assert!(r["text"].as_str().unwrap().contains("asked to stop"), "{r}");
    let r = until(&mut s);
    assert!(r["text"].as_str().unwrap().contains("D3") || r["text"].as_str().unwrap().contains("DB"), "{r}");
}

/// The same address in two banks is two places.
#[test]
fn breakpoints_in_banks() {
    let mut s = {
        let dir = std::env::temp_dir().join(format!("macboy-banks-{}.asm", std::process::id()));
        std::fs::write(&dir, " cartridge 1\n SECTION \"m\", ROM0\nStart: di\nloop: ld a, 1\n ld [$2000], a\n call One\n ld a, 2\n ld [$2000], a\n call Two\n jr loop\n SECTION \"a\", ROMX[$4000], BANK[1]\nOne: inc b\n ret\n SECTION \"b\", ROMX[$4000], BANK[2]\nTwo: inc c\n ret\n").unwrap();
        let s = Session::new(&json!({"path": dir})).unwrap();
        std::fs::remove_file(&dir).unwrap();
        s
    };
    let (one, two) = (s.symbols.address("One").unwrap(), s.symbols.address("Two").unwrap());
    assert!(place::is(one) && one != two && one & 0xFFFF == two & 0xFFFF);
    ask(&mut s, "add_breakpoint", json!({"address": "Two"}));
    for _ in 0..3 {
        until(&mut s);
        assert_eq!(s.console.pc(), two);
        assert_eq!(s.symbols.describe(s.console.pc()).unwrap(), "Two");
    }
    let v = ask(&mut s, "disassemble", json!({"address": "One", "count": 1}));
    assert_eq!(v[0]["text"].as_str().unwrap().to_lowercase(), "inc  b", "it’s seen wherever the console’s looking: {v}");
}

#[test]
fn stepping() {
    let mut s = session("Kite.asm");
    ask(&mut s, "add_breakpoint", json!({"address": "Again"}));
    until(&mut s);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    let source = std::fs::read_to_string(program("Kite.asm")).unwrap();
    let call = source.lines().position(|l| l.trim() == "call    Along").unwrap() as u64 + 1;
    let mut step = |k: &str| {
        ask(&mut s, "step", json!({"kind": k}));
        until(&mut s);
        let v = ask(&mut s, "status", Value::Null);
        let pc = v["pc"].as_u64().unwrap();
        (v["place"].as_str().unwrap_or("").to_string(), ask(&mut s, "source_line", json!({"address": pc}))["line"].as_u64().unwrap_or(0), s.console.cpu.sp)
    };
    // Over a call, and into and out of one.
    let mut there = step("over");
    let sp = there.2;
    for _ in 0..60 {
        if there.1 == call {
            break;
        }
        there = step("line_over");
    }
    assert_eq!((there.1, there.2), (call, sp));
    let (p, ..) = step("into");
    assert_eq!(p, "Along");
    let (p, l, s2) = step("out");
    assert!(p.starts_with("Again") && l == call + 1 && s2 == sp, "{p} {l}");
    ask(&mut s, "step", json!({"kind": "scanline", "line": 30}));
    until(&mut s);
    assert_eq!(s.console.board.ppu.line, 30);
    let f = s.console.board.ppu.frame_number;
    ask(&mut s, "step", json!({"kind": "frame"}));
    until(&mut s);
    assert_eq!(s.console.board.ppu.frame_number, f + 1);
    ask(&mut s, "step", json!({"kind": "to", "address": "Fly"}));
    until(&mut s);
    assert_eq!(s.symbols.describe(s.console.pc()).unwrap(), "Fly");
}

#[test]
fn looking_and_changing() {
    let mut s = session("Pollen.asm");
    frames(&mut s, 60);
    let v = ask(&mut s, "disassemble", json!({"address": "Main", "count": 4, "before": 2}));
    let v = v.as_array().unwrap();
    assert!(v.len() == 4 && v[2]["symbol"] == "Main", "{v:?}");
    for n in ["registers", "hardware", "sprites", "status", "cartridge", "trace", "profile", "picture_log", "memories", "breakpoints", "timeline"] {
        ask(&mut s, n, Value::Null);
    }
    ask(&mut s, "options", json!({"mutedVoices": 0xFF, "hiddenLayers": 1}));
    frames(&mut s, 60);
    s.console.board.apu.output.clear();
    frames(&mut s, 5);
    assert!(s.console.board.apu.output.iter().all(|v| v.abs() < 8), "it's silent");
    ask(&mut s, "options", json!({"mutedVoices": 0, "hiddenLayers": 0}));
    // All of its memories.
    for (space, a) in [("vram", 0x1900u32), ("palette", 0x30), ("oam", 8), ("wram", 0x1E00), ("cpu", 0xD840), ("rom", 0x5000), ("sram", 0x100), ("hram", 0x70), ("wave", 4)] {
        ask(&mut s, "poke", json!({"space": space, "address": a, "hex": "4601"}));
        assert_eq!(ask(&mut s, "peek", json!({"space": space, "address": a, "length": 2}))["hex"].as_str().unwrap().replace(' ', ""), "4601", "{space}");
    }
    assert!(s.command("poke", &json!({"space": "oam", "address": 159, "hex": "1234"})).is_err());
    let f = ask(&mut s, "search", json!({"hex": "4601"}));
    assert!(!f["addresses"].as_array().unwrap().is_empty());
    // A patch, and running it.
    ask(&mut s, "assemble", json!({"address": "$D800", "source": " ld a, $12\nloop: jr loop", "write": true}));
    assert_eq!(value(&mut s, "w[$D800]"), 0x123E);
    ask(&mut s, "set_register", json!({"name": "hl", "value": 0x4212}));
    assert_eq!(s.console.cpu.hl(), 0x4212);
    for what in ["screen", "tiles", "map", "palette", "sprites", "sprite"] {
        let p = boy_core::inspect::picture(&s.console, what, &Value::Null).unwrap();
        assert!(p.0 > 0 && p.2.len() == p.0 * p.1, "{what}");
    }
    assert!(s.command("nonsense", &Value::Null).is_err());

    // Profiling and tracing; and what's changed as the picture's drawn.
    let mut s = session("Kite.asm");
    ask(&mut s, "options", json!({"logPicture": true}));
    frames(&mut s, 30);
    let log = ask(&mut s, "picture_log", Value::Null);
    assert!(log["changes"].as_array().unwrap().iter().any(|c| c["line"].as_u64().unwrap() > 40 && c["line"].as_u64().unwrap() < 140), "{log}");
    ask(&mut s, "profile", json!({"on": true}));
    ask(&mut s, "trace", json!({"on": true}));
    frames(&mut s, 5);
    let p = ask(&mut s, "profile", json!({"on": false}));
    assert!(p["functions"].as_array().unwrap().iter().any(|f| f["name"].as_str().unwrap().starts_with("Along")), "{p}");
    assert_eq!(ask(&mut s, "trace", json!({"on": false, "count": 10}))["lines"].as_array().unwrap().len(), 10);
}

// MARK: Cartridges

/// A ROM of so many 16K banks, each with its number at $4010 of it; with the program at the start.
fn banked(kind: u8, ram: u8, banks: usize, source: &str) -> Vec<u8> {
    let mut r = rom(&format!(" ld a, $0A\n ld [$0000], a\n{source}"));
    r.resize(banks << 14, 0);
    for b in 1..banks {
        (r[(b << 14) + 0x10], r[(b << 14) + 0x11]) = (b as u8, (b >> 8) as u8);
    }
    (r[0x147], r[0x148], r[0x149]) = (kind, banks.trailing_zeros() as u8 - 1, ram);
    r
}
fn setup() -> Setup {
    Setup::default()
}
const KEEP: &str = " ld a, [$4010]\n ld [de], a\n inc de\n ld a, [$4011]\n ld [de], a\n inc de\n";

#[test]
fn banks() {
    // Whichever's asked for, by each sort; with the oddities each has about 0.
    let choose = |writes: &[(u16, u8)]| format!(" ld de, $C100\n{}", writes.iter().map(|(a, v)| if *a == 0 { KEEP.to_string() } else { format!(" ld a, ${v:X}\n ld [${a:X}], a\n") }).collect::<String>());
    type Case<'a> = (u8, usize, &'a [(u16, u8)], &'a [u16]);
    let cases: [Case; 4] = [
        (0x01, 128, &[(0x2000, 0), (0, 0), (0x2000, 31), (0, 0), (0x4000, 2), (0x2000, 5), (0, 0), (0x2000, 0x20), (0, 0)], &[1, 31, 69, 65]),
        (0x05, 16, &[(0x2100, 0), (0, 0), (0x2100, 9), (0, 0), (0x2000, 3), (0, 0)], &[1, 9, 9]),
        (0x11, 128, &[(0x2000, 0), (0, 0), (0x2000, 0x60), (0, 0), (0x2000, 127), (0, 0)], &[1, 0x60, 127]),
        (0x19, 512, &[(0x2000, 0), (0x2FFF, 5), (0, 0), (0x3000, 1), (0, 0), (0x2000, 0xFF), (0, 0)], &[5, 261, 511]),
    ];
    for (kind, n, writes, want) in cases {
        let mut c = with(&banked(kind, 0, n, &choose(writes)), setup());
        go(&mut c, 3);
        let got: Vec<u16> = (0..want.len() as u16).map(|i| at(&c, 0xC100 + i * 2) as u16 | (at(&c, 0xC101 + i * 2) as u16) << 8).collect();
        assert_eq!(got, want, "kind ${kind:02X}");
    }
    // A cartridge's memory: only when it's been asked for; and an MBC2's has half of each byte.
    let mut c = with(&banked(0x03, 2, 4, " ld a, $5A\n ld [$A123], a\n ld a, [$A123]\n ld [$C100], a\n xor a\n ld [$0000], a\n ld a, [$A123]\n ld [$C101], a\n ld a, 1\n ld [$A123], a"), setup());
    go(&mut c, 3);
    assert_eq!((at(&c, 0xC100), at(&c, 0xC101)), (0x5A, 0xFF));
    let kept = { let now = c.board.now; c.board.mapper.kept(now, 0) };
    assert_eq!((kept.len(), kept[0x123]), (8192, 0x5A));
    let mut c = with(&banked(0x06, 0, 4, " ld a, $5A\n ld [$A123], a\n ld a, [$A323]\n ld [$C100], a"), setup());
    go(&mut c, 3);
    assert_eq!(at(&c, 0xC100), 0xFA);
}

/// An MBC3's clock: it goes on with the console, and while it's off, by the time it's told it is.
#[test]
fn clock() {
    let source = " ld a, $08\n ld [$4000], a\n.again: xor a\n ld [$6000], a\n inc a\n ld [$6000], a\n ld a, [$A000]\n ld [$C100], a\n ld a, $09\n ld [$4000], a\n ld a, [$A000]\n ld [$C101], a\n ld a, $0A\n ld [$4000], a\n ld a, [$A000]\n ld [$C102], a\n ld a, $08\n ld [$4000], a\n jr .again";
    let r = banked(0x10, 3, 4, source);
    let mut c = with(&r, Setup { time: 1_000_000, ..setup() });
    let from = c.board.now;
    while c.board.now - from < boy_core::board::HZ as u64 * 65 {
        c.run(u64::MAX);
        c.board.apu.output.clear();
    }
    let sum = |c: &Console| at(c, 0xC100) as u32 + at(c, 0xC101) as u32 * 60 + at(c, 0xC102) as u32 * 3600;
    assert_eq!(sum(&c), 65);
    let kept = { let (now, time) = (c.board.now, c.time()); c.board.mapper.kept(now, time) };
    assert_eq!(kept.len(), 32768 + 48);
    // An hour and a half later.
    let time = 1_000_000 + 65 + 5400;
    let mut d = with(&r, Setup { time, ..setup() });
    let now = d.board.now;
    assert!(d.board.mapper.load(&kept, now, time));
    go(&mut d, 5);
    assert!((5465..=5466).contains(&sum(&d)), "{}", sum(&d));
}

/// Which way up an MBC7's held, by its own way of asking; and an MBC5's motor.
#[test]
fn tilt_and_rumble() {
    let source = " ld a, $40\n ld [$4000], a\n ld a, $55\n ld [$A000], a\n ld a, $AA\n ld [$A010], a\n ld a, [$A020]\n ld [$C100], a\n ld a, [$A030]\n ld [$C101], a\n ld a, [$A040]\n ld [$C102], a\n ld a, [$A050]\n ld [$C103], a";
    let r = banked(0x22, 0, 4, source);
    let read = |x: i16, y: i16| {
        let mut c = with(&r, setup());
        (c.board.mapper.tilt.x, c.board.mapper.tilt.y) = (x, y);
        go(&mut c, 3);
        (at(&c, 0xC100) as i32 | (at(&c, 0xC101) as i32) << 8, at(&c, 0xC102) as i32 | (at(&c, 0xC103) as i32) << 8)
    };
    let flat = read(0, 0);
    let (left, right) = (read(-16384, 0), read(16384, 0));
    assert!((flat.0 - 0x81D0).abs() < 4 && (flat.1 - 0x81D0).abs() < 4, "{flat:X?}");
    assert!((left.0 - flat.0) * (right.0 - flat.0) < 0 && (left.0 - right.0).abs() > 0xC0 && left.1 == flat.1);
    let mut c = with(&banked(0x1E, 2, 4, " ld a, 8\n ld [$4000], a"), setup());
    go(&mut c, 5);
    let now = c.board.now;
    assert!(c.board.mapper.shaking(now, now - 100_000) > 0.99);
}

/// Whatever's opened, however odd, it's either turned down or run.
#[test]
fn nonsense_does_no_harm() {
    let good = rom(" rst 0");
    let mut chance = chances(99);
    for i in 0..120 {
        let mut b: Vec<u8> = (0..[8192, 16384, 32768, 1 << 17, 5000, 0x60000][i % 6]).map(|_| chance(256) as u8).collect();
        if b.len() >= 0x150 {
            if i % 2 == 0 {
                b[0x100..0x150].copy_from_slice(&good[0x100..0x150]);
            }
            b[0x147] = [0, 1, 3, 6, 9, 0x0B, 0x10, 0x1E, 0x20, 0x22, 0xFC, 0xFD, 0xFE, 0xFF, chance(256) as u8][i / 6 % 15];
            b[0x149] = chance(7) as u8;
        }
        if let Ok(cart) = Cart::new(&b) {
            let model = [Model::Dmg, Model::Color, Model::Super][i / 2 % 3];
            let mut c = Console::new(Arc::new(cart), Setup { model: Some(model), border: true, printer: i % 3 == 0, ..setup() });
            (0..6).for_each(|_| { c.run(c.board.now + 700_000); });
            c.settle();
            let s = c.save_state();
            c.load_state(&s).unwrap();
        }
    }
}

// MARK: Consoles

/// Each says which it is, as it starts; and ours, if it's watched, ends up the same.
#[test]
fn openings() {
    let r = rom(" ld c, a\n ld a, c\n ld [$C100], a\n ld a, b\n ld [$C101], a");
    for (model, a) in [(Model::Dmg, 0x01), (Model::Pocket, 0xFF), (Model::Super, 0x01), (Model::Color, 0x11)] {
        for opening in [false, true] {
            let mut c = with(&r, Setup { model: Some(model), opening, ..setup() });
            let mut n = 0;
            while !(at(&c, 0xC100) == a && c.cpu.pc >= 0x150) {
                go(&mut c, 1);
                n += 1;
                assert!(n < 600, "{model:?} never gets to the game");
            }
            assert_eq!(n > 60, opening, "{model:?}: {n} frames");
        }
    }
}

/// Somebody's own boot ROM is used, if it's for this console. (This one's made here: it isn't anybody's.)
#[test]
fn a_boot_rom_of_ones_own() {
    let source = " SECTION \"b\", ROM0[$0]\n ld sp, $FFFE\n ld a, $77\n ld [$C222], a\n ld a, 1\n jp $FC\n SECTION \"e\", ROM0[$FC]\n nop\n nop\n ldh [$50], a\n SECTION \"Start\", ROM0[$150]\nStart: nop\n";
    let boot = asm::assemble(source, "boot.asm", 0, false, &Nothing).unwrap().rom().unwrap()[..256].to_vec();
    let r = rom(" nop");
    let mut c = with(&r, Setup { model: Some(Model::Dmg), boots: vec![boot.clone().into()], opening: true, ..setup() });
    assert!(c.own_boot());
    go(&mut c, 3);
    assert_eq!(at(&c, 0xC222), 0x77);
    assert!(c.cpu.pc >= 0x150);
    let c = with(&r, Setup { model: Some(Model::Color), boots: vec![boot.into()], opening: true, ..setup() });
    assert!(!c.own_boot(), "it’s no use to a Color");
}

/// A grey game on a Color has colours: whichever are asked for.
#[test]
fn colours_for_grey_games() {
    let look = |scheme: usize| {
        let mut s = Session::new(&json!({"path": program("Hello.asm"), "model": "color", "scheme": ask_schemes()[scheme]})).unwrap();
        frames(&mut s, 60);
        s.console.board.frame.pixels.clone()
    };
    assert_ne!(look(0), look(1));
}
fn ask_schemes() -> Vec<String> {
    boy_core::boot::SCHEMES.iter().map(|s| s.name.to_string()).collect()
}

#[test]
fn double_speed_and_copies() {
    // Counts while DIV goes round once, at each speed; then sends 32 bytes to the video memory, a line at a time.
    let count = "\n ld hl, 0\n xor a\n ldh [$04], a\n.a\\@: inc hl\n ldh a, [$04]\n cp 200\n jr nz, .a\\@\n";
    let source = format!(" xor a\n ldh [$40], a\n{} ld a, l\n ld [$C100], a\n ld a, h\n ld [$C101], a\n ld a, 1\n ldh [$4D], a\n ld a, $30\n ldh [$00], a\n stop\n ldh a, [$4D]\n ld [$C104], a\n{} ld a, l\n ld [$C102], a\n ld a, h\n ld [$C103], a\n ld a, $91\n ldh [$40], a\n ld a, $01\n ldh [$51], a\n xor a\n ldh [$52], a\n ldh [$54], a\n ld a, $88\n ldh [$53], a\n ld a, $81\n ldh [$55], a", count.replace("\\@", "1"), count.replace("\\@", "2"));
    let mut c = on(Model::Color, &source);
    // (It has to say that it's for one.)
    let mut r = rom(&source);
    r[0x143] = 0x80;
    let mut d = with(&r, setup());
    go(&mut c, 20);
    go(&mut d, 20);
    let w = |c: &Console, a: u16| at(c, a) as u32 | (at(c, a + 1) as u32) << 8;
    // DIV goes with the processor, so it counts as far; but in half the time.
    assert!(w(&d, 0xC100).abs_diff(w(&d, 0xC102)) < 4 && at(&d, 0xC104) & 0x80 != 0);
    assert!(w(&c, 0xC100) > 1000);
    assert_eq!((0..32).map(|i| at(&d, 0x8800 + i)).collect::<Vec<_>>(), r[0x100..0x120]);
    assert_eq!(at(&d, 0xFF55), 0xFF);
}

#[test]
fn timers_and_interrupts() {
    let source = " SECTION \"t\", ROM0[$50]\n push af\n ld a, [$C100]\n inc a\n ld [$C100], a\n pop af\n reti\n SECTION \"m\", ROM0\nStart: di\n ld sp, $E000\n xor a\n ld [$C100], a\n ld a, 256-64\n ldh [$06], a\n ldh [$05], a\n ld a, 5\n ldh [$07], a\n ld a, 4\n ldh [$FF], a\n xor a\n ldh [$0F], a\n ei\nw: halt\n nop\n jr w";
    let r = asm::assemble(source, "t.asm", 0, false, &Nothing).unwrap().rom().unwrap();
    let mut c = with(&r, setup());
    go(&mut c, 5);
    let (n, now) = (at(&c, 0xC100), c.board.now);
    go(&mut c, 3);
    // 64 of the timer's quickest ticks, which are 16 of the clock's.
    let ticks = (c.board.now - now) / 2048;
    assert!((ticks as u8).abs_diff(at(&c, 0xC100).wrapping_sub(n)) <= 1);
}

/// Prints a strip, as a game does: and the paper has it.
#[test]
fn printer() {
    let source = "
 SECTION \"m\", ROM0
Start: di
 ld sp, $E000
 ld hl, Init
 ld b, Init.end - Init
 call Send
 ld hl, Head
 ld b, Head.end - Head
 call Send
 ld bc, 640
 ld de, 0
.data: ld a, $FF
 call One
 ld a, e
 add $FF
 ld e, a
 ld a, d
 adc 0
 ld d, a
 dec bc
 ld a, b
 or c
 jr nz, .data
 ; its sum has the heading's in too: $04 + $80 + $02
 ld a, e
 add $86
 ld e, a
 ld a, d
 adc 0
 ld d, a
 ld a, e
 call One
 ld a, d
 call One
 xor a
 call One
 xor a
 call One
 ld hl, Print
 ld b, Print.end - Print
 call Send
 ld a, $A5
 ld [$C100], a
w: jr w
Send: ld a, [hl+]
 call One
 dec b
 jr nz, Send
 ret
One: ldh [$01], a
 ld a, $81
 ldh [$02], a
.w: ldh a, [$02]
 rlca
 jr c, .w
 ret
Init: db $88, $33, 1, 0, 0, 0, 1, 0, 0, 0
Init.end:
Head: db $88, $33, 4, 0, $80, 2
Head.end:
Print: db $88, $33, 4, 0, 0, 0, 4, 0, 0, 0
 db $88, $33, 2, 0, 4, 0, 1, 0, $E4, $40, $2B, 1, 0, 0
Print.end:
";
    let r = asm::assemble(source, "p.asm", 0, false, &Nothing).unwrap().rom().unwrap();
    let path = std::env::temp_dir().join(format!("macboy-printer-{}.gb", std::process::id()));
    std::fs::write(&path, r).unwrap();
    let mut s = Session::new(&json!({"path": path, "printer": true})).unwrap();
    std::fs::remove_file(&path).unwrap();
    frames(&mut s, 400);
    assert_eq!(at(&s.console, 0xC100), 0xA5);
    let (w, h, dots) = boy_core::inspect::picture(&s.console, "paper", &Value::Null).unwrap();
    assert!(w == 160 && h >= 16, "{w} by {h}");
    assert!(dots.iter().filter(|p| *p & 0xFF < 80).count() >= 160 * 16, "it’s black");
    ask(&mut s, "tear_off", Value::Null);
}

/// A Super Game Boy tells a game that it's there by letting it have two pads; and it's sent colours by the same lines.
#[test]
fn super_game_boy() {
    let source = "
 SECTION \"m\", ROM0
Start: di
 ld sp, $E000
 ld hl, Colours
 call Packet
 ld hl, Two
 call Packet
 ld a, $30
 ldh [0], a
 ldh a, [0]
 and 15
 ld [$C100], a
 ld a, $10
 ldh [0], a
 ld a, $30
 ldh [0], a
 ldh a, [0]
 and 15
 ld [$C101], a
w: jr w
Packet: xor a
 ldh [0], a
 ld a, $30
 ldh [0], a
 ld b, 16
.byte: ld c, 8
 ld a, [hl+]
 ld d, a
.bit: ld a, $20
 rr d
 jr nc, .send
 ld a, $10
.send: ldh [0], a
 ld a, $30
 ldh [0], a
 dec c
 jr nz, .bit
 dec b
 jr nz, .byte
 ld a, $20
 ldh [0], a
 ld a, $30
 ldh [0], a
 ld de, 7000
.wait: nop
 nop
 nop
 dec de
 ld a, d
 or e
 jr nz, .wait
 ret
Colours: db $01
 dw $001F, $03E0, $7C00, $7FFF, 0, 0, 0
 db 0
Two: db $89, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
";
    let mut r = asm::assemble(source, "s.asm", 0, false, &Nothing).unwrap().rom().unwrap();
    (r[0x146], r[0x14B]) = (3, 0x33);
    let mut c = with(&r, Setup { model: Some(Model::Super), border: true, ..setup() });
    go(&mut c, 30);
    assert_eq!((c.board.frame.width, c.board.frame.pixels.len()), (256, 256 * 224));
    assert_ne!(at(&c, 0xC100), at(&c, 0xC101), "it’s another pad each time");
    // The background's red in the middle.
    let p = c.board.frame.pixels[112 * 256 + 128];
    assert!(p & 0xFF > 200 && p >> 8 & 0xFF < 60 && p >> 16 & 0xFF < 60, "{p:08X}");
}

// MARK: Sound

/// How often it goes from below to above, and how loud each side is.
fn heard(c: &mut Console, n: u32) -> (f64, [f64; 2]) {
    c.board.apu.output.clear();
    go(c, n);
    let o = std::mem::take(&mut c.board.apu.output);
    let side = |i: usize| o.iter().skip(i).step_by(2).map(|v| *v as f64).collect::<Vec<_>>();
    let l = side(0);
    let loud = |v: Vec<f64>| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
    let r = loud(side(1));
    let middle = l.iter().sum::<f64>() / l.len() as f64;
    (l.windows(2).filter(|w| w[0] <= middle && w[1] > middle).count() as f64 * 48000.0 / l.len() as f64, [loud(l), r])
}
fn sound(writes: &[(u8, u8)]) -> Console {
    let mut c = on(Model::Dmg, &writes.iter().map(|(a, v)| format!(" ld a, ${v:X}\n ldh [${a:X}], a\n")).collect::<String>());
    go(&mut c, 20);
    c
}

#[test]
fn channels() {
    for n in [1024u32, 1750, 1900] {
        let (lo, hi) = (n as u8, 0x80 | (n >> 8) as u8);
        let want = 131_072.0 / (2048 - n) as f64;
        let (hz, side) = heard(&mut sound(&[(0x26, 0x80), (0x24, 0x77), (0x25, 0xFF), (0x11, 0x80), (0x12, 0xF0), (0x13, lo), (0x14, hi)]), 30);
        assert!((hz - want).abs() < 2.5 && side[0] > 500.0 && (side[0] - side[1]).abs() < 1.0, "{n}: {hz}, not {want}");
        // The second, on the left; and the third, an octave lower for the same number.
        let (hz, side) = heard(&mut sound(&[(0x26, 0x80), (0x24, 0x77), (0x25, 0x20), (0x16, 0x80), (0x17, 0xF0), (0x18, lo), (0x19, hi)]), 30);
        assert!((hz - want).abs() < 2.5 && side[0] > 500.0 && side[1] < 20.0, "{hz} {side:?}");
        let mut w = vec![(0x26, 0x80), (0x24, 0x77), (0x25, 0xFF)];
        w.extend((0..16u8).map(|i| (0x30 + i, if i < 8 { 0xFF } else { 0 })));
        w.extend([(0x1A, 0x80), (0x1C, 0x20), (0x1D, lo), (0x1E, hi)]);
        let (hz, side) = heard(&mut sound(&w), 30);
        assert!((hz - want / 2.0).abs() < 2.5 && side[0] > 500.0, "{hz}");
    }
    let mut c = sound(&[(0x26, 0x80), (0x24, 0x77), (0x25, 0xFF), (0x21, 0xF0), (0x22, 0x33), (0x23, 0x80)]);
    assert!(heard(&mut c, 20).1[0] > 300.0);
    c.board.apu.muted = 1 << 3;
    go(&mut c, 30);
    assert!(heard(&mut c, 10).1[0] < 8.0, "it's silenced");
}
