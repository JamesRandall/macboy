//! The debugger: breakpoints of every sort, stepping, tracing and profiling.
//! None of it changes what the machine does, only when it stops.

use crate::board::{Board, Seen, Watch};
use crate::console::{Console, Stop};
use crate::cpu;
use crate::isa;
use crate::place;
use crate::expr::{self, Scope};
use crate::symbols::Symbols;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Execute,
    Read,
    Write,
    Access,
    /// Any (0), or one more than its bit.
    Interrupt,
    /// It's run something that isn't an instruction, or gone where there's no program: which means it's crashed.
    Crash,
    /// The program asks for it: `ld b, b`, which debuggers agree on.
    Program,
    /// The picture gets to a line.
    Scanline,
}
pub const KINDS: [(&str, Kind); 8] =
    [("execute", Kind::Execute), ("read", Kind::Read), ("write", Kind::Write), ("access", Kind::Access), ("interrupt", Kind::Interrupt), ("crash", Kind::Crash), ("program", Kind::Program), ("scanline", Kind::Scanline)];
/// What an interrupt breakpoint's address means.
pub const SOURCES: [&str; 6] = ["any", "vblank", "stat", "timer", "serial", "joypad"];

#[derive(Clone, Debug)]
pub struct Breakpoint {
    pub id: u32,
    pub kind: Kind,
    pub address: u32,
    pub length: u32,
    /// Only when this is true (if it isn't empty).
    pub condition: String,
    /// Write this to the log, and carry on.
    pub log: String,
    /// Let it pass this many times first.
    pub ignore: u32,
    pub hits: u32,
    pub enabled: bool,
}

/// What a step is waiting for.
#[derive(Clone, PartialEq, Debug)]
pub enum Goal {
    /// And when the last of them was, for not waiting too long.
    Instructions(u64, u64),
    /// An address, with the stack at least this high (so not in a deeper call).
    At { pc: u32, sp: u16 },
    /// The stack above this: the call's returned.
    Out(u16),
    Frame(u64),
    /// A line of the picture; or if it's off, that many frames.
    Scanline(u16, u64),
    Interrupt(u64),
    /// Another source line: `over` stays out of calls; `away` is where a call being stepped over returns to.
    Line { file: String, line: u32, over: bool, away: Option<(u32, u16)> },
}

#[derive(Clone, Debug, Default)]
pub struct Reason {
    /// "breakpoint" or "step".
    pub kind: String,
    pub text: String,
    pub breakpoint: Option<u32>,
}

#[derive(Clone, Copy)]
pub struct Traced {
    pub pc: u32,
    pub op: [u8; 3],
    pub at: u64,
    /// The registers after it: AF, BC, DE, HL and SP.
    pub registers: [u16; 5],
    /// Which bank was at $4000, for what its operands mean.
    pub bank: u16,
}

pub struct LogLine {
    pub number: u64,
    pub at: u64,
    pub text: String,
}

#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        for b in b {
            self.write_u32(*b as u32);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
    }
}
type Set = HashSet<u32, BuildHasherDefault<Quick>>;
/// Clocks spent on, and times through, each address.
pub type Profile = HashMap<u32, (u64, u32), BuildHasherDefault<Quick>>;

pub struct Debugger {
    pub breakpoints: Vec<Breakpoint>,
    next_id: u32,
    /// Addresses with an execution breakpoint; and ranges of them.
    marked: Set,
    ranges: Vec<(u32, u32)>,
    any_execute: bool,
    any_interrupt: bool,
    any_crash: bool,
    any_program: bool,
    any_line: bool,
    any_watch: bool,
    pub goal: Option<Goal>,
    pub reason: Option<Reason>,
    /// Don't stop at the instruction execution's resuming from (the time it was at).
    pub pass: u64,
    pub trace_on: bool,
    pub trace: VecDeque<Traced>,
    pub trace_size: usize,
    pub profile_on: bool,
    pub profile: Profile,
    pub log: VecDeque<LogLine>,
    pub log_total: u64,
    line_was: u16,
}

impl Default for Debugger {
    fn default() -> Self {
        Debugger {
            breakpoints: vec![], next_id: 1, marked: Set::default(), ranges: vec![], any_execute: false, any_interrupt: false, any_crash: false, any_program: false, any_line: false, any_watch: false, goal: None, reason: None, pass: u64::MAX,
            trace_on: false, trace: VecDeque::new(), trace_size: 1 << 16, profile_on: false, profile: Profile::default(), log: VecDeque::new(), log_total: 0, line_was: 0,
        }
    }
}

