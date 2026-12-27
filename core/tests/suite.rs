//! The public test ROMs, as c-sp's game-boy-test-roms collects them. They're
//! not included: MACBOY_TEST_ROMS says where they've been unpacked. ONLY=text
//! runs those with that in their names, and VERBOSE=1 says how each did.

use boy_core::board::Model;
use boy_core::cart::{Cart, Colour};
use boy_core::console::{Console, Setup};
use boy_core::cpu::Event;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// How a test says how it did.
enum Way {
    /// `ld b, b` (or for older ones, $ED), with 3, 5, 8, 13, 21 and 34 in the registers.
    Registers,
    /// A picture, after so many seconds (or once it's run `ld b, b`, if that's sooner).
    Picture(PathBuf, f64),
    /// 1 at $FF82.
    Micro,
    /// Digits at the top left of the screen after fifteen frames.
    Digits(String),
    /// Whether there's any sound by then.
    Sound(bool),
}
struct Case {
    suite: &'static str,
    name: String,
    rom: PathBuf,
    model: Model,
    way: Way,
}

fn decode(p: &Path) -> (usize, Vec<u32>) {
    let b = std::fs::read(p).unwrap();
    let be = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    let (w, h, depth, kind) = (be(16), be(20), b[24] as usize, b[25]);
    let (mut at, mut packed, mut plte, mut out) = (8, vec![], vec![], vec![]);
    while at < b.len() {
        let n = be(at);
        match &b[at + 4..at + 8] { b"IDAT" => packed.extend(&b[at + 8..at + 8 + n]), b"PLTE" => plte = b[at + 8..at + 8 + n].to_vec(), _ => {} }
        at += n + 12;
    }
    let mut raw = vec![];
    flate2::read::ZlibDecoder::new(&packed[..]).read_to_end(&mut raw).unwrap();
    let channels = match kind { 2 => 3, 4 => 2, 6 => 4, _ => 1 };
    let (bpp, row) = ((channels * depth).div_ceil(8), (w * channels * depth).div_ceil(8));
    let mut last = vec![0u8; row];
    for l in raw.chunks_exact(row + 1).take(h) {
        let mut d = l[1..].to_vec();
        for i in 0..row {
            let (a, b, c) = (if i >= bpp { d[i - bpp] as i32 } else { 0 }, last[i] as i32, if i >= bpp { last[i - bpp] as i32 } else { 0 });
            let p = a + b - c;
            let paeth = if (p - a).abs() <= (p - b).abs() && (p - a).abs() <= (p - c).abs() { a } else if (p - b).abs() <= (p - c).abs() { b } else { c };
            d[i] = d[i].wrapping_add([0, a, b, (a + b) / 2, paeth][l[0] as usize] as u8);
        }
        for x in 0..w {
            let v = |c: usize| if depth == 8 { d[x * channels + c] as u32 } else { (d[x * depth / 8] >> (8 - depth - x * depth % 8)) as u32 & ((1 << depth) - 1) };
            let grey = |v: u32| if depth == 8 { v } else { v * 255 / ((1 << depth) - 1) };
            let (r, g, b) = match kind { 3 => { let i = v(0) as usize * 3; (plte[i] as u32, plte[i + 1] as u32, plte[i + 2] as u32) } 2 | 6 => (v(0), v(1), v(2)), _ => (grey(v(0)), grey(v(0)), grey(v(0))) };
            out.push(0xFF00_0000 | b << 16 | g << 8 | r);
        }
        last = d;
    }
    (w, out)
}

fn files(at: &Path, out: &mut Vec<PathBuf>) {
    let mut all: Vec<_> = std::fs::read_dir(at).map(|d| d.map(|f| f.unwrap().path()).collect()).unwrap_or_default();
    all.sort();
    for p in all {
        if p.is_dir() { files(&p, out) } else if p.extension().is_some_and(|e| e == "gb" || e == "gbc") { out.push(p) }
    }
}

