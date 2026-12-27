//! The machine described as JSON, for the debugger and for agents; and its video memory as pictures.

use crate::board::{rgb, BUTTONS, INTERRUPTS};
use crate::boot;
use crate::cart::{Cart, Colour};
use crate::console::Console;
use crate::ppu::{GREY, HEIGHT, WIDTH};
use crate::place;
use serde_json::{json, Value};

pub const CHANNELS: [&str; 4] = ["Pulse 1", "Pulse 2", "Wave", "Noise"];

pub fn flags(f: u8) -> String {
    "znhc".chars().enumerate().map(|(i, c)| if f << i & 0x80 != 0 { c.to_ascii_uppercase() } else { c }).collect()
}

pub fn registers(c: &Console) -> Value {
    let z = &c.cpu;
    let r = |n: &str, v: u32, bits: u32| json!({"name": n, "value": v, "bits": bits});
    json!({
        "pc": c.pc(), "f": z.f, "flags": flags(z.f), "ime": z.ime, "waiting": waiting(c), "instructions": z.instructions, "interrupts": z.interrupts,
        "main": [r("A", z.a as u32, 8), r("F", z.f as u32, 8), r("BC", z.bc() as u32, 16), r("DE", z.de() as u32, 16), r("HL", z.hl() as u32, 16), r("SP", z.sp as u32, 16), r("PC", z.pc as u32, 16)],
        "banks": banks(c),
    })
}
fn waiting(c: &Console) -> &'static str {
    let z = &c.cpu;
    if z.locked { "locked" } else if z.stopped { "stopped" } else if z.halted { "halted" } else { "" }
}
/// What's in each part of what the processor sees that can change.
fn banks(c: &Console) -> Value {
    let b = &c.board;
    let m = &b.mapper;
    let one = |a: u16, n: &str, on: bool| json!({"address": a, "name": n, "bank": place::bank(b.place(a)), "on": on});
    let mut v = vec![one(0, "ROM", true), one(0x4000, "ROM", true), one(0x8000, "Video memory", true)];
    if !m.ram.is_empty() || m.has_clock {
        v.push(one(0xA000, if m.slot(0xA000).is_none() && m.has_clock { "Clock" } else { "Cartridge’s memory" }, m.on != 0));
    }
    v.push(one(0xD000, "Memory", true));
    json!(v)
}