/// Registers, symbols and memory, for expressions.
pub struct View<'a> {
    pub c: &'a Console,
    pub symbols: &'a Symbols,
}
impl Scope for View<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        // (A program's own Frame or Zero comes before the machine's.)
        let l = n.to_lowercase();
        let first = PAIRS.contains(&l.as_str()) || l.len() == 1;
        let theirs = || self.symbols.address(n);
        if first { None } else { theirs() }.or_else(|| register(self.c, n)).or_else(theirs).map(i64::from)
    }
    fn read(&self, a: u32, bytes: u32) -> u32 {
        read(self.c, a, bytes)
    }
}
/// Memory, wherever `a` is: with a bank, or as the processor sees it now.
pub fn read(c: &Console, a: u32, bytes: u32) -> u32 {
    (0..bytes).rev().fold(0, |v, i| v << 8 | c.board.peek8(along(a, i)) as u32)
}
/// Further on, in the same bank.
pub fn along(a: u32, by: u32) -> u32 {
    crate::disasm::along(a, by as u16)
}

const PAIRS: [&str; 6] = ["af", "bc", "de", "hl", "sp", "pc"];
const FLAGS: [(&str, u8); 4] = [("zero", 0x80), ("subtract", 0x40), ("halfcarry", 0x20), ("carry", 0x10)];

/// A register's value, or something else about the machine.
pub fn register(c: &Console, n: &str) -> Option<u32> {
    let l = n.to_lowercase();
    let z = &c.cpu;
    let b = &c.board;
    if let Some(f) = FLAGS.iter().find(|f| f.0 == l) {
        return Some((z.f & f.1 != 0) as u32);
    }
    Some(match l.as_str() {
        "a" => z.a as u32,
        "f" => z.f as u32,
        "b" => z.b as u32,
        "c" => z.c as u32,
        "d" => z.d as u32,
        "e" => z.e as u32,
        "h" => z.h as u32,
        "l" => z.l as u32,
        "af" => z.af() as u32,
        "bc" => z.bc() as u32,
        "de" => z.de() as u32,
        "hl" => z.hl() as u32,
        "sp" => z.sp as u32,
        "pc" => c.pc(),
        "ime" => z.ime as u32,
        "frame" => b.ppu.frame_number as u32,
        "scanline" => b.ppu.line as u32,
        "dot" => b.ppu.dot as u32,
        "cycles" => b.now as u32,
        "vblank" => b.ppu.vblank() as u32,
        "rombank" => place::bank(b.place(0x4000)) as u32,
        _ => return None,
    })
}

pub fn set_register(c: &mut Console, n: &str, v: u32) -> bool {
    let l = n.to_lowercase();
    let z = &mut c.cpu;
    match l.as_str() {
        "a" => z.a = v as u8,
        "f" => z.f = v as u8 & 0xF0,
        "b" => z.b = v as u8,
        "c" => z.c = v as u8,
        "d" => z.d = v as u8,
        "e" => z.e = v as u8,
        "h" => z.h = v as u8,
        "l" => z.l = v as u8,
        "af" => z.set_af(v as u16),
        "bc" => z.set_bc(v as u16),
        "de" => z.set_de(v as u16),
        "hl" => z.set_hl(v as u16),
        "sp" => z.sp = v as u16,
        // (And it's to run from there, whatever it was waiting for.)
        "pc" => {
            z.pc = v as u16;
            (z.halted, z.stopped, z.locked) = (false, false, false);
            c.crashed = false;
        }
        "ime" => z.ime = v != 0,
        l => match FLAGS.iter().find(|f| f.0 == l) {
            Some(f) => z.f = z.f & !f.1 | if v != 0 { f.1 } else { 0 },
            None => return false,
        },
    }
    true
}

pub struct CallFrame {
    pub pc: u32,
    /// Where it was called, on the stack.
    pub sp: u16,
    /// What was called: 0 if it can't be told.
    pub function: u32,
}