/// Which consoles one of mooneye's is for, by the end of its name.
fn mooneye_models(name: &str) -> Vec<Model> {
    use Model::*;
    let end = name.rsplit_once('-').map_or("", |x| x.1);
    match end {
        "dmg0" | "A" | "cgb0" | "sgb2" => vec![],
        "dmgABC" => vec![Dmg],
        "dmgABCmgb" => vec![Dmg, Pocket],
        "mgb" => vec![Pocket],
        "sgb" | "S" => vec![Super],
        "cgb" | "C" | "cgbABCDE" => vec![Color],
        "G" | "GS" => vec![Dmg],
        _ if name.contains("/misc/") => vec![Color],
        _ => vec![Dmg, Color],
    }
}

fn cases(root: &Path) -> Vec<Case> {
    use Model::*;
    let mut v = vec![];
    let list = |folder: &str| { let mut l = vec![]; files(&root.join(folder), &mut l); l };
    let short = |p: &Path| p.strip_prefix(root).unwrap().with_extension("").to_string_lossy().into_owned();
    // Pictures beside it, for whichever consoles they're of.
    let beside = |rom: &Path, ends: &[(&str, Model)]| -> Vec<(PathBuf, Model)> {
        ends.iter().filter_map(|(e, m)| {
            let p = rom.with_file_name(format!("{}{e}.png", rom.file_stem().unwrap().to_string_lossy()));
            p.exists().then_some((p, *m))
        }).collect()
    };
    for rom in list("mooneye-test-suite") {
        let name = short(&rom);
        if name.contains("/utils/") || name.contains("madness") {
            continue;
        }
        if name.contains("manual-only") {
            for (p, model) in beside(&rom, &[("-dmg", Dmg), ("-cgb", Color)]) {
                v.push(Case { suite: "mooneye", name: name.clone(), rom: rom.clone(), model, way: Way::Picture(p, 2.0) });
            }
            continue;
        }
        for model in mooneye_models(&name) {
            v.push(Case { suite: "mooneye", name: name.clone(), rom: rom.clone(), model, way: Way::Registers });
        }
    }
    for rom in list("mooneye-test-suite-wilbertpol") {
        let name = short(&rom);
        if name.contains("/utils/") || name.contains("manual-only") || name.contains("logic-analysis") {
            continue;
        }
        for model in mooneye_models(&name) {
            v.push(Case { suite: "mooneye (wilbertpol)", name: name.clone(), rom: rom.clone(), model, way: Way::Registers });
        }
    }
    for rom in list("same-suite") {
        let name = short(&rom);
        // (Some are for earlier Colors, or for what came after.)
        if ["-cgb0", "-cgb0B", "-cgbB", "-cgb0BC", "-A"].iter().any(|e| name.ends_with(e)) {
            continue;
        }
        let model = if name.contains("/sgb/") { Super } else { Color };
        v.push(Case { suite: "SameSuite", name, rom, model, way: Way::Registers });
    }
    for rom in list("blargg") {
        let name = short(&rom);
        for (e, m) in [("-dmg-cgb", vec![Dmg, Color]), ("-dmg", vec![Dmg]), ("-cgb", vec![Color])] {
            for (p, model) in m.iter().flat_map(|m| beside(&rom, &[(e, *m)])) {
                v.push(Case { suite: "Blargg", name: name.clone(), rom: rom.clone(), model, way: Way::Picture(p, if name.contains("cpu_instrs") { 56.0 } else if name.contains("sound") || name.contains("oam_bug") { 38.0 } else { 5.0 }) });
            }
        }
    }
    for rom in list("mealybug-tearoom-tests") {
        let name = short(&rom);
        let mut found = beside(&rom, &[("_dmg_blob", Dmg), ("_cgb_d", Color)]);
        if !found.iter().any(|f| f.1 == Color) {
            found.extend(beside(&rom, &[("_cgb_c", Color)]));
        }
        if found.is_empty() && name.contains("dma/") {
            v.push(Case { suite: "Mealybug Tearoom", name: name.clone(), rom: rom.clone(), model: Color, way: Way::Registers });
        }
        for (p, model) in found {
            v.push(Case { suite: "Mealybug Tearoom", name: name.clone(), rom: rom.clone(), model, way: Way::Picture(p, 2.0) });
        }
    }
    for folder in ["dmg-acid2", "cgb-acid2", "cgb-acid-hell", "strikethrough", "turtle-tests", "scribbltests", "bully", "little-things-gb"] {
        for rom in list(folder) {
            let name = short(&rom);
            for (e, ms) in [("", vec![if folder == "dmg-acid2" { Dmg } else { Color }]), ("-dmg", vec![Dmg]), ("-cgb", vec![Color]), ("-dmg-cgb", vec![Dmg, Color])] {
                for (p, model) in ms.iter().flat_map(|m| beside(&rom, &[(e, *m)])) {
                    v.push(Case { suite: if folder.contains("acid") { "Acid tests" } else { "Others’ pictures" }, name: name.clone(), rom: rom.clone(), model, way: Way::Picture(p, 3.0) });
                }
            }
        }
    }
    for rom in list("gbmicrotest") {
        v.push(Case { suite: "GBMicrotest", name: short(&rom), rom, model: Dmg, way: Way::Micro });
    }
    for rom in list("age-test-roms") {
        let name = short(&rom);
        let says = |e: &str| name.rsplit('/').next().unwrap().contains(e);
        let pictures = beside(&rom, &[("-dmgC", Dmg), ("-cgbE", Color), ("-cgbBCE", Color), ("-cgbBE", Color)]);
        for (p, model) in &pictures {
            v.push(Case { suite: "AGE", name: name.clone(), rom: rom.clone(), model: *model, way: Way::Picture(p.clone(), 3.0) });
        }
        if pictures.is_empty() {
            if says("dmgC") {
                v.push(Case { suite: "AGE", name: name.clone(), rom: rom.clone(), model: Dmg, way: Way::Registers });
            }
            if says("cgbE") || says("cgbBCE") || says("cgbBE") || says("cgbCE") {
                v.push(Case { suite: "AGE", name: name.clone(), rom, model: Color, way: Way::Registers });
            }
        }
    }
    for rom in list("gambatte") {
        let name = short(&rom);
        let file = rom.file_stem().unwrap().to_string_lossy().into_owned();
        for (tag, model) in [("dmg08", Dmg), ("cgb04c", Color)] {
            for p in [format!("_{tag}"), "_dmg08_cgb04c".into()] {
                let p = rom.with_file_name(format!("{file}{p}.png"));
                if p.exists() {
                    v.push(Case { suite: "Gambatte", name: name.clone(), rom: rom.clone(), model, way: Way::Picture(p, 0.0) });
                }
            }
            // "…_dmg08_out3_cgb04c_out1", or "…_dmg08_cgb04c_out3".
            if let Some(at) = file.find(tag) {
                let rest = &file[at..];
                if let Some(o) = rest.find("_out").filter(|o| !rest[tag.len()..*o.max(&tag.len())].contains("_x")) {
                    let out = rest[o + 4..].split('_').next().unwrap();
                    let way = match out { "audio0" => Way::Sound(false), "audio1" => Way::Sound(true), o => Way::Digits(o.into()) };
                    v.push(Case { suite: "Gambatte", name: name.clone(), rom: rom.clone(), model, way });
                }
            }
        }
    }
    v
}

