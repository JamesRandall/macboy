//! Everything the processor's wired to: memory, the picture, the sound, the
//! timers, the cable, the buttons, DMA and the cartridge; and time, which
//! only goes by when the processor does something.
//!
//! `now` counts at 8 MHz, twice the console's usual clock, so that a Color
//! going at double speed still comes out as whole numbers.

use crate::apu::Apu;
use crate::cart::Cart;
use crate::cpu::{Bus, ENOUGH, Stopped};
use crate::mapper::Mapper;
use crate::place;
use crate::ppu::{self, Frame, Ppu, GREY, HEIGHT, WIDTH};
use crate::printer::Printer;
use crate::sgb::Sgb;
use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::Arc;

pub const HZ: u64 = 8_388_608;
/// Which bit each button is.
pub const BUTTONS: [&str; 8] = ["a", "b", "select", "start", "right", "left", "up", "down"];
pub const INTERRUPTS: [&str; 5] = ["vblank", "stat", "timer", "serial", "joypad"];

/// Which console it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Model {
    /// The first, grey one.
    Dmg,
    Pocket,
    Super,
    Color,
}
impl Model {
    pub fn cgb(self) -> bool {
        self == Model::Color
    }
    pub fn key(self) -> &'static str {
        match self { Model::Dmg => "dmg", Model::Pocket => "pocket", Model::Super => "super", Model::Color => "color" }
    }
    pub fn name(self) -> &'static str {
        match self { Model::Dmg => "Game Boy", Model::Pocket => "Game Boy Pocket", Model::Super => "Super Game Boy", Model::Color => "Game Boy Color" }
    }
}

/// Somewhere a breakpoint's watching: where it is by `place::fold`.
pub struct Watch {
    pub id: u32,
    pub from: u32,
    pub length: u32,
    pub read: bool,
    pub write: bool,
}
/// Something that was watched for.
pub struct Seen {
    pub id: u32,
    pub address: u32,
    pub value: u8,
    pub was: u8,
    pub write: bool,
    pub dma: bool,
}

/// One of the machine's memories, and how far into it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Rom(usize),
    Boot(usize),
    Vram(usize),
    Save(usize),
    Wram(usize),
    Oam(usize),
    High(usize),
    Io(u16),
    Nothing,
}

#[derive(Default)]
struct Timer {
    /// What DIV's the top half of.
    count: u16,
    /// Clocks until it next goes on: by four at a time.
    wait: u8,
    tima: u8,
    tma: u8,
    tac: u8,
    /// 1 just after it goes over, when it's 0, and 2 while what it starts again from is put in.
    reload: u8,
}
sync_fields!(Timer { count, wait, tima, tma, tac, reload });

const TAPS: [u16; 4] = [0x200, 0x08, 0x20, 0x80];

/// DMA to sprite memory.
#[derive(Default)]
struct Oam {
    from: u16,
    /// How many bytes are done: 255 as it starts, and over 160 when it isn't going.
    next: u8,
    /// Clocks until the next.
    wait: u8,
    /// It was going already when it was started.
    again: bool,
    register: u8,
}
sync_fields!(Oam { from, next, wait, again, register });
const IDLE: u8 = 0xA1;

/// The Color's DMA to video memory.
#[derive(Default)]
struct Hdma {
    from: u16,
    to: u16,
    /// Blocks of 16 bytes left, less one.
    left: u8,
    /// Waiting for the end of each line.
    lines: bool,
    now: bool,
    /// The processor stopped between lines, so there's one it can have when it wakes.
    due: bool,
}
sync_fields!(Hdma { from, to, left, lines, now, due });

/// What the last DMA did, for the debugger.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Copied {
    pub line: u16,
    pub from: u32,
    pub to: u32,
    pub count: u32,
    pub kind: u8,
}

pub struct Board {
    pub cart: Arc<Cart>,
    pub model: Model,
    pub ppu: Ppu,
    pub apu: Apu,
    pub mapper: Mapper,
    pub sgb: Option<Box<Sgb>>,
    pub printer: Option<Box<Printer>>,
    pub wram: Box<[u8; 0x8000]>,
    pub high: [u8; 0x7F],
    pub boot: Arc<[u8]>,
    pub booting: bool,
    pub now: u64,
    pub double: bool,
    half: bool,
    prepare: bool,
    /// Clocks the processor's used that the rest hasn't caught up with.
    pending: i32,
    pub ie: u8,
    pub iflag: u8,
    timer: Timer,
    oam: Oam,
    hdma: Hdma,
    halted: bool,
    /// STOP: everything has.
    stopped: bool,
    /// What's left of changing speed: until it does, that the picture stands still for, and that the processor waits for.
    turning: u8,
    frozen: u8,
    resting: u32,
    pub wbank: u8,
    pub sb: u8,
    pub sc: u8,
    sent: u8,
    /// Bits so far; and which half of the clock for them it is.
    bits: u8,
    tock: bool,
    joypad: u8,
    /// Those that are down; and in the top half, a second player's.
    pub buttons: u16,
    rp: u8,
    key0: u8,
    spare: [u8; 4],

    pub frame: Frame,
    /// There's a new picture: whoever's running it takes this.
    pub frame_ready: bool,
    /// What the grey console's four shades look like, from the lightest.
    pub shades: [u32; 4],
    /// Whether a Super Game Boy's border is part of the picture.
    pub border: bool,
    pub watches: Vec<Watch>,
    pub seen: Vec<Seen>,
    /// What the program's said to a debugger: `ld d, d` messages, and what it's sent down a cable with nothing on it.
    pub messages: Vec<String>,
    said: String,
    pub copies: Vec<Copied>,
    copying: Vec<Copied>,
}