/// The calls that led here: addresses on the stack that come just after a CALL or RST. (Going by the banks there are now.)
pub fn call_stack(c: &Console) -> Vec<CallFrame> {
    let b = &c.board;
    let mut out = vec![CallFrame { pc: c.pc(), sp: c.cpu.sp, function: 0 }];
    let byte = |a: u16| b.peek8(a as u32);
    let mut at = c.cpu.sp;
    for _ in 0..256 {
        if out.len() >= 40 || at >= 0xFFFE || !b.is_memory(at as u32) {
            break;
        }
        let back = u16::from_le_bytes([byte(at), byte(at + 1)]);
        let (call, rst) = (back.wrapping_sub(3), back.wrapping_sub(1));
        // (It has to have been calling from somewhere there's a program, to somewhere there could be.)
        let found = if back > 3 && matches!(byte(call), 0xC4 | 0xCC | 0xCD | 0xD4 | 0xDC) && b.is_memory(call as u32) {
            Some((call, u16::from_le_bytes([byte(call + 1), byte(call + 2)])))
        } else if back > 1 && byte(rst) & 0xC7 == 0xC7 && byte(rst) != 0xFF && b.is_memory(rst as u32) {
            Some((rst, byte(rst) as u16 & 0x38))
        } else {
            None
        };
        if let Some((from, function)) = found.filter(|f| b.is_memory(f.1 as u32)) {
            out.last_mut().unwrap().function = b.place(function);
            out.push(CallFrame { pc: b.place(from), sp: at, function: 0 });
        }
        at = at.wrapping_add(2);
    }
    out
}

impl Debugger {
    pub fn add(&mut self, kind: Kind, address: u32, length: u32) -> &mut Breakpoint {
        let id = self.next_id;
        self.next_id += 1;
        self.breakpoints.push(Breakpoint { id, kind, address, length: length.max(1), condition: String::new(), log: String::new(), ignore: 0, hits: 0, enabled: true });
        self.breakpoints.last_mut().unwrap()
    }

    /// Call after changing the breakpoints.
    pub fn refresh(&mut self, b: &mut Board) {
        self.marked.clear();
        self.ranges.clear();
        (self.any_execute, self.any_interrupt, self.any_crash, self.any_program, self.any_line, self.any_watch) = (false, false, false, false, false, false);
        b.watches.clear();
        b.seen.clear();
        for p in self.breakpoints.iter().filter(|b| b.enabled) {
            match p.kind {
                Kind::Execute => {
                    self.any_execute = true;
                    let from = b.canonical(p.address);
                    if p.length <= 1024 {
                        self.marked.extend(from..from + p.length);
                    } else {
                        self.ranges.push((from, p.length));
                    }
                }
                Kind::Interrupt => self.any_interrupt = true,
                Kind::Crash => self.any_crash = true,
                Kind::Program => self.any_program = true,
                Kind::Scanline => self.any_line = true,
                Kind::Read | Kind::Write | Kind::Access => {
                    self.any_watch = true;
                    let from = b.canonical(p.address);
                    b.watches.push(Watch { id: p.id, from, length: p.length, read: p.kind != Kind::Write, write: p.kind != Kind::Read });
                }
            }
        }
        self.line_was = b.ppu.line;
    }

    pub fn active(&self) -> bool {
        self.any_execute || self.any_interrupt || self.any_crash || self.any_program || self.any_line || self.any_watch || self.goal.is_some() || self.trace_on || self.profile_on
    }

    pub fn write_log(&mut self, at: u64, text: String) {
        self.log_total += 1;
        self.log.push_back(LogLine { number: self.log_total, at, text });
        if self.log.len() > 10_000 {
            self.log.pop_front();
        }
    }