pub fn hardware(c: &Console) -> Value {
    let b = &c.board;
    let p = &b.ppu;
    let l = p.lcdc;
    let tiles = if l & 0x10 != 0 { 0x8000 } else { 0x8800 };
    let map = |bit: u8| if l & bit != 0 { 0x9C00 } else { 0x9800 };
    let picture = json!({
        "on": p.on(), "mode": p.stat & 3, "vblank": p.vblank(), "line": p.line, "ly": p.ly, "lines": 154, "dot": p.dot, "frame": p.frame_number, "width": WIDTH, "height": HEIGHT, "refresh": b.refresh_rate(), "hidden": p.hidden, "colour": p.cgb && p.colour,
        "lcdc": l, "stat": p.stat, "compare": p.lyc, "matches": p.stat & 4 != 0,
        "lineInterrupts": {"compare": p.stat & 0x40 != 0, "sprites": p.stat & 0x20 != 0, "vblank": p.stat & 0x10 != 0, "hblank": p.stat & 8 != 0},
        "shades": {"background": four(p.bgp), "sprites": [four(p.obp[0]), four(p.obp[1])]}, "banks": {"vram": p.bank, "wram": b.wbank.max(1)},
    });
    // (On a Color, that bit puts sprites in front of everything. On the others it turns both of these off.)
    let shown = l & 1 != 0 || p.cgb && p.colour;
    let backgrounds = json!([
        {"number": 0, "name": "Background", "on": shown, "hidden": p.hidden & 1 != 0, "scroll": [p.scx, p.scy], "tiles": tiles, "map": map(8), "size": [256, 256]},
        {"number": 1, "name": "Window", "on": shown && l & 0x20 != 0, "hidden": p.hidden & 2 != 0, "scroll": [p.wx as i32 - 7, p.wy], "tiles": tiles, "map": map(0x40), "size": [256, 256]},
    ]);
    let sprites = json!({"on": l & 2 != 0, "hidden": p.hidden & 4 != 0, "height": if l & 4 != 0 { 16 } else { 8 }, "tiles": 0x8000, "first": if p.by_place { "furthest left" } else { "lowest number" }});
    let (lines, from, to, left) = b.video_copy();
    let (busy, page) = b.sprite_copy();
    let mut dma = vec![json!({"channel": 0, "name": "Sprites", "on": busy, "when": "at once", "from": page, "to": 0xFE00, "count": 160})];
    if p.cgb {
        dma.push(json!({"channel": 1, "name": "Video", "on": lines, "when": "each line", "from": from, "to": to, "count": left}));
    }
    let copies: Vec<Value> = b.copies.iter().map(|d| json!({"line": d.line, "channel": d.kind.min(1), "name": (["Sprites", "Video", "Video, a line"][d.kind as usize % 3]), "from": d.from, "to": d.to, "count": d.count})).collect();
    let [tima, tma, tac] = b.timer();
    let rate = [4096, 262_144, 65_536, 16_384][tac as usize & 3] << b.double as u32;
    let timers = json!([
        {"timer": 0, "name": "DIV", "on": true, "count": b.divider() >> 8, "whole": b.divider(), "hz": 64 << b.double as u32},
        {"timer": 1, "name": "TIMA", "on": tac & 4 != 0, "count": tima, "reload": tma, "rate": rate, "hz": rate as f64 / (256 - tma as u32) as f64},
    ]);
    let interrupts = json!({"on": c.cpu.ime, "waiting": waiting(c), "sources": INTERRUPTS.iter().enumerate().map(|(i, n)| json!({"name": n, "enabled": b.ie >> i & 1 != 0, "pending": b.iflag >> i & 1 != 0})).collect::<Vec<_>>()});
    let named = |v: u16| (0..8).filter(|i| v >> i & 1 != 0).map(|i| BUTTONS[i]).collect::<Vec<_>>();
    let pad = json!({"buttons": named(b.buttons), "second": named(b.buttons >> 8), "players": b.sgb.as_ref().map_or(1, |s| s.players)});
    let a = &b.apu;
    let (nr50, nr51) = (a.peek(0x14), a.peek(0x15));
    let channels: Vec<Value> = CHANNELS.iter().enumerate().map(|(i, name)| {
        let v = &a.voices[i];
        let mut o = json!({
            "channel": i, "name": name, "level": a.levels[i], "muted": a.muted >> i & 1 != 0, "on": a.on() && v.on, "volume": if i == 2 { [0, 16, 8, 4][(a.peek(12) >> 5 & 3) as usize] } else { v.volume }, "hz": a.hz(i),
            "left": nr51 >> (4 + i) & 1 != 0, "right": nr51 >> i & 1 != 0, "length": if v.timed { json!(v.length) } else { Value::Null },
        });
        if i < 2 {
            o["duty"] = json!([12.5, 25.0, 50.0, 75.0][(a.regs[i * 5 + 1] >> 6) as usize]);
        }
        if i == 3 {
            o["short"] = json!(a.regs[0x12] & 8 != 0);
        }
        o
    }).collect();
    let sound = json!({"on": a.on(), "channels": channels, "volume": [nr50 >> 4 & 7, nr50 & 7], "status": a.peek(0x16), "waves": a.wave.iter().flat_map(|b| [b >> 4, b & 15]).collect::<Vec<_>>()});
    let m = &b.mapper;
    let memory = json!({
        "banks": banks(c), "chip": m.chip.name(), "writable": m.on != 0, "motor": m.motor, "doubleSpeed": b.double, "saveSize": m.ram.len(), "boot": boot::which(&b.boot).unwrap_or("MacBoy’s own"), "booting": b.booting,
        "clock": if m.has_clock { json!({"now": m.clock.now, "latched": m.clock.latched}) } else { Value::Null },
    });
    json!({
        "picture": picture, "backgrounds": backgrounds, "sprites": sprites, "dma": dma, "copies": copies, "timers": timers, "interrupts": interrupts, "pad": pad, "sound": sound, "memory": memory,
        "serial": {"byte": b.sb, "control": b.sc, "going": b.sc & 0x80 != 0, "printer": b.printer.as_ref().map_or(Value::Null, |p| json!({"lines": p.paper.len() / WIDTH}))},
        "super": b.sgb.as_ref().map_or(Value::Null, |s| json!({"commands": s.commands, "border": s.has_border(), "players": s.players, "player": s.player})),
    })
}
fn four(v: u8) -> [u8; 4] {
    std::array::from_fn(|i| v >> (i * 2) & 3)
}

