//! The SM83: the processor in the middle of the console's main chip. It's
//! something like a Z80 and something like an 8080, and not either.
//!
//! Everything it does with the outside goes through `Bus`, a machine cycle
//! at a time and in the order it does it, which is what the rest of the
//! console's timing hangs on.

use crate::sync_fields;

pub const Z: u8 = 0x80;
pub const N: u8 = 0x40;
pub const H: u8 = 0x20;
pub const C: u8 = 0x10;

/// What the processor's wired to. Each of the first four takes a machine cycle.
pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
    fn idle(&mut self);
    /// A cycle with nothing read or written but a 16-bit register on the address lines, which the original console's sprite memory mistakes for something.
    fn idle_at(&mut self, a: u16) {
        let _ = a;
        self.idle();
    }
    /// A read by an instruction that also steps the register it reads by.
    fn read_step(&mut self, a: u16) -> u8 {
        self.read(a)
    }
    /// The first byte of an instruction's just been read: the Color's DMA gets in here.
    fn fetched(&mut self) {}
    /// Which interrupts are both wanted and waiting.
    fn waiting(&mut self) -> u8 {
        0
    }
    /// A cycle of HALT, and which interrupts were waiting when it looked. `first` is that it's only just begun.
    fn halt_cycle(&mut self, _first: bool) -> u8 {
        let w = self.waiting();
        self.idle();
        self.settle();
        w
    }
    /// One interrupt's been taken.
    fn taken(&mut self, _bit: u8) {}
    /// Pushing the low half of where it was, when an interrupt's about to be chosen: says which are waiting as it's written.
    fn write_choosing(&mut self, a: u16, v: u8) -> u8 {
        self.write(a, v);
        self.waiting()
    }
    /// Catches up with everything the last cycle left to be done.
    fn settle(&mut self) {}
    /// STOP, with what's after it at `pc`: whether that byte's skipped, and what the processor does next.
    fn stop(&mut self, _pc: u16) -> (bool, Stopped) {
        (true, Stopped::On)
    }
    /// A cycle of STOP: false once something's ended it.
    fn stopped_cycle(&mut self) -> bool {
        self.idle();
        self.settle();
        true
    }
    /// HALT's been run, or left.
    fn halt(&mut self, _on: bool) {}
}

/// What STOP comes to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stopped {
    /// Nothing.
    On,
    /// It waits, as for HALT, but not for long.
    Halted,
    /// It's stopped until there's a button.
    Off,
}
/// What `halt_cycle` says besides which interrupts there are, when it's waited long enough anyway.
pub const ENOUGH: u8 = 0x80;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Event {
    #[default]
    None,
    /// An interrupt, by its bit.
    Interrupt(u8),
    /// One of the eleven instructions there aren't, which stop it for good.
    Locked,
    /// `ld b, b`, which programs use to call a debugger.
    Breakpoint,
    /// `ld d, d`, which they use to say something to one.
    Message,
}

#[derive(Clone, Default, Debug)]
pub struct Cpu {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    /// EI takes effect after the instruction after it.
    pub ime_soon: bool,
    pub halted: bool,
    /// The first moment of a HALT.
    just_halted: bool,
    /// The next instruction's first byte is read twice.
    halt_bug: bool,
    pub stopped: bool,
    pub locked: bool,
    pub instructions: u64,
    pub interrupts: u64,
    /// What the last step came to.
    pub event: Event,
}
sync_fields!(Cpu { a, f, b, c, d, e, h, l, sp, pc, ime, ime_soon, halted, just_halted, halt_bug, stopped, locked, instructions, interrupts });

impl Cpu {
    pub fn af(&self) -> u16 { (self.a as u16) << 8 | self.f as u16 }
    pub fn bc(&self) -> u16 { (self.b as u16) << 8 | self.c as u16 }
    pub fn de(&self) -> u16 { (self.d as u16) << 8 | self.e as u16 }
    pub fn hl(&self) -> u16 { (self.h as u16) << 8 | self.l as u16 }
    pub fn set_af(&mut self, v: u16) { (self.a, self.f) = ((v >> 8) as u8, v as u8 & 0xF0) }
    pub fn set_bc(&mut self, v: u16) { (self.b, self.c) = ((v >> 8) as u8, v as u8) }
    pub fn set_de(&mut self, v: u16) { (self.d, self.e) = ((v >> 8) as u8, v as u8) }
    pub fn set_hl(&mut self, v: u16) { (self.h, self.l) = ((v >> 8) as u8, v as u8) }