    /// `Console::run`, watching.
    pub fn run(&mut self, c: &mut Console, target: u64, symbols: &Symbols) -> Stop {
        self.reason = None;
        while c.board.now < target {
            if c.board.now != self.pass {
                if let Some(r) = self.before(c, symbols) {
                    self.reason = Some(r);
                    self.goal = None;
                    return Stop::Debugger;
                }
            }
            if self.step(c, symbols) {
                self.goal = None;
                return Stop::Debugger;
            }
            if c.board.frame_ready {
                c.frame_done();
                if matches!(self.goal, Some(Goal::Frame(n)) if c.board.ppu.frame_number >= n) {
                    return self.reached("a frame");
                }
                if matches!(self.goal, Some(Goal::Scanline(_, n)) if c.board.ppu.frame_number >= n) {
                    return self.reached("a frame, as the picture’s off");
                }
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    fn reached(&mut self, what: &str) -> Stop {
        self.goal = None;
        self.reason = Some(stepped(&format!("Stepped to {what}.")));
        Stop::Debugger
    }

    /// Sees whether any breakpoint of a kind that `suits` stops it.
    fn any(&mut self, c: &Console, symbols: &Symbols, text: &str, suits: impl Fn(&Breakpoint) -> bool) -> bool {
        for n in 0..self.breakpoints.len() {
            if self.breakpoints[n].enabled && suits(&self.breakpoints[n]) {
                if let Some(r) = self.hit(n, c, symbols, text) {
                    self.reason = Some(r);
                    return true;
                }
            }
        }
        false
    }

    /// One instruction, recorded. True if something in it should stop the machine.
    fn step(&mut self, c: &mut Console, symbols: &Symbols) -> bool {
        let (pc, at, sp) = (c.pc(), c.board.now, c.cpu.sp);
        let (instructions, crashed) = (c.cpu.instructions, c.crashed);
        let over = matches!(self.goal, Some(Goal::Line { over: true, away: None, .. }));
        let first = if over { c.board.peek8(pc) } else { 0 };
        let (op, bank) = if self.trace_on { (std::array::from_fn(|i| c.board.peek8(along(pc, i as u32))), place::bank(c.board.place(0x4000))) } else { ([0; 3], 0) };
        c.step();
        let ran = c.cpu.instructions != instructions;
        let interrupt = match c.cpu.event { cpu::Event::Interrupt(n) => Some(n as u32), _ => None };
        if self.profile_on {
            // (A wait's time belongs to what's waiting.)
            let e = self.profile.entry(pc).or_insert((0, 0));
            *e = (e.0 + c.board.now - at, e.1.saturating_add(ran as u32));
        }
        if self.trace_on && ran {
            if self.trace.len() >= self.trace_size {
                self.trace.pop_front();
            }
            let z = &c.cpu;
            self.trace.push_back(Traced { pc, op, at, registers: [z.af(), z.bc(), z.de(), z.hl(), z.sp], bank });
        }
        if !c.board.seen.is_empty() {
            for s in std::mem::take(&mut c.board.seen) {
                if self.any(c, symbols, &tell(symbols, pc, &s), |b| b.id == s.id) {
                    return true;
                }
            }
        }
        if let Some(which) = interrupt.filter(|_| self.any_interrupt) {
            let text = format!("The {} interrupt, at {}", TOLD[which as usize], symbols.name(pc));
            if self.any(c, symbols, &text, |b| b.kind == Kind::Interrupt && (b.address == 0 || b.address == which + 1)) {
                return true;
            }
        }
        if self.any_crash && c.crashed && !crashed {
            let text = if c.cpu.event == cpu::Event::Locked { format!("${:02X} at {} isn’t an instruction: it’s stopped for good", c.board.peek8(pc), symbols.name(pc)) } else { format!("It’s gone from {} to where there’s no program", symbols.name(pc)) };
            if self.any(c, symbols, &text, |b| b.kind == Kind::Crash) {
                return true;
            }
        }
        if self.any_program && c.cpu.event == cpu::Event::Breakpoint && self.any(c, symbols, &format!("The program asked to stop, at {}", symbols.name(pc)), |b| b.kind == Kind::Program) {
            return true;
        }
        let line = c.board.ppu.line;
        if line != self.line_was {
            // (One instruction can go on for more than a line.)
            let from = if line > self.line_was { self.line_was + 1 } else { 0 };
            self.line_was = line;
            let text = format!("The picture got to line {line}, at {}", symbols.name(c.pc()));
            if self.any_line && self.any(c, symbols, &text, |b| b.kind == Kind::Scanline && b.address <= line as u32 && b.address.saturating_add(b.length) > from as u32) {
                return true;
            }
            if matches!(self.goal, Some(Goal::Scanline(n, _)) if (from..=line).contains(&n)) {
                self.reason = Some(stepped("Stepped to a line."));
                return true;
            }
        }
        match &mut self.goal {
            // (While it's waiting nothing's run, but it's not worth waiting more than a frame or two to see it.)
            Some(Goal::Instructions(n, from)) if ran || interrupt.is_some() || c.board.now > *from + 70224 * 4 => {
                *from = c.board.now;
                *n = n.saturating_sub(1);
                if *n == 0 {
                    self.reason = Some(stepped("Stepped."));
                    return true;
                }
            }
            Some(Goal::Out(slot)) if ran && c.cpu.sp > *slot => {
                self.reason = Some(stepped("Stepped out."));
                return true;
            }
            Some(Goal::Interrupt(n)) if c.cpu.interrupts > *n => {
                self.reason = Some(stepped("Stepped to an interrupt."));
                return true;
            }
            Some(Goal::Line { over: true, away: away @ None, .. }) => {
                if interrupt.is_some() {
                    *away = Some((pc, sp));
                } else if ran && isa::is_call(first) {
                    *away = Some((along(pc, isa::length(first)), sp));
                }
            }
            _ => {}
        }
        false
    }

    /// Whether to stop before the instruction at PC.
    #[inline(always)]
    fn before(&mut self, c: &Console, symbols: &Symbols) -> Option<Reason> {
        let pc = c.pc();
        match &mut self.goal {
            Some(Goal::At { pc: to, sp }) if c.cpu.sp >= *sp && c.board.canonical(pc) == c.board.canonical(*to) => return Some(stepped("Stepped.")),
            Some(Goal::Line { file, line, away, .. }) => {
                if away.is_some_and(|(to, sp)| pc == to && c.cpu.sp >= sp) {
                    *away = None;
                }
                if away.is_none() && symbols.line(pc).is_some_and(|(f, l)| l != *line || f != file) {
                    return Some(stepped("Stepped."));
                }
            }
            _ => {}
        }
        if self.any_execute {
            let at = c.board.canonical(pc);
            if self.is_marked(at) && self.any(c, symbols, &format!("Reached {}", symbols.name(pc)), |b| b.kind == Kind::Execute && at.wrapping_sub(c.board.canonical(b.address)) < b.length) {
                return self.reason.take();
            }
        }
        None
    }
    fn is_marked(&self, at: u32) -> bool {
        self.marked.contains(&at) || self.ranges.iter().any(|r| at.wrapping_sub(r.0) < r.1)
    }

    /// A breakpoint's been met: whether it stops.
    fn hit(&mut self, n: usize, c: &Console, symbols: &Symbols, text: &str) -> Option<Reason> {
        let view = View { c, symbols };
        let b = &mut self.breakpoints[n];
        if !b.condition.is_empty() {
            match expr::eval(&b.condition, &view) {
                Ok(0) => return None,
                Ok(_) => {}
                Err(e) => return Some(Reason { kind: "breakpoint".into(), text: format!("{text}, but its condition doesn’t work: {e}"), breakpoint: Some(b.id) }),
            }
        }
        b.hits += 1;
        if b.hits <= b.ignore {
            return None;
        }
        if !b.log.is_empty() {
            let line = expr::format(&b.log, &view);
            self.write_log(c.board.now, line);
            return None;
        }
        Some(Reason { kind: "breakpoint".into(), text: text.into(), breakpoint: Some(b.id) })
    }

    /// Whether a plain breakpoint would stop here: for running backwards, so nothing's counted or logged.
    /// `was` is the instruction just run.
    pub fn would_stop(&self, c: &mut Console, symbols: &Symbols, was: u32) -> Option<(u32, String)> {
        let seen = std::mem::take(&mut c.board.seen);
        let c = &*c;
        let view = View { c, symbols };
        let ok = |b: &Breakpoint| b.enabled && b.log.is_empty() && (b.condition.is_empty() || expr::eval(&b.condition, &view).is_ok_and(|v| v != 0));
        for s in &seen {
            if self.breakpoints.iter().any(|b| b.id == s.id && ok(b)) {
                return Some((s.id, tell(symbols, was, s)));
            }
        }
        if self.any_execute {
            let pc = c.pc();
            let at = c.board.canonical(pc);
            if self.is_marked(at) {
                if let Some(b) = self.breakpoints.iter().find(|b| b.kind == Kind::Execute && at.wrapping_sub(c.board.canonical(b.address)) < b.length && ok(b)) {
                    return Some((b.id, format!("Went back to {}", symbols.name(pc))));
                }
            }
        }
        None
    }
}

const TOLD: [&str; 5] = ["vertical blank", "LCD (STAT)", "timer", "serial", "button"];

fn stepped(t: &str) -> Reason {
    Reason { kind: "step".into(), text: t.into(), breakpoint: None }
}
fn tell(symbols: &Symbols, pc: u32, s: &Seen) -> String {
    let (from, to) = (symbols.name(pc), symbols.name(s.address));
    let from = if s.dma { format!("A copy, at {from},") } else { from };
    if s.write { format!("{from} wrote ${:02X} to {to} (it was ${:02X})", s.value, s.was) } else { format!("{from} read ${:02X} from {to}", s.value) }
}