pub fn cart(c: &Cart) -> Value {
    json!({
        "title": c.title, "region": c.region_name(), "size": c.rom.len(), "chip": c.chip.name(), "ram": c.ram, "save": c.save_name(), "battery": c.battery, "clock": c.clock, "rumble": c.rumble, "tilt": c.chip == crate::cart::Chip::Mbc7, "camera": c.chip == crate::cart::Chip::Camera,
        "colour": match c.colour { Colour::No => "no", Colour::Yes => "yes", Colour::Only => "only" }, "super": c.sgb,
        "code": c.code, "maker": c.maker, "version": c.version, "checksum": c.checksum, "checksumOK": c.sound, "whole": c.whole, "id": format!("{:08x}", c.id),
    })
}

struct Sprite {
    x: i32,
    y: i32,
    tile: usize,
    flags: u8,
}
fn sprite(c: &Console, n: usize) -> Sprite {
    let o = &c.board.ppu.oam[n * 4..n * 4 + 4];
    let tall = c.board.ppu.lcdc & 4 != 0;
    Sprite { x: o[1] as i32 - 8, y: o[0] as i32 - 16, tile: (o[2] & if tall { 0xFE } else { 0xFF }) as usize, flags: o[3] }
}

pub fn sprites(c: &Console) -> Value {
    let p = &c.board.ppu;
    let h = if p.lcdc & 4 != 0 { 16 } else { 8 };
    let colour = p.cgb && p.colour;
    (0..40).map(|n| {
        let s = sprite(c, n);
        let bank = if colour { s.flags >> 3 & 1 } else { 0 };
        json!({
            "number": n, "x": s.x, "y": s.y, "width": 8, "height": h, "tile": s.tile, "bank": bank, "address": place::new(bank as u16, 0x8000 + s.tile as u16 * 16), "palette": if colour { s.flags & 7 } else { s.flags >> 4 & 1 },
            "behind": s.flags & 0x80 != 0, "flipX": s.flags & 0x20 != 0, "flipY": s.flags & 0x40 != 0, "visible": s.x > -8 && s.x < WIDTH as i32 && s.y > -h && s.y < HEIGHT as i32,
        })
    }).collect()
}

const CLEAR: u32 = 0;