impl Board {
    pub fn new(cart: Arc<Cart>, model: Model, boot: Arc<[u8]>) -> Board {
        let cgb = model.cgb();
        let mut b = Board {
            mapper: Mapper::new(&cart), cart, model, ppu: Ppu::new(cgb), apu: Apu::new(cgb), sgb: (model == Model::Super).then(Box::default), printer: None, wram: Box::new([0; 0x8000]), high: [0; 0x7F], boot, booting: true, now: 0, double: false, half: false, prepare: false, pending: 0,
            ie: 0, iflag: 0, timer: Timer { wait: 4, ..Timer::default() }, oam: Oam { register: if cgb { 0 } else { 0xFF }, next: IDLE, ..Oam::default() }, hdma: Hdma { left: 0x7F, from: 0xFFF0, to: 0x1FF0, ..Hdma::default() }, halted: false, stopped: false, turning: 0, frozen: 0, resting: 0, wbank: 0, sb: 0, sc: 0, sent: 0, bits: 0, tock: false, joypad: 0, buttons: 0, rp: 0, key0: 0, spare: [0; 4],
            frame: Frame::default(), frame_ready: false, shades: [0xFFFF_FFFF, 0xFFAA_AAAA, 0xFF55_5555, 0xFF00_0000], border: true, watches: vec![], seen: vec![], messages: vec![], said: String::new(), copies: vec![], copying: vec![],
        };
        // (Memory isn't clear when it's turned on. The same noise each time, so that everything can be done again.)
        let mut n = 0x2545_F491u32;
        for v in b.wram.iter_mut().chain(&mut b.high) {
            (n ^= n << 13, n ^= n >> 17, n ^= n << 5);
            *v = (n >> 11 & n >> 19) as u8;
        }
        b.ppu.sgb = model == Model::Super;
        b.compose();
        b
    }
    pub fn hz(&self) -> u64 {
        HZ
    }
    pub fn refresh_rate(&self) -> f64 {
        HZ as f64 / 2.0 / 70224.0
    }

    // MARK: Time

    fn catch_up(&mut self) {
        let n = std::mem::take(&mut self.pending);
        self.advance(n);
    }
    /// So many of the processor's clocks.
    fn advance(&mut self, n: i32) {
        // Nearly always there's nothing going on but the picture and the timer, which don't mind which of them's first.
        if self.turning == 0 && self.frozen == 0 && !self.stopped && n <= 4 && (self.oam.next == IDLE || self.halted) {
            self.resting = self.resting.saturating_sub(n as _);
            let (unit, dots) = if self.double {
                let dots = if self.half { n / 2 } else { (n + 1) / 2 };
                self.half ^= n & 1 != 0;
                (1, dots)
            } else {
                self.half = true;
                (2, n)
            };
            if !self.ppu.skip(dots) {
                (0..dots).for_each(|_| self.dot());
            }
            let wait = self.timer.wait as i32;
            if wait > n {
                self.timer.wait -= n as u8;
                self.now += (n * unit) as u64;
            } else {
                let rest = n - wait;
                self.now += (wait * unit) as u64;
                self.cycle();
                self.timer.wait = (4 - rest) as u8;
                self.now += (rest * unit) as u64;
            }
            return;
        }
        for _ in 0..n {
            if self.turning > 0 {
                self.turning -= 1;
                if self.turning == 0 {
                    self.turn();
                }
            }
            self.resting = self.resting.saturating_sub(1);
            if self.double {
                self.now += 1;
                self.half = !self.half;
            } else {
                self.now += 2;
                self.half = true;
            }
            if self.frozen > 0 {
                self.frozen -= 1;
                self.half ^= self.double;
            } else if self.half {
                self.dot();
            }
            if self.oam.next != IDLE && !self.halted && !self.stopped {
                self.oam.wait -= 1;
                if self.oam.wait == 0 {
                    self.oam.wait = 4;
                    self.oam_dma();
                }
            }
            if !self.stopped {
                self.timer.wait -= 1;
                if self.timer.wait == 0 {
                    self.timer.wait = 4;
                    self.cycle();
                }
            }
        }
    }
    /// The other speed.
    fn turn(&mut self) {
        self.apu.run_to(self.now);
        self.double = !self.double;
        self.ppu.double = self.double;
        self.half = false;
    }
    #[inline]
    fn dot(&mut self) {
        self.ppu.tick();
        if self.ppu.asks != 0 {
            self.iflag |= std::mem::take(&mut self.ppu.asks);
        }
        if self.ppu.hblank {
            self.ppu.hblank = false;
            if self.hdma.lines && !self.halted && !self.stopped {
                self.hdma.now = true;
            }
        }
        if self.ppu.frame_ready {
            self.ppu.frame_ready = false;
            self.end_frame();
        }
    }
    fn end_frame(&mut self) {
        self.frame_ready = true;
        self.copies = std::mem::take(&mut self.copying);
        if let Some(s) = &mut self.sgb {
            s.frame(&self.ppu.shown);
        }
    }
    /// One of the processor's cycles, for the things that go by those.
    fn cycle(&mut self) {
        match self.timer.reload {
            1 => {
                self.iflag |= 4;
                self.timer.reload = 2;
            }
            2 => self.timer.reload = 0,
            _ => {}
        }
        self.divide(self.timer.count.wrapping_add(4));
    }
    /// The divider changes: and whatever goes by one of its bits falling happens.
    fn divide(&mut self, to: u16) {
        let from = std::mem::replace(&mut self.timer.count, to);
        let fell = from & !to;
        if self.timer.tac & 4 != 0 && fell & TAPS[(self.timer.tac & 3) as usize] != 0 {
            self.count();
        }
        if fell & if self.ppu.cgb && self.sc & 2 != 0 { 4 } else { 0x80 } != 0 {
            self.serial();
        }
        let beat = self.beat_bit();
        if (from ^ to) & beat != 0 {
            self.apu.run_to(self.now);
            if to & beat == 0 { self.apu.beat() } else { self.apu.half_beat() }
        }
    }
    fn beat_bit(&self) -> u16 {
        if self.double { 0x2000 } else { 0x1000 }
    }
    fn count(&mut self) {
        let t = &mut self.timer;
        t.tima = t.tima.wrapping_add(1);
        if t.tima == 0 {
            t.tima = t.tma;
            t.reload = 1;
        }
    }