/// What the digits Gambatte's tests write look like, a bit a dot. (Got by seeing what those that pass have on the screen.)
const GLYPHS: [u64; 16] = include!("glyphs.in");

fn glyph(c: &Console, n: usize) -> u64 {
    let white = c.board.ppu.shown[8 * 160 + 159];
    (0..64).fold(0, |v, i| v << 1 | (c.board.ppu.shown[i / 8 * 160 + n * 8 + i % 8] != white) as u64)
}

fn check(t: &Case) -> Result<(), String> {
    let cart = Arc::new(Cart::open(&t.rom)?);
    let grey = cart.colour == Colour::No;
    let mut c = Console::new(cart, Setup { model: Some(t.model), ..Setup::default() });
    left_behind(&mut c);
    if t.model == Model::Color && grey {
        // The colours the pictures were taken with.
        for (n, four) in [[0x7FFF, 0x1BEF, 0x6180, 0], [0x7FFF, 0x421F, 0x1CF2, 0], [0x7FFF, 0x421F, 0x1CF2, 0]].iter().enumerate() {
            for (i, v) in four.iter().enumerate() {
                c.board.ppu.palettes[(n > 0) as usize][(n / 2) * 8 + i * 2..][..2].copy_from_slice(&u16::to_le_bytes(*v));
            }
        }
    }
    // (Blargg's try every instruction, that one too.)
    let whole = t.suite == "Blargg";
    let run = |c: &mut Console, seconds: f64| {
        let end = c.board.now + (seconds * 8_388_608.0) as u64;
        while c.board.now < end {
            c.step();
            c.board.apu.output.clear();
            if !whole && matches!(c.cpu.event, Event::Breakpoint | Event::Locked) {
                return true;
            }
        }
        false
    };
    match &t.way {
        Way::Registers => {
            let done = run(&mut c, 125.0);
            let r = [c.cpu.b, c.cpu.c, c.cpu.d, c.cpu.e, c.cpu.h, c.cpu.l];
            if r == [3, 5, 8, 13, 21, 34] { Ok(()) } else { Err(format!("{}{r:02X?}", if done { "" } else { "never finished " })) }
        }
        Way::Micro => {
            run(&mut c, if t.name.contains("is_if_set") { 0.4 } else { 0.1 });
            if c.board.high[2] == 1 { Ok(()) } else { Err(format!("got {:02X}, wanted {:02X}", c.board.high[0], c.board.high[1])) }
        }
        Way::Picture(p, seconds) => {
            if *seconds == 0.0 { fifteen(&mut c) } else {
                run(&mut c, *seconds);
                // (The picture that's being drawn as it finishes is the one.)
                let n = c.board.ppu.frame_number + 1;
                while c.board.ppu.frame_number < n {
                    c.step();
                }
            }
            c.board.compose();
            let (w, want) = decode(p);
            let gambatte = t.suite == "Gambatte" && t.model == Model::Color;
            let got: Vec<u32> = if gambatte {
                c.board.ppu.shown.iter().map(|v| { let (r, g, b) = (*v as u32 & 31, *v as u32 >> 5 & 31, *v as u32 >> 10 & 31); 0xFF00_0000 | (r * 3 + g * 2 + b * 11) / 2 << 16 | (g * 3 + b) * 2 << 8 | (r * 13 + g * 2 + b) / 2 }).collect()
            } else {
                c.board.frame.pixels.clone()
            };
            let wrong = got.iter().zip(&want).filter(|(a, b)| a != b).count();
            if let Ok(d) = std::env::var("PICTURES") {
                let name = format!("{d}/{}-{}", t.name.replace('/', "_"), t.model.key());
                std::fs::write(format!("{name}-got.png"), boy_core::png::encode(&got, w, 1, 1)).unwrap();
                std::fs::write(format!("{name}-want.png"), boy_core::png::encode(&want, w, 1, 1)).unwrap();
            }
            if wrong == 0 { Ok(()) } else {
                let i = got.iter().zip(&want).position(|(a, b)| a != b).unwrap();
                Err(format!("{wrong} dots differ, the first at {}, {}", i % w, i / w))
            }
        }
        Way::Digits(want) => {
            fifteen(&mut c);
            let got: String = (0..want.len()).map(|n| { let g = glyph(&c, n); GLYPHS.iter().position(|x| *x == g).map_or('?', |i| char::from_digit(i as u32, 16).unwrap().to_ascii_uppercase()) }).collect();
            if got == want.to_uppercase() { Ok(()) } else {
                if std::env::var("GLYPHS").is_ok() {
                    (0..want.len()).for_each(|n| println!("glyph {} {:#018x}", &want[n..n + 1], glyph(&c, n)));
                }
                Err(format!("got {got}, wanted {want}"))
            }
        }
        Way::Sound(want) => {
            fifteen(&mut c);
            c.board.apu.output.clear();
            (0..2).for_each(|_| { c.run(u64::MAX); });
            c.settle();
            let o = &c.board.apu.output;
            let any = o.iter().max().unwrap() - o.iter().min().unwrap() > 4;
            if any == *want { Ok(()) } else { Err(format!("sound: {any}")) }
        }
    }
}
/// Some of these draw with what a real console's boot ROM leaves in video memory, which ours doesn't: what's in the program's own header, twice the size, and a letter in a ring.
fn left_behind(c: &mut Console) {
    let twice = |n: u8| (0..4).fold(0u8, |v, i| v | (n >> i & 1) * 3 << (i * 2));
    let header = c.board.cart.rom[0x104..0x134].to_vec();
    let v = &mut c.board.ppu.vram;
    for (i, n) in header.iter().flat_map(|b| [b >> 4, b & 15]).enumerate() {
        (v[0x10 + i * 4], v[0x12 + i * 4]) = (twice(n), twice(n));
    }
    for (i, b) in [0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C].into_iter().enumerate() {
        v[0x190 + i * 2] = b;
    }
    for i in 0..12 {
        (v[0x1904 + i], v[0x1924 + i]) = (i as u8 + 1, i as u8 + 13);
    }
    v[0x1910] = 0x19;
}
/// Gambatte's finish in fifteen frames' time.
fn fifteen(c: &mut Console) {
    let end = c.board.now + 15 * 70224 * 2;
    while c.board.now < end {
        c.step();
    }
    let n = c.board.ppu.frame_number + 1;
    while c.board.ppu.frame_number < n {
        c.step();
    }
}