/// Video memory as a picture: `tiles`, `map`, `sprites`, `sprite`, `palette`, `paper` or `screen`. RGBA, clear where there's nothing.
pub fn picture(c: &Console, what: &str, a: &Value) -> Result<(usize, usize, Vec<u32>), String> {
    let b = &c.board;
    let p = &b.ppu;
    let number = |k: &str, or: u64| a[k].as_u64().unwrap_or(or) as usize;
    let real = p.cgb && p.colour;
    let made = |v: u16| if v & GREY != 0 { b.shades[(v & 3) as usize] } else { rgb(v) };
    // (0 for a background's palettes, 1 for sprites'.)
    let colour = |which: usize, palette: usize, k: usize| {
        if real {
            made(p.colour_at(which, palette as u8 & 7, k as u8))
        } else {
            let shade = if which == 0 { p.bgp } else { p.obp[palette & 1] } >> (k * 2) & 3;
            if p.cgb { made(p.colour_at(which, if which == 0 { 0 } else { palette as u8 & 1 }, shade)) } else if let Some(s) = &b.sgb { rgb(s.palettes()[0][shade as usize]) } else { b.shades[shade as usize] }
        }
    };
    // A dot of a tile, `at` being how far into video memory it is.
    let dot = |at: usize, x: usize, y: usize| {
        let (l, h) = (p.vram[at + y * 2 & 0x3FFF], p.vram[at + y * 2 + 1 & 0x3FFF]);
        (l >> (7 - x) & 1 | (h >> (7 - x) & 1) << 1) as usize
    };
    Ok(match what {
        "screen" => (b.frame.width, b.frame.height, b.frame.pixels.clone()),
        // The background's eight, then the sprites': or the three there are.
        "palette" => (4, 16, (0..64).map(|i| {
            let (which, n, k) = (i / 32, i / 4 % 8, i % 4);
            if real || n < [1, 2][which] { colour(which, n, k) } else { CLEAR }
        }).collect()),
        "tiles" => {
            let bank = number("bank", 0) & p.cgb as usize;
            let columns = number("columns", 16).clamp(1, 64);
            let first = (number("address", 0x8000) & 0x1FFF) / 16;
            let rows = number("rows", 24).clamp(1, 384);
            let (which, palette) = (number("sprites", 0) & 1, number("palette", 0) & 7);
            let w = columns * 8;
            (w, rows * 8, (0..w * rows * 8).map(|i| {
                let (x, y) = (i % w, i / w);
                let t = first + y / 8 * columns + x / 8;
                if t < 384 { colour(which, palette, dot(bank << 13 | t * 16, x & 7, y & 7)) } else { CLEAR }
            }).collect())
        }
        "map" => {
            // (The background's or the window's; or whichever's at an address.)
            let map = match a["address"].as_u64() {
                Some(m) => (m as usize & 0x1C00).max(0x1800),
                None => if p.lcdc & [8, 0x40][number("bg", 0) & 1] != 0 { 0x1C00 } else { 0x1800 },
            };
            (256, 256, (0..256 * 256).map(|i| {
                let (x, y) = (i % 256, i / 256);
                let at = map + y / 8 * 32 + x / 8;
                let (t, e) = (p.vram[at] as usize, if real { p.vram[at | 0x2000] } else { 0 });
                let (x, y) = (if e & 0x20 != 0 { 7 - x % 8 } else { x % 8 }, if e & 0x40 != 0 { 7 - y % 8 } else { y % 8 });
                let tile = if p.lcdc & 0x10 != 0 || t >= 128 { t * 16 } else { 0x1000 + t * 16 };
                colour(0, e as usize & 7, dot((e as usize >> 3 & 1) << 13 | tile, x, y))
            }).collect())
        }
        "sprite" | "sprites" => {
            let h = if p.lcdc & 4 != 0 { 16 } else { 8 };
            let one = |out: &mut Vec<u32>, wide: usize, n: usize, ox: usize, oy: usize| {
                let s = sprite(c, n);
                let bank = if real { s.flags as usize >> 3 & 1 } else { 0 };
                let palette = if real { s.flags as usize & 7 } else { s.flags as usize >> 4 & 1 };
                for (y, x) in (0..h).flat_map(|y| (0..8).map(move |x| (y, x))) {
                    let k = dot(bank << 13 | s.tile * 16, if s.flags & 0x20 != 0 { 7 - x } else { x }, if s.flags & 0x40 != 0 { h - 1 - y } else { y });
                    if k != 0 {
                        out[(oy + y) * wide + ox + x] = colour(1, palette, k);
                    }
                }
            };
            if what == "sprite" {
                let mut out = vec![CLEAR; 8 * h];
                one(&mut out, 8, number("number", 0).min(39), 0, 0);
                (8, h, out)
            } else {
                // All forty, ten to a row, each in as much room as the largest could take.
                let mut out = vec![CLEAR; 160 * 64];
                (0..40).for_each(|n| one(&mut out, 160, n, n % 10 * 16, n / 10 * 16));
                (160, 64, out)
            }
        }
        // What the printer's printed.
        "paper" => match &b.printer {
            Some(r) if !r.paper.is_empty() => (WIDTH, r.paper.len() / WIDTH, r.paper.iter().map(|d| [0xFFF4_F8FA, 0xFFA8_ACB0, 0xFF60_6468, 0xFF20_2428][(d & 3) as usize]).collect()),
            Some(_) => return Err("Nothing’s been printed.".into()),
            None => return Err("There’s no printer.".into()),
        },
        _ => return Err(format!("There’s no picture of “{what}”: it’s screen, tiles, map, sprites, sprite, palette or paper.")),
    })
}