    // MARK: The cable

    fn serial(&mut self) {
        self.tock = !self.tock;
        if self.tock || self.sc & 0x81 != 0x81 {
            return;
        }
        // (With nothing on the other end, what comes in is ones.)
        let answer = self.printer.as_ref().map_or(0xFF, |p| p.answer);
        if self.bits == 0 {
            self.sent = self.sb;
        }
        self.sb = self.sb << 1 | answer >> (7 - self.bits) & 1;
        self.bits += 1;
        if self.bits == 8 {
            self.bits = 0;
            self.sc &= 0x7F;
            self.iflag |= 8;
            let v = self.sent;
            match &mut self.printer {
                Some(p) => p.byte(v, self.now),
                None => self.say(v),
            }
        }
    }
    /// Tests, and people writing programs, send words down the cable for want of anywhere else.
    fn say(&mut self, v: u8) {
        if v == b'\n' || self.said.len() >= 200 {
            let l = std::mem::take(&mut self.said);
            if l.trim().len() > 1 {
                self.messages.push(l);
            }
        }
        if (32..127).contains(&v) { self.said.push(v as char) } else if v != b'\n' { self.said.clear() }
    }

    // MARK: DMA

    fn oam_dma(&mut self) {
        let o = &mut self.oam;
        if o.next >= 0xA0 {
            o.next = o.next.wrapping_add(1);
            self.ppu.filled = self.oam.next;
            if self.oam.next == IDLE {
                self.ppu.freed();
            }
            return;
        }
        let (i, from) = (o.next, o.from);
        let v = match from {
            0x8000..=0x9FFF => self.ppu.vram[self.ppu.vram_at(from)],
            // (There's nothing past $DFFF but the same memory again: or on a Color, nothing.)
            0xE000.. => if self.ppu.cgb { 0xFF } else { self.fetch(from & !0x2000) },
            _ => self.fetch(from),
        };
        self.ppu.oam[i as usize] = v;
        if !self.watches.is_empty() {
            self.note(0xFE00 + i as u16, v, 0, true, true);
        }
        self.oam.next += 1;
        self.oam.from = from.wrapping_add(1);
        self.ppu.filled = self.oam.next;
    }
    /// If an address is on the same wires as what sprite DMA's reading from, where it gets to instead: 0 for nowhere.
    fn clash(&self, a: u16) -> Option<u16> {
        if self.oam.next == IDLE || a >= 0xFE00 || matches!(self.oam.next, 0 | 255) || self.ppu.filling {
            return None;
        }
        let (from, cgb) = (self.oam.from, self.ppu.cgb);
        let wires = |a: u16| match a { 0x8000..=0x9FFF => 1, 0xC000.. if cgb => 2, _ => 0 };
        let last = from.wrapping_sub(1);
        if !cgb && from >= 0xE000 {
            return (wires(a) == 0).then_some(last & !0x2000);
        }
        if cgb && a >= 0xC000 {
            return if wires(from) == 1 { None } else if (0xC000..0xE000).contains(&from) { Some(last) } else { Some(last & 0x1000 | a & 0xFFF | 0xC000) };
        }
        if cgb && from >= 0xE000 {
            return if wires(a) == 1 { None } else { Some(0) };
        }
        (wires(a) == wires(from)).then_some(last)
    }

    /// The Color's, once an instruction's first byte has been read: the processor waits for it.
    fn video_dma(&mut self) {
        let step = if self.double { 4 } else { 2 };
        self.ppu.filling = true;
        self.advance(step);
        while self.hdma.now {
            let (from, to) = (self.hdma.from, self.hdma.to);
            for _ in 0..16 {
                self.ppu.clash = 0xFFFF;
                let v = match self.hdma.from {
                    0x8000..=0x9FFF | 0xE000.. => 0xFF,
                    a => self.fetch(a),
                };
                self.hdma.from = self.hdma.from.wrapping_add(1);
                self.advance(step);
                let to = self.hdma.to & 0x1FFF & self.ppu.clash;
                let i = self.ppu.vram_at(to);
                self.ppu.vram[i] = v;
                if self.ppu.no_vram_write {
                    self.ppu.vram[i ^ 0x2000] = v;
                }
                if !self.watches.is_empty() {
                    self.note(0x8000 | to, v, 0, true, true);
                }
                self.hdma.to = self.hdma.to.wrapping_add(1);
            }
            let c = Copied { line: self.ppu.line, from: self.place(from), to: self.place(0x8000 | to & 0x1FFF), count: 16, kind: if self.hdma.lines { 2 } else { 1 } };
            let n = self.copying.len();
            match self.copying.last_mut() {
                Some(l) if l.kind == 1 && c.kind == 1 && l.from + l.count == c.from => l.count += 16,
                _ if n < 512 => self.copying.push(c),
                _ => {}
            }
            self.hdma.left = self.hdma.left.wrapping_sub(1) & 0x7F;
            let done = self.hdma.left == 0x7F || self.hdma.to == 0;
            if done {
                self.hdma.lines = false;
            }
            self.hdma.now = !done && !self.hdma.lines;
        }
        self.ppu.filling = false;
        if !self.double {
            self.advance(2);
        }
    }