#[test]
fn public_suites() {
    let Ok(root) = std::env::var("MACBOY_TEST_ROMS") else { return };
    let only = std::env::var("ONLY").unwrap_or_default();
    let verbose = std::env::var("VERBOSE").is_ok();
    let all: Vec<Case> = cases(Path::new(&root)).into_iter().filter(|c| format!("{} {}", c.suite, c.name).contains(&only)).collect();
    let next = Mutex::new(0);
    let done = Mutex::new(BTreeMap::<&str, (u32, Vec<String>)>::new());
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| loop {
                let i = { let mut n = next.lock().unwrap(); *n += 1; *n - 1 };
                let Some(t) = all.get(i) else { break };
                let r = check(t);
                let mut d = done.lock().unwrap();
                let e = d.entry(t.suite).or_default();
                e.0 += 1;
                let name = format!("{} ({})", t.name, t.model.key());
                if let Err(why) = r {
                    if verbose {
                        println!("  {name}: {why}");
                    }
                    e.1.push(name);
                }
            });
        }
    });
    let known: Vec<&str> = include_str!("known.txt").lines().collect();
    let mut new = vec![];
    for (suite, (total, mut wrong)) in done.into_inner().unwrap() {
        wrong.sort();
        println!("{suite}: {} of {total}", total as usize - wrong.len());
        if let Ok(p) = std::env::var("WRITE_KNOWN") {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap();
            wrong.iter().for_each(|w| writeln!(f, "{w}").unwrap());
        }
        new.extend(wrong.into_iter().filter(|w| !known.contains(&w.as_str())));
    }
    assert!(new.is_empty(), "{} are wrong that weren’t: {:#?}", new.len(), &new[..new.len().min(30)]);
}