    fn flag(&self, f: u8) -> bool {
        self.f & f != 0
    }
    /// Whether it's doing nothing until something outside happens.
    pub fn waiting(&self) -> bool {
        self.halted || self.stopped || self.locked
    }
    /// Which of the 16-bit registers an instruction's bits mean: BC, DE, HL and SP.
    fn pair(&self, n: u8) -> u16 {
        match n & 3 { 0 => self.bc(), 1 => self.de(), 2 => self.hl(), _ => self.sp }
    }
    fn set_pair(&mut self, n: u8, v: u16) {
        match n & 3 { 0 => self.set_bc(v), 1 => self.set_de(v), 2 => self.set_hl(v), _ => self.sp = v }
    }

    fn next<B: Bus>(&mut self, b: &mut B) -> u8 {
        let v = b.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn next16<B: Bus>(&mut self, b: &mut B) -> u16 {
        let l = self.next(b);
        l as u16 | (self.next(b) as u16) << 8
    }
    fn push<B: Bus>(&mut self, b: &mut B, v: u16) {
        b.idle_at(self.sp);
        self.sp = self.sp.wrapping_sub(1);
        b.write(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        b.write(self.sp, v as u8);
    }
    fn pop<B: Bus>(&mut self, b: &mut B) -> u16 {
        let l = b.read_step(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let h = b.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        l as u16 | (h as u16) << 8
    }

    /// B, C, D, E, H, L, what HL points at, and A.
    #[inline]
    fn get<B: Bus>(&mut self, b: &mut B, n: u8) -> u8 {
        match n & 7 { 0 => self.b, 1 => self.c, 2 => self.d, 3 => self.e, 4 => self.h, 5 => self.l, 6 => b.read(self.hl()), _ => self.a }
    }
    #[inline]
    fn set<B: Bus>(&mut self, b: &mut B, n: u8, v: u8) {
        match n & 7 { 0 => self.b = v, 1 => self.c = v, 2 => self.d = v, 3 => self.e = v, 4 => self.h = v, 5 => self.l = v, 6 => b.write(self.hl(), v), _ => self.a = v }
    }
    fn condition(&self, op: u8) -> bool {
        match op >> 3 & 3 { 0 => !self.flag(Z), 1 => self.flag(Z), 2 => !self.flag(C), _ => self.flag(C) }
    }

    /// One instruction, or an interrupt; or if it's waiting, a cycle of that.
    pub fn step<B: Bus>(&mut self, b: &mut B) {
        self.event = Event::None;
        if self.stopped {
            self.stopped = b.stopped_cycle();
            return;
        }
        if self.locked {
            b.idle();
            b.settle();
            return;
        }
        let mut waiting = if self.halted { b.halt_cycle(self.just_halted) } else { b.waiting() };
        self.just_halted = false;
        if waiting & ENOUGH != 0 {
            waiting &= !ENOUGH;
            if waiting == 0 {
                self.halted = false;
            }
        }
        let ime = self.ime;
        if self.ime_soon {
            (self.ime, self.ime_soon) = (true, false);
        }
        if waiting != 0 && (ime || self.halted) {
            if self.halted {
                self.halted = false;
                b.halt(false);
            }
            if ime {
                return self.interrupt(b);
            }
            // (Out of the wait, and on with the next instruction from the next step.)
            return;
        }
        if self.halted {
            return;
        }
        let op = b.read(self.pc);
        if !std::mem::take(&mut self.halt_bug) {
            self.pc = self.pc.wrapping_add(1);
        }
        self.instructions += 1;
        b.fetched();
        self.run(b, op);
        b.settle();
    }

    fn interrupt<B: Bus>(&mut self, b: &mut B) {
        self.interrupts += 1;
        self.ime = false;
        b.read(self.pc);
        b.idle_at(self.pc);
        b.idle_at(self.sp);
        self.sp = self.sp.wrapping_sub(1);
        b.write(self.sp, (self.pc >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        // (Which one it is isn't settled until here: pushing the high half can have changed what's wanted, and then there may be none.)
        let which = b.write_choosing(self.sp, self.pc as u8);
        if which == 0 {
            self.pc = 0;
            self.event = Event::Interrupt(255);
        } else {
            let bit = which.trailing_zeros() as u8;
            b.taken(bit);
            self.pc = 0x40 + bit as u16 * 8;
            self.event = Event::Interrupt(bit);
        }
        b.settle();
    }

    fn run<B: Bus>(&mut self, b: &mut B, op: u8) {
        match op {
            0x00 => {}
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.next16(b);
                self.set_pair(op >> 4, v);
            }
            0x02 => b.write(self.bc(), self.a),
            0x12 => b.write(self.de(), self.a),
            0x22 | 0x32 => {
                let a = self.hl();
                b.write(a, self.a);
                self.set_hl(a.wrapping_add(if op == 0x22 { 1 } else { !0 }));
            }
            0x0A => self.a = b.read(self.bc()),
            0x1A => self.a = b.read(self.de()),
            0x2A | 0x3A => {
                let a = self.hl();
                self.a = b.read_step(a);
                self.set_hl(a.wrapping_add(if op == 0x2A { 1 } else { !0 }));
            }
            0x03 | 0x13 | 0x23 | 0x33 | 0x0B | 0x1B | 0x2B | 0x3B => {
                let v = self.pair(op >> 4);
                b.idle_at(v);
                self.set_pair(op >> 4, v.wrapping_add(if op & 8 == 0 { 1 } else { !0 }));
            }
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
                let v = self.get(b, op >> 3).wrapping_add(1);
                self.f = self.f & C | if v == 0 { Z } else { 0 } | if v & 15 == 0 { H } else { 0 };
                self.set(b, op >> 3, v);
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                let v = self.get(b, op >> 3).wrapping_sub(1);
                self.f = self.f & C | N | if v == 0 { Z } else { 0 } | if v & 15 == 15 { H } else { 0 };
                self.set(b, op >> 3, v);
            }
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let v = self.next(b);
                self.set(b, op >> 3, v);
            }
            0x07 | 0x0F | 0x17 | 0x1F => {
                self.a = self.shift(op >> 3, self.a);
                self.f &= C;
            }
            0x08 => {
                let a = self.next16(b);
                b.write(a, self.sp as u8);
                b.write(a.wrapping_add(1), (self.sp >> 8) as u8);
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let (x, y) = (self.hl(), self.pair(op >> 4));
                b.idle();
                self.f = self.f & Z | if (x & 0xFFF) + (y & 0xFFF) > 0xFFF { H } else { 0 } | if x as u32 + y as u32 > 0xFFFF { C } else { 0 };
                self.set_hl(x.wrapping_add(y));
            }
            0x10 => {
                let (skip, then) = b.stop(self.pc);
                self.pc = self.pc.wrapping_add(skip as u16);
                match then {
                    Stopped::On => {}
                    Stopped::Halted => (self.halted, self.just_halted) = (true, true),
                    Stopped::Off => self.stopped = true,
                }
            }
            0x18 | 0x20 | 0x28 | 0x30 | 0x38 => {
                let by = self.next(b) as i8;
                if op == 0x18 || self.condition(op) {
                    b.idle();
                    self.pc = self.pc.wrapping_add(by as u16);
                }
            }
            0x27 => self.decimal(),
            0x2F => {
                self.a = !self.a;
                self.f |= N | H;
            }
            0x37 => self.f = self.f & Z | C,
            0x3F => self.f = self.f & (Z | C) ^ C,
            0x76 => {
                b.settle();
                self.halted = true;
                self.just_halted = true;
                if b.waiting() != 0 {
                    self.halted = false;
                    // (It never waited: with interrupts on, it's taken and comes back to the HALT. Without, what's next is read twice.)
                    if self.ime {
                        self.pc = self.pc.wrapping_sub(1);
                    } else {
                        self.halt_bug = true;
                    }
                } else {
                    b.halt(true);
                }
            }
            0x40..=0x7F => {
                match op { 0x40 => self.event = Event::Breakpoint, 0x52 => self.event = Event::Message, _ => {} }
                let v = self.get(b, op);
                self.set(b, op >> 3, v);
            }
            0x80..=0xBF => {
                let v = self.get(b, op);
                self.sum(op >> 3, v);
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let v = self.next(b);
                self.sum(op >> 3, v);
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                b.idle();
                if self.condition(op) {
                    let to = self.pop(b);
                    b.idle();
                    self.pc = to;
                }
            }
            0xC9 | 0xD9 => {
                let to = self.pop(b);
                b.idle();
                self.pc = to;
                if op == 0xD9 {
                    self.ime = true;
                }
            }
            0xC1 | 0xD1 | 0xE1 => {
                let v = self.pop(b);
                self.set_pair(op >> 4, v);
            }
            0xF1 => {
                let v = self.pop(b);
                self.set_af(v);
            }
            0xC5 | 0xD5 | 0xE5 => self.push(b, self.pair(op >> 4)),
            0xF5 => self.push(b, self.af()),
            0xC3 | 0xC2 | 0xCA | 0xD2 | 0xDA => {
                let to = self.next16(b);
                if op == 0xC3 || self.condition(op) {
                    b.idle();
                    self.pc = to;
                }
            }
            0xCD | 0xC4 | 0xCC | 0xD4 | 0xDC => {
                let to = self.next16(b);
                if op == 0xCD || self.condition(op) {
                    self.push(b, self.pc);
                    self.pc = to;
                }
            }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                self.push(b, self.pc);
                self.pc = op as u16 & 0x38;
            }
            0xCB => {
                let op = self.next(b);
                let (n, v) = (op >> 3 & 7, self.get(b, op));
                match op >> 6 {
                    0 => {
                        let v = self.shift(n, v);
                        self.f = self.f & C | if v == 0 { Z } else { 0 };
                        self.set(b, op, v);
                    }
                    1 => self.f = self.f & C | H | if v >> n & 1 == 0 { Z } else { 0 },
                    2 => self.set(b, op, v & !(1 << n)),
                    _ => self.set(b, op, v | 1 << n),
                }
            }
            0xE0 | 0xF0 => {
                let a = 0xFF00 | self.next(b) as u16;
                if op == 0xE0 { b.write(a, self.a) } else { self.a = b.read(a) }
            }
            0xE2 => b.write(0xFF00 | self.c as u16, self.a),
            0xF2 => self.a = b.read(0xFF00 | self.c as u16),
            0xEA | 0xFA => {
                let a = self.next16(b);
                if op == 0xEA { b.write(a, self.a) } else { self.a = b.read(a) }
            }
            0xE8 | 0xF8 => {
                let by = self.next(b);
                b.idle();
                let sp = self.sp;
                self.f = if (sp & 15) + (by as u16 & 15) > 15 { H } else { 0 } | if (sp & 255) + by as u16 > 255 { C } else { 0 };
                let v = sp.wrapping_add(by as i8 as u16);
                if op == 0xE8 {
                    b.idle();
                    self.sp = v;
                } else {
                    self.set_hl(v);
                }
            }
            0xE9 => self.pc = self.hl(),
            0xF9 => {
                b.idle_at(self.hl());
                self.sp = self.hl();
            }
            0xF3 => (self.ime, self.ime_soon) = (false, false),
            0xFB => self.ime_soon = !self.ime,
            0xD3 | 0xDB | 0xDD | 0xE3 | 0xE4 | 0xEB | 0xEC | 0xED | 0xF4 | 0xFC | 0xFD => {
                self.locked = true;
                self.event = Event::Locked;
            }
        }
    }

    /// ADD, ADC, SUB, SBC, AND, XOR, OR and CP.
    fn sum(&mut self, op: u8, v: u8) {
        let a = self.a;
        let carry = (self.f >> 4 & 1) & op;
        match op & 7 {
            0 | 1 => {
                let r = a as u16 + v as u16 + carry as u16;
                self.a = r as u8;
                self.f = if self.a == 0 { Z } else { 0 } | if (a & 15) + (v & 15) + carry > 15 { H } else { 0 } | if r > 255 { C } else { 0 };
            }
            2 | 3 | 7 => {
                let carry = if op & 7 == 7 { 0 } else { carry };
                let r = (a as i16) - (v as i16) - (carry as i16);
                self.f = N | if r as u8 == 0 { Z } else { 0 } | if (a & 15) < (v & 15) + carry { H } else { 0 } | if r < 0 { C } else { 0 };
                if op & 7 != 7 {
                    self.a = r as u8;
                }
            }
            4 => {
                self.a &= v;
                self.f = H | if self.a == 0 { Z } else { 0 };
            }
            n => {
                if n == 5 { self.a ^= v } else { self.a |= v }
                self.f = if self.a == 0 { Z } else { 0 };
            }
        }
    }

    /// RLC, RRC, RL, RR, SLA, SRA, SWAP and SRL. Leaves the carry in the flags.
    fn shift(&mut self, op: u8, v: u8) -> u8 {
        let was = self.f >> 4 & 1;
        let (r, carry) = match op & 7 {
            0 => (v.rotate_left(1), v >> 7),
            1 => (v.rotate_right(1), v & 1),
            2 => (v << 1 | was, v >> 7),
            3 => (v >> 1 | was << 7, v & 1),
            4 => (v << 1, v >> 7),
            5 => (v >> 1 | v & 0x80, v & 1),
            6 => (v.rotate_left(4), 0),
            _ => (v >> 1, v & 1),
        };
        self.f = carry << 4;
        r
    }

    fn decimal(&mut self) {
        let mut by = 0;
        let mut carry = self.flag(C);
        if self.flag(H) || !self.flag(N) && self.a & 15 > 9 {
            by |= 6;
        }
        if carry || !self.flag(N) && self.a > 0x99 {
            by |= 0x60;
            carry = true;
        }
        self.a = if self.flag(N) { self.a.wrapping_sub(by) } else { self.a.wrapping_add(by) };
        self.f = self.f & N | if self.a == 0 { Z } else { 0 } | if carry { C } else { 0 };
    }
}