    // MARK: Memory

    fn boot_has(&self, a: u16) -> bool {
        self.booting && (a < 0x100 || self.ppu.cgb && (0x200..0x900).contains(&a)) && (a as usize) < self.boot.len()
    }
    /// What's in the ROM, the cartridge's memory or the console's: which is all DMA can get at too.
    #[inline]
    fn fetch(&mut self, a: u16) -> u8 {
        match a {
            0..=0x7FFF => {
                if self.booting && self.boot_has(a) {
                    return self.boot[a as usize];
                }
                self.cart.rom[self.mapper.banks[a as usize >> 14] | a as usize & 0x3FFF]
            }
            0xA000..=0xBFFF => self.mapper.read(a, self.now),
            0xC000..=0xFDFF => self.wram[self.wram_at(a)],
            _ => 0xFF,
        }
    }
    fn wram_at(&self, a: u16) -> usize {
        let i = a as usize & 0x1FFF;
        if i < 0x1000 { i } else { i & 0xFFF | (self.wbank.max(1) as usize) << 12 }
    }

    /// What the processor gets.
    fn get(&mut self, a: u16) -> u8 {
        let a = match self.clash(a) {
            Some(0) => return 0xFF,
            Some(at) => at,
            None => a,
        };
        match a {
            0x8000..=0x9FFF => if self.ppu.no_vram_read { 0xFF } else { self.ppu.vram[self.ppu.vram_at(a)] },
            0xFE00..=0xFEFF => {
                if !self.ppu.cgb && self.ppu.no_oam_write {
                    self.sprite_bug_read(a);
                    0xFF
                } else if self.oam.next != IDLE && (self.oam.next != 0 || self.oam.again) || self.ppu.no_oam_read {
                    0xFF
                } else if a < 0xFEA0 {
                    self.ppu.oam[a as usize & 0xFF]
                } else {
                    self.nowhere(a)
                }
            }
            0xFF00..=0xFFFF => self.io(a),
            _ => self.fetch(a),
        }
    }
    /// Past the end of sprite memory.
    fn nowhere(&self, a: u16) -> u8 {
        if self.ppu.cgb { a as u8 & 0xF0 | a as u8 >> 4 & 15 } else { 0 }
    }
    fn put(&mut self, a: u16, v: u8) {
        let a = match self.clash(a) {
            Some(0) => return,
            // (What's written gets in the way of what DMA's reading, and is what sprite memory gets.)
            Some(_) if !(self.ppu.cgb && a >= 0xC000 && !(0xC000..0xE000).contains(&self.oam.from)) => {
                let from = self.oam.from;
                let to = &mut self.ppu.oam[self.oam.next as usize - 1];
                *to = if self.ppu.cgb && (0x8000..0xA000).contains(&from) { 0 } else if !self.ppu.cgb && from >= 0xC000 { *to & v } else { v };
                return;
            }
            Some(at) => at,
            None => a,
        };
        match a {
            0..=0x7FFF => self.mapper.control(a, v, self.now),
            0x8000..=0x9FFF => {
                if !self.ppu.no_vram_write {
                    let i = self.ppu.vram_at(a);
                    self.ppu.vram[i] = v;
                }
            }
            0xA000..=0xBFFF => self.mapper.write(a, v, self.now),
            0xC000..=0xFDFF => {
                let i = self.wram_at(a);
                self.wram[i] = v;
            }
            0xFE00..=0xFEFF => {
                if self.ppu.no_oam_write {
                    self.sprite_bug(a);
                } else if a < 0xFEA0 && self.oam.next == IDLE {
                    self.ppu.oam[a as usize & 0xFF] = v;
                }
            }
            0xFF00.. => self.set_io(a, v),
        }
    }

    /// The older consoles' sprite memory's spoilt by anything with its address going by while it's being looked through.
    fn sprite_bug(&mut self, a: u16) {
        let row = self.ppu.row as usize;
        if self.ppu.cgb || !(0xFE00..0xFF00).contains(&a) || !(8..160).contains(&row) {
            return;
        }
        let o = &mut self.ppu.oam;
        let (x, y, z) = (word(o, row), word(o, row - 8), word(o, row - 4));
        o[row..row + 2].copy_from_slice(&((x ^ z) & (y ^ z) ^ z).to_le_bytes());
        o.copy_within(row - 6..row, row + 2);
    }
    /// Reading's worse, and differently so by which row it's at. (SameBoy's author worked out how.)
    fn sprite_bug_read(&mut self, a: u16) {
        let row = self.ppu.row as usize;
        if !(0xFE00..0xFF00).contains(&a) || !(8..160).contains(&row) {
            return;
        }
        let pocket = self.model == Model::Pocket;
        let o = &mut self.ppu.oam;
        // The words so many before.
        let w = |n: usize| word(o, row - n * 2);
        match row & 0x18 {
            0x10 if row < 0x98 => {
                let (a, b, c, d) = (w(8), w(4), w(0), w(2));
                let v = b & (a | c | d) | a & c & d;
                o[row - 8..row - 6].copy_from_slice(&v.to_le_bytes());
                o.copy_within(row - 8..row, row - 16);
            }
            0 if row < 0x98 => {
                let (a, b, c, d, e) = (w(0), w(2), w(4), w(8), w(16));
                let v = match row {
                    0x40 if !pocket => { let (f, g) = (w(7), w(3)); c & (e | d | !g & f | b | a) | b & d & e }
                    0x20 if !pocket => c & (a | b | d | e) | a & b & d & e,
                    0x60 => c & (a | b | d | e) | b & d & e,
                    _ if pocket => c & (a | b | d | e) | b & d & e,
                    _ => c | a & b & d & e,
                };
                o[row - 8..row - 6].copy_from_slice(&v.to_le_bytes());
                o.copy_within(row - 8..row, row - 16);
                o.copy_within(row - 8..row, row - 32);
            }
            _ => {
                let v = (w(4) | w(0) & w(2)).to_le_bytes();
                o[row..row + 2].copy_from_slice(&v);
                o[row - 8..row - 6].copy_from_slice(&v);
            }
        }
        o.copy_within(row - 8..row, row);
        if row == 0x80 || pocket && row == 0x40 {
            o.copy_within(row..row + 8, 0);
        }
    }

