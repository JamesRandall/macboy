//! A console with its debugger, its last minute, and its symbols: what an
//! app, an agent or the command line drives. Anything that isn't needed
//! every frame is a named command, in and out as JSON.

use crate::board::{BUTTONS, HZ};
use crate::boot::{self, SCHEMES};
use crate::cart::Cart;
use crate::console::{Console, Setup, Stop, MODELS};
use crate::debug::{self, Breakpoint, Debugger, Goal, Kind, Reason, View, KINDS, SOURCES};
use crate::rewind::{Input, Rewinder};
use crate::symbols::Symbols;
use crate::{asm, camera, disasm, expr, inspect, names, place, png};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Kept {
    state: Vec<u8>,
    at: u64,
}

pub struct Session {
    pub console: Console,
    pub debug: Debugger,
    pub rewind: Rewinder,
    pub symbols: Symbols,
    snapshots: BTreeMap<String, Kept>,
    path: PathBuf,
    /// The names of what's in a program that was assembled, which come back if symbols are cleared.
    source: Option<asm::Program>,
}

type Answer = Result<Value, String>;

/// Whether a file's a program to be assembled, by its name.
fn is_source(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["asm", "s", "z80"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}
/// A program from its source: where each part of it went, and the cartridge.
fn build(p: &Path) -> Result<(asm::Program, Cart), String> {
    let made = asm::assemble_file(p, &expr::Nothing)?;
    let mut cart = Cart::new(&made.rom()?)?;
    cart.title = if made.title.is_empty() { p.file_stem().unwrap_or_default().to_string_lossy().into() } else { made.title.clone() };
    Ok((made, cart))
}
fn choice<T: Copy>(a: &Value, key: &str, from: &[(&str, T)]) -> Result<T, String> {
    let k = a[key].as_str().filter(|r| !r.is_empty()).unwrap_or(from[0].0);
    from.iter().find(|x| x.0 == k).map(|x| x.1).ok_or_else(|| format!("“{k}” isn’t one it can be: it’s {}.", from.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))
}

impl Session {
    /// From a description: a ROM or a program's source at `path`; a `model`: "auto", "dmg", "pocket", "super" or "color"; any `boots`, which are
    /// consoles' own boot ROMs; whether to see the `opening`; the `time` for cartridges with clocks; which `scheme` of colours a grey game has on
    /// a Color; whether there's a `printer`; and whether to show a Super Game Boy's `border`.
    pub fn new(a: &Value) -> Result<Session, String> {
        let path = PathBuf::from(text(a, "path")?);
        let mut setup = Setup { model: choice(a, "model", &MODELS)?, opening: flag(a, "opening"), printer: flag(a, "printer"), border: a["border"].as_bool().unwrap_or(true), ..Setup::default() };
        if let Some(t) = a["time"].as_i64() {
            setup.time = t;
        }
        if let Some(s) = a["scheme"].as_str().filter(|s| !s.is_empty() && *s != "auto") {
            setup.scheme = Some(SCHEMES.iter().position(|x| x.name.eq_ignore_ascii_case(s)).ok_or(format!("There are no colours called “{s}”: they’re {}.", SCHEMES.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")))?);
        }
        for f in a["boots"].as_array().into_iter().flatten().filter_map(|f| f.as_str()) {
            let b = std::fs::read(f).map_err(|e| format!("The boot ROM can’t be read: {e}."))?;
            if boot::which(&b).is_none() {
                return Err("That isn’t a Game Boy’s boot ROM: they’re 256 bytes, or 2,304 for a Color’s.".into());
            }
            setup.boots.push(b.into());
        }
        let (cart, source) = if is_source(&path) {
            let (p, cart) = build(&path)?;
            (cart, Some(p))
        } else {
            (Cart::open(&path)?, None)
        };
        let console = Console::new(Arc::new(cart), setup);
        let mut s = Session { symbols: Symbols::default(), console, debug: Debugger::default(), rewind: Rewinder::default(), snapshots: BTreeMap::new(), path, source };
        s.names();
        if s.source.is_none() {
            // Symbols that are beside it, called what it's called.
            for e in ["sym", "noi", "map"] {
                let f = s.path.with_extension(e);
                if f.is_file() && s.symbols.load(&f).is_ok() {
                    break;
                }
            }
        }
        s.shades(a);
        Ok(s)
    }
    /// The names in its source, if that's what it came from.
    fn names(&mut self) {
        if let Some(p) = &self.source {
            self.symbols.take(p);
        }
    }
    /// What the four greys look like: $RRGGBB, lightest first.
    fn shades(&mut self, a: &Value) {
        if let Some(l) = a["shades"].as_array().filter(|l| l.len() == 4) {
            let b = &mut self.console.board;
            for (to, v) in b.shades.iter_mut().zip(l) {
                let v = v.as_u64().unwrap_or(0) as u32;
                *to = 0xFF00_0000 | (v & 0xFF) << 16 | v & 0xFF00 | v >> 16 & 0xFF;
            }
            b.compose();
        }
    }

    /// Runs for up to so many clocks, or until a frame ends or the debugger stops it.
    pub fn run(&mut self, clocks: u64) -> Stop {
        let c = &mut self.console;
        self.rewind.truncate(c.board.now);
        self.rewind.capture_if_due(c);
        let target = c.board.now + clocks;
        let stop = if self.debug.active() {
            let stop = self.debug.run(c, target, &self.symbols);
            if stop == Stop::Debugger {
                // Going on from here doesn't stop here again.
                self.debug.pass = c.board.now;
            }
            stop
        } else {
            c.run(target)
        };
        c.settle();
        for m in std::mem::take(&mut c.board.messages) {
            self.debug.write_log(c.board.now, m);
        }
        if stop == Stop::Debugger {
            c.board.compose();
        }
        stop
    }

    /// Which buttons are down: the second player's above the first's.
    pub fn input(&mut self, buttons: u16) {
        let t = &self.console.board.mapper.tilt;
        let tilt = (t.x, t.y);
        self.rewind.input(&mut self.console, Input { at: 0, buttons, tilt });
    }
    /// Which way up it's held, where 16384 is on its side.
    pub fn tilt(&mut self, x: i16, y: i16) {
        let buttons = self.console.board.buttons;
        self.rewind.input(&mut self.console, Input { at: 0, buttons, tilt: (x, y) });
    }

    /// Something from outside changed the machine: the past before it still leads up to it, but doesn't lead past it.
    fn changed(&mut self) {
        self.rewind.truncate(self.console.board.now);
        self.rewind.capture(&mut self.console, true);
        self.debug.refresh(&mut self.console.board);
    }
    /// It's a different machine now: there's no past.
    fn restarted(&mut self) {
        self.rewind.reset();
        self.debug.goal = None;
        self.debug.pass = u64::MAX;
        self.debug.trace.clear();
        self.debug.refresh(&mut self.console.board);
    }

    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        // (What's held down now matters more than what was.)
        let was = self.console.board.buttons;
        self.console.load_state(data)?;
        self.console.board.press(was);
        self.restarted();
        Ok(())
    }

    /// What the cartridge keeps, clock and all: none if it hasn't a battery.
    pub fn ram(&mut self) -> Vec<u8> {
        let c = &mut self.console;
        if !c.board.cart.battery {
            return vec![];
        }
        let (now, time) = (c.board.now, c.time());
        c.board.mapper.kept(now, time)
    }
    /// Puts back what was saved. Best before it's run.
    pub fn load_ram(&mut self, d: &[u8]) -> bool {
        let c = &mut self.console;
        let (now, time) = (c.board.now, c.time());
        let ok = c.board.mapper.load(d, now, time);
        if ok {
            self.changed();
        }
        ok
    }

    pub fn peek(&self, a: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            *b = self.console.board.peek8(debug::along(a, i as u32));
        }
    }

    // MARK: Going back

    /// Steps back one instruction.
    fn back(&mut self) -> bool {
        let now = self.console.board.now;
        let Some(from) = self.rewind.before(now) else { return false };
        let mut last = None;
        let mut ran = u64::MAX;
        self.rewind.replay(&mut self.console, from, |c| {
            let there = c.board.now >= now;
            // (Not every moment of a wait.)
            if !there && c.cpu.instructions + c.cpu.interrupts != ran {
                ran = c.cpu.instructions + c.cpu.interrupts;
                last = Some(c.board.now);
            }
            there
        });
        match last {
            Some(at) => self.go_to(at),
            None => self.go_to(now) && false,
        }
    }

    fn go_to(&mut self, at: u64) -> bool {
        let ok = self.rewind.go_to(&mut self.console, at);
        if ok {
            self.debug.pass = self.console.board.now;
            self.debug.goal = None;
            self.debug.refresh(&mut self.console.board);
        }
        ok
    }

    /// Runs backwards to the last time a breakpoint would have stopped it.
    fn reverse_continue(&mut self) -> Option<Reason> {
        let now = self.console.board.now;
        let mut end = now;
        while let Some(from) = self.rewind.before(end) {
            let mut found = None;
            let (debug, symbols) = (&self.debug, &self.symbols);
            let mut was = 0;
            self.rewind.replay(&mut self.console, from, |c| {
                if c.board.now >= end {
                    return true;
                }
                if let Some(hit) = debug.would_stop(c, symbols, was) {
                    found = Some((c.board.now, hit));
                }
                was = c.pc();
                false
            });
            if let Some((at, (id, text))) = found {
                self.go_to(at);
                return Some(Reason { kind: "breakpoint".into(), text, breakpoint: Some(id) });
            }
            end = self.rewind.snapshots[from].at;
        }
        self.go_to(now);
        None
    }

    // MARK: Commands

    pub fn command(&mut self, name: &str, a: &Value) -> Answer {
        let c = &mut self.console;
        match name {
            "status" => Ok(self.status()),
            "registers" => Ok(inspect::registers(c)),
            "hardware" => Ok(inspect::hardware(c)),
            "sprites" => Ok(inspect::sprites(c)),
            "cartridge" => Ok(self.cartridge()),
            "set_register" => {
                let v = self.number(a, "value")?;
                let n = text(a, "name")?;
                if !debug::set_register(&mut self.console, n, v) {
                    return Err(format!("There’s no register called “{n}”."));
                }
                self.changed();
                Ok(json!({"name": n, "value": v}))
            }
            "peek" => {
                let at = self.number(a, "address")?;
                let n = (self.number_or(a, "length", 256)? as usize).min(1 << 20);
                let mut b = vec![0; n];
                self.peek_in(a["space"].as_str().unwrap_or("cpu"), at, &mut b)?;
                Ok(json!({"address": at, "hex": hex(&b)}))
            }
            "poke" => {
                let at = self.number(a, "address")?;
                let b = self.bytes(a)?;
                self.poke_in(a["space"].as_str().unwrap_or("cpu"), at, &b)?;
                Ok(json!({"address": at, "written": b.len()}))
            }
            "memories" => Ok(self.sizes()),
            "search" => self.search(a),
            "disassemble" => self.disassemble(a),
            "assemble" => {
                let at = self.where_is(a, "address")?;
                let view = View { c: &self.console, symbols: &self.symbols };
                let p = asm::assemble(text(a, "source")?, "", at, true, &view)?;
                let labels: BTreeMap<&str, u32> = p.labels.iter().map(|l| (l.0.as_str(), l.1)).collect();
                let out: Vec<Value> = p.lines.iter().map(|l| json!({"address": l.address, "hex": hex(&l.bytes), "source": l.source})).collect();
                let write = flag(a, "write");
                if write {
                    let b = &mut self.console.board;
                    if let Some(l) = p.lines.iter().find(|l| !b.is_memory(l.address)) {
                        return Err(format!("There’s no memory at {}.", place::text(l.address)));
                    }
                    for l in &p.lines {
                        for (i, v) in l.bytes.iter().enumerate() {
                            b.poke8(l.address + i as u32, *v);
                        }
                    }
                }
                let bytes: usize = p.lines.iter().map(|l| l.bytes.len()).sum();
                let answer = json!({"lines": out, "labels": labels, "bytes": bytes, "written": write});
                if write {
                    self.changed();
                }
                Ok(answer)
            }
            "evaluate" => {
                let v = expr::eval(text(a, "expression")?, &View { c, symbols: &self.symbols })? as u32;
                Ok(json!({"value": v, "signed": v as i32, "symbol": self.symbols.describe(v)}))
            }
            "call_stack" => {
                let frames = debug::call_stack(c);
                Ok(frames.iter().map(|f| {
                    let l = self.symbols.line(f.pc);
                    json!({"pc": f.pc, "function": f.function, "sp": f.sp, "name": self.symbols.describe(f.pc), "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
                }).collect())
            }
            "breakpoints" => Ok(self.debug.breakpoints.iter().map(|b| self.describe(b)).collect()),
            "add_breakpoint" => self.add_breakpoint(a),
            "update_breakpoint" => {
                let id = a["id"].as_u64().ok_or("Which one? It needs an “id”.")? as u32;
                self.check(a)?;
                let b = self.debug.breakpoints.iter_mut().find(|b| b.id == id).ok_or(format!("There’s no breakpoint {id}."))?;
                set(b, a);
                self.debug.refresh(&mut self.console.board);
                let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
                Ok(self.describe(b))
            }
            "delete_breakpoint" => {
                let before = self.debug.breakpoints.len();
                match a["id"].as_u64() {
                    Some(id) => self.debug.breakpoints.retain(|b| b.id != id as u32),
                    None if flag(a, "all") => self.debug.breakpoints.clear(),
                    None => return Err("Which one? It needs an “id”, or “all”.".into()),
                }
                self.debug.refresh(&mut self.console.board);
                Ok(json!({"deleted": before - self.debug.breakpoints.len()}))
            }
            "step" => self.step(a),
            "cancel_step" => {
                self.debug.goal = None;
                Ok(Value::Null)
            }
            "stop_reason" => Ok(self.debug.reason.as_ref().map_or(Value::Null, reason)),
            "back" => {
                let n = self.number_or(a, "count", 1)?.clamp(1, 1000);
                let mut done = 0;
                while done < n && self.back() {
                    done += 1;
                }
                if done == 0 {
                    return Err("There’s nothing further back.".into());
                }
                Ok(self.place())
            }
            "reverse_continue" => match self.reverse_continue() {
                Some(r) => {
                    let mut p = self.place();
                    p["reason"] = reason(&r);
                    Ok(p)
                }
                None => Err("None of the breakpoints was met in the time there is to go back over.".into()),
            },
            "rewind" => {
                let s = a["seconds"].as_f64().unwrap_or(1.0).max(0.0);
                let at = c.board.now.saturating_sub((s * HZ as f64) as u64);
                let at = at.max(self.rewind.oldest().ok_or("There’s nothing to go back to.")?);
                self.go_to(at);
                Ok(self.place())
            }
            "go_to" => {
                let at = a["at"].as_u64().ok_or("It needs a time, “at”.")?;
                if !self.go_to(at) {
                    return Err("That’s too long ago.".into());
                }
                Ok(self.place())
            }
            "timeline" => {
                let s: Vec<u64> = self.rewind.snapshots.iter().map(|s| s.at).collect();
                Ok(json!({"now": c.board.now, "snapshots": s, "bytes": self.rewind.bytes(), "hz": HZ}))
            }
            "trace" => self.trace(a),
            "profile" => self.profile(a),
            "log" => {
                let since = a["since"].as_u64().unwrap_or(0);
                let hz = HZ as f64;
                let lines: Vec<Value> = self.debug.log.iter().filter(|l| l.number > since).map(|l| json!({"number": l.number, "seconds": l.at as f64 / hz, "text": l.text})).collect();
                Ok(json!({"lines": lines, "last": self.debug.log_total}))
            }
            "clear_log" => {
                self.debug.log.clear();
                Ok(Value::Null)
            }
            "load_symbols" => {
                if flag(a, "replace") {
                    self.symbols.clear();
                }
                let symbols = self.symbols.load(Path::new(text(a, "path")?))?;
                Ok(json!({"symbols": symbols, "total": self.symbols.len(), "files": self.symbols.files.len()}))
            }
            "clear_symbols" => {
                self.symbols.clear();
                self.names();
                Ok(Value::Null)
            }
            "add_symbol" => {
                let at = self.where_is(a, "address")?;
                self.symbols.add(text(a, "name")?, at);
                Ok(json!({"address": at}))
            }
            "find_symbols" => {
                let max = self.number_or(a, "max", 100)? as usize;
                let found = self.symbols.search(a["text"].as_str().unwrap_or(""), max);
                Ok(found.iter().map(|s| json!({"name": s.0, "address": s.1})).collect())
            }
            "source_line" => {
                let at = self.where_is(a, "address")?;
                Ok(self.symbols.line(at).map_or(Value::Null, |(f, l)| json!({"file": f, "line": l})))
            }
            "line_address" => {
                let l = self.symbols.line_address(text(a, "file")?, self.number(a, "line")?);
                Ok(l.map_or(Value::Null, |(at, line)| json!({"address": at, "line": line})))
            }
            "source_files" => Ok(json!(self.symbols.files)),
            "power_cycle" => {
                c.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "reset" => {
                c.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "options" => {
                if let Some(v) = a["rewind"].as_bool() {
                    self.rewind.enabled = v;
                    if !v {
                        self.rewind.reset();
                    }
                }
                if let Some(v) = a["mutedVoices"].as_u64() {
                    c.board.apu.muted = v as u8 & 15;
                }
                if let Some(v) = a["hiddenLayers"].as_u64() {
                    c.board.ppu.hidden = v as u8 & 7;
                }
                if let Some(v) = a["logPicture"].as_bool() {
                    c.board.ppu.log = v;
                }
                if let Some(v) = a["border"].as_bool() {
                    c.board.border = v;
                    c.board.compose();
                }
                self.shades(a);
                let b = &self.console.board;
                Ok(json!({"rewind": self.rewind.enabled, "mutedVoices": b.apu.muted, "hiddenLayers": b.ppu.hidden, "logPicture": b.ppu.log, "border": b.border}))
            }
            // What was written to the picture's registers in the last frame, and where the beam was.
            "picture_log" => {
                let p = &mut c.board.ppu;
                if !p.log {
                    p.log = true;
                    return Ok(json!({"on": true, "changes": []}));
                }
                let max = a["max"].as_u64().unwrap_or(2000) as usize;
                let v: Vec<Value> = p.changes.iter().take(max).map(|x| { let r = 0xFF00 | x.register as u32; json!({"line": x.line, "dot": x.dot, "register": r, "name": names::hardware(r), "value": x.value}) }).collect();
                Ok(json!({"on": true, "changes": v, "total": p.changes.len()}))
            }
            "save_picture" => {
                let (w, _, px) = inspect::picture(c, a["what"].as_str().unwrap_or("screen"), a)?;
                std::fs::write(text(a, "path")?, png::encode(&px, w, 1, 1)).map_err(|e| e.to_string())?;
                Ok(json!({"width": w, "height": px.len() / w.max(1)}))
            }
            "keep" => {
                let n = a["name"].as_str().unwrap_or("snapshot").to_string();
                self.snapshots.insert(n.clone(), Kept { state: c.save_state(), at: c.board.now });
                Ok(json!({"name": n, "seconds": self.console.seconds()}))
            }
            "restore" => {
                let n = a["name"].as_str().unwrap_or("snapshot");
                let state = self.snapshots.get(n).ok_or(format!("There’s no snapshot called “{n}”."))?.state.clone();
                self.load_state(&state)?;
                Ok(self.place())
            }
            "snapshots" => {
                let hz = HZ as f64;
                Ok(self.snapshots.iter().map(|(n, k)| json!({"name": n, "seconds": k.at as f64 / hz})).collect())
            }
            "input" => {
                let l: Vec<&str> = a["buttons"].as_array().ok_or("It needs “buttons”: a list of those that are down.")?.iter().filter_map(|b| b.as_str()).collect();
                self.input(crate::console::buttons(&l)?);
                Ok(Value::Null)
            }
            "tilt" => {
                let by = |k: &str| (a[k].as_f64().unwrap_or(0.0).clamp(-1.9, 1.9) * 16384.0) as i16;
                self.tilt(by("x"), by("y"));
                Ok(Value::Null)
            }
            // What the Camera's looking at: how light each of its dots is, from the top left. Nothing puts back what was there.
            "scene" => {
                let cam = c.board.mapper.camera.as_mut().ok_or("There’s no camera in this cartridge.")?;
                cam.scene = match a["hex"].as_str() {
                    Some(h) => unhex(h).filter(|b| b.len() == camera::WIDTH * camera::HEIGHT).ok_or(format!("It needs {} by {} dots, a byte each.", camera::WIDTH, camera::HEIGHT))?,
                    None => camera::Camera::default().scene,
                };
                self.changed();
                Ok(Value::Null)
            }
            // Takes what's been printed.
            "tear_off" => {
                let p = c.board.printer.as_mut().ok_or("There’s no printer.")?;
                let lines = p.paper.len() / 160;
                p.paper.clear();
                self.changed();
                Ok(json!({"lines": lines}))
            }
            "save_ram" => {
                let b = self.ram();
                if b.is_empty() {
                    return Err("There’s nothing in this cartridge that’s kept.".into());
                }
                std::fs::write(text(a, "path")?, &b).map_err(|e| e.to_string())?;
                Ok(json!({"size": b.len()}))
            }
            "load_ram" => {
                let b = std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?;
                if !self.load_ram(&b) {
                    return Err("There’s no memory in this cartridge to put it in.".into());
                }
                Ok(json!({"size": b.len()}))
            }
            "clear_ram" => {
                c.board.mapper = crate::mapper::Mapper::new(&c.board.cart);
                c.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "save_rom" => {
                std::fs::write(text(a, "path")?, &c.board.cart.rom).map_err(|e| e.to_string())?;
                Ok(json!({"size": self.console.board.cart.rom.len()}))
            }
            _ => Err(format!("There’s no “{name}” command.")),
        }
    }

    fn cartridge(&self) -> Value {
        let mut v = inspect::cart(&self.console.board.cart);
        v["path"] = json!(self.path.to_string_lossy());
        v["assembled"] = json!(self.source.is_some());
        v
    }

    fn status(&self) -> Value {
        let c = &self.console;
        let b = &c.board;
        let pc = c.pc();
        json!({
            "cartridge": self.cartridge(), "seconds": c.seconds(), "cycles": b.now, "frame": b.ppu.frame_number, "pc": pc, "place": self.symbols.describe(pc), "crashed": c.crashed,
            "width": b.frame.width, "height": b.frame.height, "refresh": b.refresh_rate(), "model": b.model.key(), "console": b.model.name(), "doubleSpeed": b.double, "waiting": c.cpu.waiting(), "boot": boot::which(&b.boot).unwrap_or("MacBoy’s own"),
            "breakpoints": self.debug.breakpoints.len(), "symbols": self.symbols.len(), "canRewindSeconds": self.rewind.oldest().map_or(0.0, |o| (b.now.saturating_sub(o)) as f64 / HZ as f64),
        })
    }

    fn instruction(&self, at: u32) -> disasm::Instruction {
        let b = &self.console.board;
        disasm::disassemble(b.full(at), &|a| b.place(a), &|a| b.peek8(a), &|a| self.symbols.label(a))
    }

    /// Where it's stopped, for the ends of steps.
    fn place(&self) -> Value {
        let c = &self.console;
        let pc = c.pc();
        let l = self.symbols.line(pc);
        json!({"pc": pc, "place": self.symbols.describe(pc), "instruction": self.instruction(pc).text, "seconds": c.seconds(), "cycles": c.board.now, "frame": c.board.ppu.frame_number, "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
    }

    /// A number, or an expression that makes one.
    fn number(&self, a: &Value, key: &str) -> Result<u32, String> {
        match &a[key] {
            Value::Number(n) => n.as_i64().map(|v| v as u32).ok_or(format!("“{key}” should be a whole number.")),
            Value::String(s) => Ok(expr::eval(s, &View { c: &self.console, symbols: &self.symbols })? as u32),
            _ => Err(format!("It needs “{key}”.")),
        }
    }
    fn number_or(&self, a: &Value, key: &str, or: u32) -> Result<u32, String> {
        if a[key].is_null() { Ok(or) } else { self.number(a, key) }
    }

    /// An address, with the bank it's in: what the processor sees there now, if it doesn't say.
    fn where_is(&self, a: &Value, key: &str) -> Result<u32, String> {
        let v = self.number(a, key)?;
        Ok(self.full(v))
    }
    fn full(&self, v: u32) -> u32 {
        self.console.board.full(v)
    }

    /// Bytes as `hex`, `text`, or a `value` of a `size`.
    fn bytes(&self, a: &Value) -> Result<Vec<u8>, String> {
        if let Some(h) = a["hex"].as_str() {
            return unhex(h).ok_or("That isn’t hex bytes.".into());
        }
        if let Some(t) = a["text"].as_str() {
            return Ok(t.as_bytes().to_vec());
        }
        let v = self.number(a, "value").map_err(|_| "It needs “hex”, “text” or a “value”.")?;
        let n = self.number_or(a, "size", if v > 0xFFFF { 4 } else if v > 0xFF { 2 } else { 1 })?;
        if !(1..=4).contains(&n) {
            return Err("The size can be 1 to 4 bytes.".into());
        }
        Ok(v.to_le_bytes()[..n as usize].to_vec())
    }

    /// Reads one of the machine's memories: they're not all where the processor can see them.
    fn peek_in(&self, space: &str, at: u32, out: &mut [u8]) -> Result<(), String> {
        let b = &self.console.board;
        let from = |d: &[u8], out: &mut [u8]| out.iter_mut().enumerate().for_each(|(i, o)| *o = d.get(at as usize + i).copied().unwrap_or(0));
        match space {
            "cpu" => self.peek(at, out),
            "rom" => from(&b.cart.rom, out),
            "vram" => from(&b.ppu.vram[..], out),
            "sram" => from(&b.mapper.ram, out),
            "wram" => from(&b.wram[..], out),
            "oam" => from(&b.ppu.oam, out),
            "hram" => from(&b.high, out),
            "palette" => from(&b.ppu.palettes.concat(), out),
            "wave" => from(&b.apu.wave, out),
            _ => return Err(format!("“{space}” isn’t one of its memories: they’re {}.", SPACES.join(", "))),
        }
        Ok(())
    }
    /// How big each of its memories is: none at all for ones it hasn't got.
    fn sizes(&self) -> Value {
        let b = &self.console.board;
        let c = b.model.cgb();
        json!({"cpu": 0x1_0000, "rom": b.cart.rom.len(), "vram": if c { 0x4000 } else { 0x2000 }, "sram": b.mapper.ram.len(), "wram": if c { 0x8000 } else { 0x2000 }, "oam": 160, "hram": 127, "palette": if c { 128 } else { 0 }, "wave": 16})
    }
    fn poke_in(&mut self, space: &str, at: u32, d: &[u8]) -> Result<(), String> {
        if space == "cpu" {
            return if self.write(at, d) { Ok(()) } else { Err("There’s no memory there that can be changed.".into()) };
        }
        let size = self.sizes()[space].as_u64().ok_or_else(|| format!("“{space}” isn’t one of its memories: they’re {}.", SPACES.join(", ")))? as usize;
        let at = at as usize;
        if at + d.len() > size {
            return Err(if size == 0 { "This machine hasn’t any of that.".into() } else { format!("That’s past the end: there are {size} bytes.") });
        }
        let b = &mut self.console.board;
        for (i, v) in d.iter().enumerate().map(|(i, v)| (at + i, *v)) {
            match space {
                "rom" => Arc::make_mut(&mut b.cart).rom[i] = v,
                "vram" => b.ppu.vram[i] = v,
                "sram" => (b.mapper.ram[i], b.mapper.written) = (v, true),
                "wram" => b.wram[i] = v,
                "oam" => b.ppu.oam[i] = v,
                "hram" => b.high[i] = v,
                "palette" => b.ppu.palettes[i / 64][i % 64] = v,
                _ => b.apu.wave[i] = v,
            }
        }
        self.changed();
        Ok(())
    }

    pub fn write(&mut self, at: u32, b: &[u8]) -> bool {
        let ok = b.iter().enumerate().all(|(i, v)| {
            self.console.board.poke8(debug::along(at, i as u32), *v)
        });
        self.changed();
        ok
    }

    /// Looks through all the memory that can change.
    fn search(&self, a: &Value) -> Answer {
        let want = self.bytes(a)?;
        if want.is_empty() {
            return Err("What for?".into());
        }
        let max = self.number_or(a, "max", 100)? as usize;
        let b = &self.console.board;
        let mut found: Vec<u32> = Vec::new();
        if let Some(l) = a["within"].as_array() {
            // Narrowing down an earlier search.
            found.extend(l.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).filter(|x| want.iter().enumerate().all(|(i, w)| b.peek8(debug::along(*x, i as u32)) == *w)));
        } else {
            let pages = |d: &[u8], size: usize| d.len() / size;
            let wram = if b.model.cgb() { 8 } else { 2 };
            let mut look = |d: &[u8], bank: usize, from: usize| {
                for i in 0..(d.len() + 1).saturating_sub(want.len()) {
                    if d[i] == want[0] && d[i..i + want.len()] == want[..] {
                        found.push(place::new(bank as u16, (from + i) as u16));
                    }
                }
            };
            for n in 0..wram {
                look(&b.wram[n * 0x1000..][..0x1000], n, if n == 0 { 0xC000 } else { 0xD000 });
            }
            look(&b.high, 0, 0xFF80);
            for n in 0..pages(&b.mapper.ram, 0x2000).max(!b.mapper.ram.is_empty() as usize) {
                let from = n * 0x2000;
                look(&b.mapper.ram[from..(from + 0x2000).min(b.mapper.ram.len())], n, 0xA000);
            }
            look(&b.ppu.oam, 0, 0xFE00);
            for n in 0..=b.model.cgb() as usize {
                look(&b.ppu.vram[n * 0x2000..][..0x2000], n, 0x8000);
            }
        }
        let total = found.len();
        found.truncate(max);
        Ok(json!({"addresses": found, "total": total}))
    }

    fn disassemble(&self, a: &Value) -> Answer {
        let c = &self.console;
        let pc = c.pc();
        let target = if a["address"].is_null() { pc } else { self.where_is(a, "address")? };
        let mut at = target;
        let before = self.number_or(a, "before", 0)?.min(4096) as usize;
        let count = self.number_or(a, "count", 32)?.min(4096) as usize;
        if before > 0 {
            // Instructions are of any length: start well before, and it falls into step. From wherever comes out right, that is, if any does.
            let far = (before as u32 * 3 + 10).min(target & 0x3FFF);
            let mut best: Vec<u32> = vec![];
            for off in 0..3.min(far + 1) {
                let (mut starts, mut q) = (vec![], target - far + off);
                while q < target {
                    starts.push(q);
                    q += self.instruction(q).length();
                }
                if q == target || best.is_empty() {
                    best = starts;
                }
                if q == target {
                    break;
                }
            }
            at = best[best.len().saturating_sub(before)..].first().copied().unwrap_or(at);
        }
        let mut last = None;
        let mut out: Vec<Value> = vec![];
        for _ in 0..count {
            let i = self.instruction(at);
            let (mut n, mut text) = (i.bytes.len(), i.text.clone());
            // (If it never fell into step, make it. And what isn't memory isn't instructions.)
            let short = target.wrapping_sub(at) as usize;
            if at < target && short < n {
                n = short;
                text = format!("db    {}", i.bytes[..n].iter().map(|b| format!("${b:02X}")).collect::<Vec<_>>().join(","));
            }
            if !c.board.is_memory(at) {
                (n, text) = (1, "—".into());
            }
            let current = at == pc;
            let mut v = json!({"address": at, "hex": spaced(&i.bytes[..n]), "current": current, "text": text});
            if let Some(s) = self.symbols.exact(at) {
                v["symbol"] = json!(s);
            }
            if let Some(l) = self.symbols.line(at) {
                if last != Some(l) {
                    v["file"] = json!(l.0);
                    v["line"] = json!(l.1);
                }
                last = Some(l);
            }
            if let Some(t) = i.target {
                v["target"] = json!(t);
            }
            let here = c.board.canonical(at);
            if let Some(b) = self.debug.breakpoints.iter().find(|b| b.kind == Kind::Execute && here.wrapping_sub(c.board.canonical(b.address)) < b.length) {
                v["breakpoint"] = json!(b.id);
                v["breakpointEnabled"] = json!(b.enabled);
            }
            if let Some(p) = self.debug.profile.get(&at) {
                v["count"] = json!(p.1);
                v["cycles"] = json!(p.0 / 8);
            }
            if current {
                if let Some(a) = disasm::address(&c.cpu, &|a| c.board.peek8(a as u32)) {
                    let a = c.board.place(a);
                    v["note"] = json!(format!("{} = ${:02X}", self.symbols.name(a), c.board.peek8(a)));
                }
            }
            out.push(v);
            // (On into whatever's after it only if that's what would be there.)
            let next = place::logical(at).wrapping_add(n as u16);
            at = if next & 0x0FFF < n as u16 { c.board.place(next) } else { debug::along(at, n as u32) };
        }
        Ok(json!(out))
    }

    /// Conditions are tried once, so mistakes show now and not later.
    fn check(&self, a: &Value) -> Result<(), String> {
        match a["condition"].as_str() {
            Some(s) if !s.is_empty() => {
                let r = expr::eval(s, &View { c: &self.console, symbols: &self.symbols });
                r.map(|_| ()).or_else(|e| if e.contains("zero") { Ok(()) } else { Err(e) })
            }
            _ => Ok(()),
        }
    }

    fn add_breakpoint(&mut self, a: &Value) -> Answer {
        let k = a["kind"].as_str().unwrap_or("execute");
        let kind = KINDS.iter().find(|x| x.0 == k).map(|x| x.1).ok_or(format!("“{k}” isn’t a kind of breakpoint: {}.", KINDS.map(|k| k.0).join(", ")))?;
        self.check(a)?;
        let address = match kind {
            Kind::Crash | Kind::Program => 0,
            Kind::Interrupt => match a["source"].as_str() {
                Some(s) if !s.is_empty() => SOURCES.iter().position(|x| x.eq_ignore_ascii_case(s)).map(|i| i as u32).ok_or(format!("“{s}” isn’t an interrupt: it’s vblank, stat, timer, serial, joypad or any."))?,
                _ => self.number_or(a, "address", 0)?.min(5),
            },
            Kind::Scanline => self.number(a, "address")?,
            _ => match (a["file"].as_str(), a["line"].as_u64()) {
                (Some(f), Some(l)) => self.symbols.line_address(f, l as u32).ok_or(format!("No code came from line {l} of {f}."))?.0,
                _ => self.where_is(a, "address")?,
            },
        };
        if kind == Kind::Execute && !self.console.board.is_memory(address) {
            return Err(format!("No code can run at {}.", place::text(address)));
        }
        let length = self.number_or(a, "length", 1)?;
        let id = {
            let b = self.debug.add(kind, address, length);
            set(b, a);
            b.id
        };
        self.debug.refresh(&mut self.console.board);
        let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
        Ok(self.describe(b))
    }

    fn describe(&self, b: &Breakpoint) -> Value {
        let kind = KINDS.iter().find(|k| k.1 == b.kind).unwrap().0;
        let place = match b.kind {
            Kind::Interrupt if b.address == 0 => "any interrupt".into(),
            Kind::Interrupt => ["", "the vertical blank’s interrupt", "the LCD’s interrupt (STAT)", "the timer’s interrupt", "the serial interrupt", "the buttons’ interrupt"][b.address.min(5) as usize].into(),
            Kind::Crash => "something that isn’t an instruction".into(),
            Kind::Program => "the program’s own (ld b, b)".into(),
            Kind::Scanline => format!("line {} of the picture", b.address),
            _ => self.symbols.name(b.address),
        };
        let l = if b.kind == Kind::Execute { self.symbols.line(b.address) } else { None };
        json!({
            "id": b.id, "kind": kind, "address": b.address, "length": b.length, "place": place, "condition": b.condition, "log": b.log, "ignore": b.ignore,
            "hits": b.hits, "enabled": b.enabled, "file": l.map(|l| l.0), "line": l.map(|l| l.1),
        })
    }

    /// Sets what to run to. The machine then has to be run: it stops when it's there.
    fn step(&mut self, a: &Value) -> Answer {
        let c = &self.console;
        let (pc, sp) = (c.pc(), c.cpu.sp);
        let n = self.number_or(a, "count", 1)?.max(1) as u64;
        let line = self.symbols.line(pc).map(|(f, l)| (f.to_string(), l));
        let i = self.instruction(pc);
        let goal = match a["kind"].as_str().unwrap_or("into") {
            "into" => Goal::Instructions(n, c.board.now),
            // (And a loop to itself is gone past.)
            "over" if i.is_call || i.target == Some(pc) => Goal::At { pc: debug::along(pc, i.length()), sp },
            "over" => Goal::Instructions(1, c.board.now),
            "out" => {
                let stack = debug::call_stack(c);
                Goal::Out(stack.get(1).ok_or("It’s not clear where this returns to.")?.sp)
            }
            "frame" => Goal::Frame(c.board.ppu.frame_number + n),
            "scanline" => {
                let line = match a["line"].as_u64() {
                    Some(l) => l as u16,
                    None => c.board.ppu.line + n as u16,
                };
                Goal::Scanline(line % 154, c.board.ppu.frame_number + 3)
            }
            "interrupt" => Goal::Interrupt(c.cpu.interrupts),
            "to" => Goal::At { pc: self.where_is(a, "address")?, sp: 0 },
            k @ ("line" | "line_over") => match line {
                Some((file, line)) => Goal::Line { file, line, over: k == "line_over", away: None },
                None => return self.step(&json!({"kind": if k == "line" { "into" } else { "over" }})),
            },
            k => return Err(format!("“{k}” isn’t a kind of step.")),
        };
        self.debug.goal = Some(goal);
        self.debug.pass = self.console.board.now;
        Ok(Value::Null)
    }

    fn trace(&mut self, a: &Value) -> Answer {
        if let Some(on) = a["on"].as_bool() {
            if on && !self.debug.trace_on {
                self.debug.trace.clear();
            }
            self.debug.trace_on = on;
        }
        let n = self.number_or(a, "count", 100)? as usize;
        let d = &self.debug;
        let lines: Vec<Value> = d.trace.iter().skip(d.trace.len().saturating_sub(n)).map(|t| {
            let from = place::logical(t.pc);
            let see = |a: u16| if (0x4000..0x8000).contains(&a) { place::new(t.bank, a) } else { self.console.board.place(a) };
            let i = disasm::disassemble(t.pc, &see, &|a| t.op[place::logical(a).wrapping_sub(from) as usize % 3], &|a| self.symbols.label(a));
            let [af, bc, de, hl, sp] = t.registers;
            let r = format!("A {:02X}  BC {bc:04X}  DE {de:04X}  HL {hl:04X}  SP {sp:04X}  {}", af >> 8, inspect::flags(af as u8));
            json!({"address": t.pc, "hex": spaced(&i.bytes), "cycle": t.at, "text": i.text, "place": self.symbols.describe(t.pc), "registers": r})
        }).collect();
        Ok(json!({"on": d.trace_on, "lines": lines, "kept": d.trace.len()}))
    }

    fn profile(&mut self, a: &Value) -> Answer {
        if flag(a, "clear") {
            self.debug.profile.clear();
        }
        if let Some(on) = a["on"].as_bool() {
            self.debug.profile_on = on;
        }
        let d = &self.debug;
        let total: u64 = d.profile.values().map(|p| p.0).sum();
        let max = self.number_or(a, "max", 40)? as usize;
        // By routine: each symbol's, or without symbols, each 256 bytes.
        let mut by: BTreeMap<u32, (u64, u64, String)> = BTreeMap::new();
        for (&at, &(n, count)) in &d.profile {
            let (key, name) = match self.symbols.at(at) {
                Some((s, from, _)) => (from, s.to_string()),
                None => (at & !0xFF, place::text(at & !0xFF)),
            };
            let e = by.entry(key).or_insert((0, 0, name));
            e.0 += n;
            e.1 += count as u64;
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let functions: Vec<Value> = v.iter().take(max).map(|(at, (n, count, name))| json!({
            "address": at, "name": name, "cycles": n / 8, "instructions": count, "percent": *n as f64 * 100.0 / total.max(1) as f64,
        })).collect();
        Ok(json!({"on": d.profile_on, "cycles": total / 8, "functions": functions}))
    }
}

pub const SPACES: [&str; 9] = ["cpu", "rom", "vram", "sram", "wram", "oam", "hram", "palette", "wave"];

/// Commands that don't need a machine.
pub fn lone_command(name: &str, a: &Value) -> Answer {
    match name {
        // What a file is: a ROM, or a program's source.
        "look" => {
            let p = Path::new(text(a, "path")?);
            if is_source(p) {
                let mut v = inspect::cart(&build(p)?.1);
                v["assembled"] = json!(true);
                return Ok(v);
            }
            Ok(inspect::cart(&Cart::open(p)?))
        }
        "build" => {
            let (made, cart) = build(Path::new(text(a, "path")?))?;
            std::fs::write(text(a, "to")?, &cart.rom).map_err(|e| e.to_string())?;
            Ok(json!({"size": cart.rom.len(), "labels": made.labels.len()}))
        }
        // Whether a file's a console's boot ROM, and which.
        "boot" => {
            let b = std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?;
            let n = boot::which(&b);
            Ok(json!({"valid": n.is_some(), "name": n.unwrap_or(""), "color": b.len() == boot::SIZES[1]}))
        }
        // The colours a grey game can have on a Color.
        "schemes" => Ok(SCHEMES.iter().map(|s| json!({"name": s.name, "colours": s.colours})).collect()),
        "buttons" => Ok(json!(BUTTONS)),
        _ => Err(format!("There’s no “{name}” command, without a cartridge in.")),
    }
}

fn set(b: &mut Breakpoint, a: &Value) {
    if let Some(s) = a["condition"].as_str() {
        b.condition = s.trim().into();
    }
    if let Some(s) = a["log"].as_str() {
        b.log = s.into();
    }
    if let Some(n) = a["ignore"].as_u64() {
        b.ignore = n as u32;
    }
    if let Some(v) = a["enabled"].as_bool() {
        b.enabled = v;
    }
    if let Some(v) = a["hits"].as_u64() {
        b.hits = v as u32;
    }
}

fn reason(r: &Reason) -> Value {
    json!({"kind": r.kind, "text": r.text, "breakpoint": r.breakpoint})
}
fn text<'a>(a: &'a Value, key: &str) -> Result<&'a str, String> {
    a[key].as_str().ok_or(format!("It needs “{key}”."))
}
fn flag(a: &Value, key: &str) -> bool {
    a[key].as_bool().unwrap_or(false)
}
fn spaced(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let d: Vec<u8> = s.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    (d.len() % 2 == 0).then(|| d.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}