    // MARK: Registers

    fn pads(&self) -> u8 {
        let player = self.sgb.as_ref().map_or(0, |s| s.player);
        let down = match player { 0 => self.buttons as u8, 1 => (self.buttons >> 8) as u8, _ => 0 };
        let mut low = 15;
        if self.joypad & 0x10 == 0 {
            low &= !(down >> 4);
        }
        if self.joypad & 0x20 == 0 {
            low &= !(down & 15);
        }
        // (Asked about nobody, a Super Game Boy says which player it's on.)
        if self.joypad & 0x30 == 0x30 {
            low = 15 - player;
        }
        0xC0 | self.joypad | low
    }
    pub fn press(&mut self, buttons: u16) {
        let was = self.pads();
        self.buttons = buttons;
        if was & !self.pads() & 15 != 0 {
            self.iflag |= 16;
        }
    }

    fn io(&mut self, a: u16) -> u8 {
        if (0xFF10..0xFF40).contains(&a) || matches!(a, 0xFF76 | 0xFF77) {
            self.apu.run_to(self.now);
            if a < 0xFF40 {
                return self.apu.read(a as usize - 0xFF10);
            }
        }
        self.look_io(a)
    }
    fn look_io(&self, a: u16) -> u8 {
        let cgb = self.ppu.cgb;
        let colour = self.ppu.colour;
        match a as u8 {
            0x00 => self.pads(),
            0x01 => self.sb,
            0x02 => self.sc | if colour { 0x7C } else { 0x7E },
            0x04 => (self.timer.count >> 8) as u8,
            0x05 => if self.timer.reload == 1 { 0 } else { self.timer.tima },
            0x06 => self.timer.tma,
            0x07 => self.timer.tac | 0xF8,
            0x0F => self.iflag | 0xE0,
            r @ 0x10..=0x3F => self.apu.peek(r as usize - 0x10),
            0x46 => self.oam.register,
            0x4C if cgb && self.booting => self.key0,
            0x4D if colour => (self.double as u8) << 7 | 0x7E | self.prepare as u8,
            0x55 if colour => if self.hdma.lines || self.hdma.now { self.hdma.left } else { 0x80 | self.hdma.left },
            // (There's nobody else's light to see.)
            0x56 if colour => self.rp | 0x3E,
            0x70 if colour => self.wbank | 0xF8,
            0x72 | 0x73 if cgb => self.spare[a as usize & 1],
            0x74 if colour => self.spare[2],
            0x75 if cgb => self.spare[3] | 0x8F,
            0x76 | 0x77 if cgb => self.apu.making(a & 1 != 0),
            r @ (0x40..=0x4B | 0x4F | 0x68..=0x6C) => self.ppu.read(r),
            0x80..=0xFE => self.high[a as usize & 0x7F],
            0xFF => self.ie,
            _ => 0xFF,
        }
    }

    fn set_io(&mut self, a: u16, v: u8) {
        let colour = self.ppu.colour;
        match a as u8 {
            0x00 => {
                let was = self.pads();
                self.joypad = v & 0x30;
                if let Some(s) = &mut self.sgb {
                    if s.wire(v, &self.ppu.shown) {
                        self.compose();
                    }
                }
                if was & !self.pads() & 15 != 0 {
                    self.iflag |= 16;
                }
            }
            0x01 => self.sb = v,
            0x02 => {
                self.bits = 0;
                if self.tock {
                    self.serial();
                }
                self.sc = v & if colour { 0x83 } else { 0x81 };
            }
            0x04 => {
                self.timer.wait = 4;
                self.divide(0);
            }
            0x05 => {
                if self.timer.reload != 2 {
                    self.timer.tima = v;
                    self.timer.reload = 0;
                }
            }
            0x06 => {
                self.timer.tma = v;
                if self.timer.reload != 0 {
                    self.timer.tima = v;
                }
            }
            0x07 => {
                let t = &self.timer;
                let up = |tac: u8| tac & 4 != 0 && t.count & TAPS[(tac & 3) as usize] != 0;
                let fell = up(t.tac) && !up(v);
                self.timer.tac = v & 7;
                if fell {
                    self.count();
                }
            }
            0x0F => self.iflag = v & 0x1F,
            r @ 0x10..=0x3F => {
                self.apu.run_to(self.now);
                self.apu.write(r as usize - 0x10, v, self.timer.count & self.beat_bit() != 0);
            }
            0x46 => {
                self.oam.register = v;
                self.oam.again = !matches!(self.oam.next, IDLE | 0xA0);
                (self.oam.next, self.oam.wait, self.oam.from) = (255, 2, (v as u16) << 8);
                (self.ppu.busy, self.ppu.filled) = (true, 255);
                self.ppu.update();
                if self.copying.len() < 512 {
                    self.copying.push(Copied { line: self.ppu.line, from: self.place((v as u16) << 8), to: 0xFE00, count: 160, kind: 0 });
                }
            }
            0x4C if self.ppu.cgb && self.booting => {
                self.key0 = v;
            }
            0x4D if colour => self.prepare = v & 1 != 0,
            0x50 => {
                if v & 1 != 0 && self.booting {
                    self.booted();
                }
            }
            0x51 if colour => {
                self.hdma.from = self.hdma.from & 0xF0 | (v as u16) << 8;
                if v >= 0xE0 {
                    self.hdma.from |= 0xF000;
                }
            }
            0x52 if colour => self.hdma.from = self.hdma.from & 0xFF00 | v as u16 & 0xF0,
            0x53 if colour => self.hdma.to = self.hdma.to & 0xF0 | (v as u16) << 8,
            0x54 if colour => self.hdma.to = self.hdma.to & 0xFF00 | v as u16 & 0xF0,
            0x55 if colour => {
                self.hdma.left = v & 0x7F;
                if v & 0x80 == 0 && self.hdma.lines {
                    self.hdma.lines = false;
                    return;
                }
                self.hdma.lines = v & 0x80 != 0;
                // (Between lines already, one's done at once.)
                self.hdma.now = !self.hdma.lines || self.ppu.stat & 3 == 0 && !self.ppu.at_edge();
            }
            0x56 if colour => self.rp = v & 0xC1,
            0x70 if colour => self.wbank = v & 7,
            0x72 | 0x73 if self.ppu.cgb => self.spare[a as usize & 1] = v,
            0x74 if colour => self.spare[2] = v,
            0x75 if self.ppu.cgb => self.spare[3] = v & 0x70,
            r @ (0x40..=0x4B | 0x4F | 0x68..=0x6C) => self.ppu.write(r, v),
            0x80..=0xFE => self.high[a as usize & 0x7F] = v,
            0xFF => self.ie = v,
            _ => {}
        }
    }
    /// The boot ROM's finished with, and what it said about colour holds from here on.
    fn booted(&mut self) {
        self.booting = false;
        if self.ppu.cgb {
            self.ppu.colour = self.key0 & 0x0C == 0;
        }
    }

    // MARK: From outside

    /// Where an address is, with the bank that's there now.
    pub fn place(&self, a: u16) -> u32 {
        let m = &self.mapper;
        place::new(match a {
            _ if self.boot_has(a) => place::BOOT,
            0..=0x7FFF => (m.banks[a as usize >> 14] >> 14) as u16,
            0x8000..=0x9FFF => self.ppu.bank as u16,
            0xA000..=0xBFFF => (m.bank >> 13) as u16,
            0xD000..=0xDFFF | 0xF000..=0xFDFF => self.wbank.max(1) as u16,
            _ => 0,
        }, a)
    }
    pub fn spot(&self, p: u32) -> Spot {
        let (b, a) = (place::bank(p) as usize, p as usize & 0xFFFF);
        if b == place::BOOT as usize {
            return if a < self.boot.len() { Spot::Boot(a) } else { Spot::Nothing };
        }
        match a {
            0..=0x7FFF => Spot::Rom((b << 14 | a & 0x3FFF) & (self.cart.rom.len() - 1)),
            0x8000..=0x9FFF => Spot::Vram((b & self.ppu.cgb as usize) << 13 | a & 0x1FFF),
            0xA000..=0xBFFF => if self.mapper.ram.is_empty() { Spot::Nothing } else { Spot::Save((b << 13 | a & 0x1FFF) % self.mapper.ram.len()) },
            0xC000..=0xFDFF => Spot::Wram(if a & 0x1000 == 0 { a & 0xFFF } else { b.max(1) % 8 << 12 | a & 0xFFF }),
            0xFE00..=0xFE9F => Spot::Oam(a & 0xFF),
            0xFF80..=0xFFFE => Spot::High(a & 0x7F),
            0xFF00.. => Spot::Io(a as u16),
            _ => Spot::Nothing,
        }
    }
    /// An address with its bank: any without one is wherever the processor sees it now.
    pub fn full(&self, p: u32) -> u32 {
        if place::is(p) { p } else { self.place(p as u16) }
    }
    pub fn peek8(&self, p: u32) -> u8 {
        let p = self.full(p);
        // (A clock or a sensor's there instead of memory.)
        if (0xA000..0xC000).contains(&(p & 0xFFFF)) && p == self.place(p as u16) && self.mapper.slot(p as u16).is_none() {
            return self.mapper.look(p as u16, self.now);
        }
        match self.spot(p) {
            Spot::Rom(i) => self.cart.rom[i],
            Spot::Boot(i) => self.boot[i],
            Spot::Vram(i) => self.ppu.vram[i],
            Spot::Save(i) => self.mapper.ram[i],
            Spot::Wram(i) => self.wram[i],
            Spot::Oam(i) => self.ppu.oam[i],
            Spot::High(i) => self.high[i],
            Spot::Io(a) => self.look_io(a),
            Spot::Nothing => if (0xFEA0..0xFF00).contains(&(p & 0xFFFF)) { self.nowhere(p as u16) } else { 0xFF },
        }
    }
    /// Changes memory, ROM too, without the machine noticing. False if there's nothing there to change.
    pub fn poke8(&mut self, p: u32, v: u8) -> bool {
        let p = self.full(p);
        match self.spot(p) {
            Spot::Rom(i) => Arc::make_mut(&mut self.cart).rom[i] = v,
            Spot::Vram(i) => self.ppu.vram[i] = v,
            Spot::Save(i) => {
                self.mapper.ram[i] = v;
                self.mapper.written = true;
            }
            Spot::Wram(i) => self.wram[i] = v,
            Spot::Oam(i) => self.ppu.oam[i] = v,
            Spot::High(i) => self.high[i] = v,
            Spot::Io(a) => self.set_io(a, v),
            Spot::Boot(_) | Spot::Nothing => return false,
        }
        true
    }
    /// Whether there's memory somewhere, that a program could be in.
    pub fn is_memory(&self, p: u32) -> bool {
        !matches!(self.spot(self.full(p)), Spot::Nothing | Spot::Io(_))
    }
    pub fn canonical(&self, p: u32) -> u32 {
        place::fold(self.full(p))
    }

    #[cold]
    fn note(&mut self, a: u16, value: u8, was: u8, write: bool, dma: bool) {
        let p = self.place(a);
        let at = place::fold(p);
        for w in &self.watches {
            if at.wrapping_sub(w.from) < w.length && if write { w.write } else { w.read } {
                self.seen.push(Seen { id: w.id, address: p, value, was, write, dma });
            }
        }
    }

    /// Puts the last picture together as colours.
    pub fn compose(&mut self) {
        let border = self.border && self.sgb.is_some();
        let (w, h) = if border { (256, 224) } else { (WIDTH, HEIGHT) };
        self.frame.width = w;
        self.frame.height = h;
        self.frame.pixels.resize(w * h, 0xFF00_0000);
        if let Some(s) = &self.sgb {
            return s.compose(&mut self.frame, &self.ppu.shown, border);
        }
        for (to, p) in self.frame.pixels.iter_mut().zip(&self.ppu.shown) {
            *to = if p & GREY != 0 { self.shades[(p & 3) as usize] } else { rgb(*p) };
        }
    }

    /// The divider, as the boot ROM leaves it.
    pub fn set_divider(&mut self, v: u16) {
        self.timer.count = v & !3;
        self.timer.wait = 4 - (v & 3) as u8;
    }
    /// Which half of the buttons are asked for.
    pub fn set_pads(&mut self, v: u8) {
        self.joypad = v;
    }
    pub fn divider(&self) -> u16 {
        self.timer.count
    }
    /// TIMA, TMA and TAC.
    pub fn timer(&self) -> [u8; 3] {
        [self.timer.tima, self.timer.tma, self.timer.tac]
    }
    /// The Color's DMA: whether it's going, where from and to, and how many bytes are left.
    pub fn video_copy(&self) -> (bool, u16, u16, u32) {
        let h = &self.hdma;
        (h.lines, h.from, 0x8000 | h.to & 0x1FFF, if h.lines { (h.left as u32 + 1) * 16 } else { 0 })
    }
    pub fn sprite_copy(&self) -> (bool, u16) {
        (self.oam.next != IDLE, (self.oam.register as u16) << 8)
    }
    /// Colours for a program that has none of its own: see boot.rs.
    pub fn hand_over(&mut self, colour: bool) {
        self.key0 = if colour { 0x80 } else { 4 };
        self.booted();
        self.ppu.by_place = !(colour && self.ppu.cgb);
    }
}

fn word(o: &[u8; 160], i: usize) -> u16 {
    u16::from_le_bytes([o[i], o[i + 1]])
}

/// Fifteen bits as RGBA.
pub fn rgb(c: u16) -> u32 {
    let e = |v: u16| { let v = v as u32 & 31; v << 3 | v >> 2 };
    0xFF00_0000 | e(c >> 10) << 16 | e(c >> 5) << 8 | e(c)
}

impl Bus for Board {
    fn read(&mut self, a: u16) -> u8 {
        self.catch_up();
        let v = self.get(a);
        if !self.watches.is_empty() {
            self.note(a, v, v, false, false);
        }
        self.pending = 4;
        v
    }
    fn write(&mut self, a: u16, v: u8) {
        if !self.watches.is_empty() {
            let was = self.peek8(a as u32);
            self.note(a, v, was, true, false);
        }
        if a >= 0xFF00 {
            return self.write_io(a, v);
        }
        self.catch_up();
        self.put(a, v);
        self.pending = 4;
    }
    fn idle(&mut self) {
        self.pending += 4;
    }
    fn idle_at(&mut self, a: u16) {
        self.catch_up();
        self.sprite_bug(a);
        self.pending = 4;
    }
    fn fetched(&mut self) {
        if self.hdma.now {
            self.video_dma();
        }
    }
    fn waiting(&mut self) -> u8 {
        self.ie & self.iflag & 0x1F
    }
    fn halt_cycle(&mut self, first: bool) -> u8 {
        let long = self.ppu.cgb || first;
        if !long {
            self.advance(2);
        }
        let w = self.waiting();
        let resting = self.resting > 0;
        self.advance(if long { 4 } else { 2 });
        if resting && self.resting == 0 && w == 0 {
            (self.halted, self.ppu.halted) = (false, false);
            return ENOUGH;
        }
        w
    }
    fn write_choosing(&mut self, a: u16, v: u8) -> u8 {
        let ie = self.ie;
        self.catch_up();
        let was = self.iflag;
        self.put(a, v);
        self.pending = 4;
        ie & if a == 0xFF0F { was } else { self.iflag } & 0x1F
    }
    fn taken(&mut self, bit: u8) {
        self.advance(2);
        self.pending -= 2;
        self.iflag &= !(1 << bit);
    }
    fn settle(&mut self) {
        self.catch_up();
    }
    fn halt(&mut self, on: bool) {
        (self.halted, self.ppu.halted) = (on, on);
        if on {
            self.hdma.due = self.ppu.stat & 3 != 0;
            return;
        }
        self.resting = 0;
        self.wake();
    }
    fn stop(&mut self, pc: u16) -> (bool, Stopped) {
        self.catch_up();
        let held = self.pads() & 15 != 15;
        let turning = self.prepare && self.ppu.colour && !held;
        let interrupts = self.waiting() != 0;
        if !held {
            self.timer.wait = 4;
            self.divide(0);
            self.hdma.due = self.ppu.stat & 3 != 0;
        }
        if !interrupts {
            self.read(pc);
        }
        if turning {
            self.catch_up();
            if self.double {
                self.turn();
            } else {
                (self.turning, self.frozen) = (6, 1);
            }
            if !interrupts {
                (self.resting, self.frozen) = (0x20008, 5);
            }
            self.prepare = false;
        } else if !held {
            (self.stopped, self.ppu.halted, self.ppu.resting) = (true, true, !self.ppu.cgb);
            return (!interrupts, Stopped::Off);
        }
        self.wake();
        if interrupts {
            return (false, Stopped::On);
        }
        (self.halted, self.ppu.halted) = (true, true);
        self.hdma.due = self.ppu.stat & 3 != 0;
        (true, Stopped::Halted)
    }
    fn stopped_cycle(&mut self) -> bool {
        self.pending = 0;
        self.advance(4);
        if self.pads() & 15 == 15 {
            return true;
        }
        (self.stopped, self.ppu.halted, self.ppu.resting) = (false, false, false);
        self.wake();
        self.advance(8);
        false
    }
}

impl Board {
    /// The processor's going again: a line that ended while it wasn't has its turn now.
    fn wake(&mut self) {
        if self.hdma.lines && self.hdma.due && self.ppu.stat & 3 == 0 {
            self.hdma.now = true;
        }
    }

    /// Exactly when in a cycle a register changes differs from one to the next, and between consoles: a program that writes to one
    /// as a line's being drawn can see it.
    fn write_io(&mut self, a: u16, v: u8) {
        let cgb = self.ppu.cgb;
        let r = a as u8;
        let at = |s: &mut Self, by: i32, v: u8| {
            // (As long as there's that much time to have it in.)
            let n = (s.pending + by).max(0);
            s.pending -= n;
            s.advance(n);
            s.set_io(a, v);
        };
        let double = self.double;
        // So much of it for a dot, and then all of it.
        let twice = |s: &mut Self, first: u8| {
            s.catch_up();
            s.set_io(a, first);
            s.advance(1);
            s.pending -= 1;
            s.set_io(a, v);
        };
        match (r, cgb) {
            (0x0F, _) => at(self, 1, v),
            (0x45, true) if !double => at(self, 1, v),
            (0x4B, true) if !double => at(self, 1, v),
            (0x42, false) => at(self, -1, v),
            (0x43, false) => at(self, -2, v),
            (0x43, true) if double => at(self, -2, v),
            // Both at once, which for a palette is whichever's darker.
            (0x47..=0x49, false) if self.model != Model::Super => {
                let was = self.look_io(a);
                at(self, -2, v | was);
                self.advance(1);
                self.pending -= 1;
                self.set_io(a, v);
            }
            (0x47..=0x49, false) => at(self, -1, v),
            (0x47..=0x49, true) if !double => at(self, -2, v),
            (0x40, false) => {
                let mut was = self.ppu.lcdc;
                let n = (self.pending - 2).max(0);
                self.pending -= n;
                self.advance(n);
                if v & ppu::OBJ_ON == 0 && (self.ppu.fetching || self.model != Model::Pocket && self.ppu.x == 0) {
                    was &= !ppu::OBJ_ON;
                }
                self.set_io(a, was | v & ppu::BG_ON);
                self.advance(1);
                self.pending -= 1;
                self.set_io(a, v);
                if was & !v & ppu::WIN_ON != 0 && self.ppu.window_fresh {
                    self.ppu.no_window_dot();
                }
            }
            (0x40, true) => {
                let was = self.ppu.lcdc;
                let late = ppu::BG_ON | ppu::LCD_ON;
                if double {
                    at(self, -2, v & !late | was & late);
                    self.ppu.tile_glitch = (v ^ was) & ppu::LOW_TILES != 0;
                    self.advance(2);
                    self.pending -= 2;
                    self.ppu.tile_glitch = false;
                    self.set_io(a, v);
                } else {
                    at(self, 0, v);
                    if was & !v & ppu::LOW_TILES != 0 {
                        self.ppu.tile_glitch = true;
                        self.advance(1);
                        self.pending -= 1;
                        self.ppu.tile_glitch = false;
                    }
                }
            }
            // For a moment it's as if every bit had been written.
            (0x41, false) => {
                self.catch_up();
                let first = if self.ppu.at_edge() && self.ppu.stat & 0x28 == 8 { !0x20 } else { 0xFF };
                twice(self, first);
            }
            (0x41, true) => {
                self.catch_up();
                let (was, late) = (self.ppu.stat, if double { 8 } else { 0x40 });
                twice(self, was & late | v & !late);
            }
            (0x4B, false) => {
                self.catch_up();
                self.set_io(a, v);
                self.ppu.wx_moving(true);
                self.advance(1);
                self.pending -= 1;
                self.ppu.wx_moving(false);
            }
            _ => at(self, 0, v),
        }
        // Whatever's been borrowed from this cycle, or lent to it, comes out in the next.
        self.pending += 4;
    }
}

impl Sync for Board {
    fn sync(&mut self, s: &mut State) {
        macro_rules! all { ($($f:ident)*) => { $(self.$f.sync(s);)* } }
        all!(ppu apu mapper);
        if let Some(x) = &mut self.sgb {
            x.sync(s);
        }
        self.printer.sync(s);
        s.bytes(&mut self.wram[..]);
        s.bytes(&mut self.high);
        all!(booting now double half prepare pending ie iflag timer oam hdma halted stopped turning frozen resting wbank sb sc sent bits tock joypad buttons rp key0 spare);
        // (Nothing in a file should be able to send it off the end of anything.)
        self.timer.wait = self.timer.wait.clamp(1, 4);
        self.bits &= 7;
        if s.loading() {
            self.seen.clear();
            self.messages.clear();
            self.said.clear();
            self.copying.clear();
            self.frame_ready = false;
            self.compose();
        }
    }
}
