//! What's inside a cartridge besides its ROM: the chip that switches banks,
//! the memory a battery keeps, and what some have as well: clocks, tilt
//! sensors, a rumble motor, a light for talking to other cartridges, a camera.

use crate::board::HZ;
use crate::camera::Camera;
use crate::cart::{Cart, Chip};
use crate::state::{State, Sync};
use crate::sync_fields;

/// The MBC3's clock: seconds, minutes, hours, then nine bits of days with whether it's stopped and has overflowed.
#[derive(Clone, Default)]
pub struct Clock {
    pub now: [u8; 5],
    pub latched: [u8; 5],
    latch: u8,
    /// How far through the second it is, in the machine's clocks.
    part: u64,
    /// When it was last brought up to date.
    at: u64,
}
sync_fields!(Clock { now, latched, latch, part, at });

const LIMITS: [u8; 5] = [0x3F, 0x3F, 0x1F, 0xFF, 0xC1];

impl Clock {
    fn stopped(&self) -> bool {
        self.now[4] & 0x40 != 0
    }
    fn run_to(&mut self, now: u64) {
        let by = now - self.at;
        self.at = now;
        if self.stopped() {
            return;
        }
        self.part += by;
        while self.part >= HZ {
            self.part -= HZ;
            self.tick();
        }
    }
    /// A second. (Numbers there shouldn't be go on up to where they've no more bits, and carry nothing.)
    fn tick(&mut self) {
        let n = &mut self.now;
        n[0] = (n[0] + 1) & 0x3F;
        if n[0] != 60 {
            return;
        }
        n[0] = 0;
        n[1] = (n[1] + 1) & 0x3F;
        if n[1] != 60 {
            return;
        }
        n[1] = 0;
        n[2] = (n[2] + 1) & 0x1F;
        if n[2] != 24 {
            return;
        }
        n[2] = 0;
        self.day();
    }
    fn day(&mut self) {
        let n = &mut self.now;
        n[3] = n[3].wrapping_add(1);
        if n[3] == 0 {
            if n[4] & 1 != 0 {
                n[4] |= 0x80;
            }
            n[4] ^= 1;
        }
    }
    /// Time that went by while it was off.
    pub fn skip(&mut self, seconds: u64) {
        if self.stopped() {
            return;
        }
        // (The most it can count is 512 days: after that it's only whether it went over.)
        let days = (seconds / 86400).min(1100);
        (0..days).for_each(|_| self.day());
        (0..seconds % 86400).for_each(|_| self.tick());
    }
}

/// The HuC3's: minutes and days, asked for and set a digit at a time.
#[derive(Clone, Default)]
pub struct Counter {
    pub minutes: u16,
    pub days: u16,
    part: u64,
    at: u64,
    pub alarm: [u8; 12],
    index: u8,
    read: u8,
    flags: u8,
}
sync_fields!(Counter { minutes, days, part, at, alarm, index, read, flags });

impl Counter {
    fn run_to(&mut self, now: u64) {
        self.part += now - self.at;
        self.at = now;
        while self.part >= HZ * 60 {
            self.part -= HZ * 60;
            self.skip(1);
        }
    }
    pub fn skip(&mut self, minutes: u64) {
        let all = self.minutes as u64 + minutes;
        (self.minutes, self.days) = ((all % 1440) as u16, self.days.wrapping_add((all / 1440) as u16));
    }
    fn command(&mut self, v: u8) {
        let i = self.index as usize;
        match v >> 4 {
            1 => {
                self.read = match i { 0..=2 => (self.minutes >> (i * 4)) as u8 & 15, 3..=6 => (self.days >> ((i - 3) * 4)) as u8 & 15, 0x58..=0x63 => self.alarm[i - 0x58], _ => 0 };
                self.index = self.index.wrapping_add(1);
            }
            2 | 3 => {
                let put = |w: &mut u16, n: usize| *w = *w & !(15 << (n * 4)) | (v as u16 & 15) << (n * 4);
                match i { 0..=2 => put(&mut self.minutes, i), 3..=6 => put(&mut self.days, i - 3), 0x58..=0x63 => self.alarm[i - 0x58] = v & 15, _ => {} }
                if v >> 4 == 3 {
                    self.index = self.index.wrapping_add(1);
                }
            }
            4 => self.index = self.index & 0xF0 | v & 15,
            5 => self.index = self.index & 0x0F | v << 4,
            6 => {
                self.flags = v & 15;
                self.read = if v & 15 == 2 { 1 } else { 0 };
            }
            _ => {}
        }
    }
}

/// The MBC7's tilt sensor and its EEPROM of 128 words.
#[derive(Clone, Default)]
pub struct Tilt {
    pub x: i16,
    pub y: i16,
    latched: [u16; 2],
    ready: bool,
    pins: u8,
    shift: u32,
    count: u8,
    out: u32,
    write: bool,
}
sync_fields!(Tilt { x, y, latched, ready, pins, shift, count, out, write });

impl Tilt {
    fn read(&self, a: u16) -> u8 {
        match a >> 4 & 15 {
            2 => self.latched[0] as u8,
            3 => (self.latched[0] >> 8) as u8,
            4 => self.latched[1] as u8,
            5 => (self.latched[1] >> 8) as u8,
            6 => 0,
            8 => self.pins & 0xC2 | (self.out >> 16 & 1) as u8,
            _ => 0xFF,
        }
    }
    fn write(&mut self, a: u16, v: u8, ram: &mut [u8]) -> bool {
        match a >> 4 & 15 {
            0 if v == 0x55 => {
                self.latched = [0x8000; 2];
                self.ready = true;
            }
            1 if v == 0xAA && std::mem::take(&mut self.ready) => {
                // (Level is $81D0, and gravity's about $70 either way.)
                self.latched = [self.x, self.y].map(|t| (0x81D0 + t as i32 * 0x70 / 256) as u16);
            }
            8 => return self.pins(v, ram),
            _ => {}
        }
        false
    }
    /// The EEPROM's wires: 7 selects it, 6 is its clock, and 1 what's sent. True if it wrote something.
    fn pins(&mut self, v: u8, ram: &mut [u8]) -> bool {
        let rose = v & 0x40 != 0 && self.pins & 0x40 == 0;
        let was = self.pins;
        self.pins = v;
        if v & 0x80 == 0 {
            (self.shift, self.count) = (0, 0);
            return false;
        }
        if was & 0x80 == 0 {
            self.out = 0x1_FFFF;
        }
        if !rose {
            return false;
        }
        let bit = v as u32 >> 1 & 1;
        self.out = self.out << 1 | 1;
        // (Nothing starts until there's a 1.)
        if self.count == 0 && bit == 0 {
            return false;
        }
        self.shift = self.shift << 1 | bit;
        self.count += 1;
        // A 1, two bits of what to do, and eight of where; then sixteen of what, for those that write.
        if self.count == 11 {
            let (op, at) = (self.shift >> 8 & 3, (self.shift & 0x7F) as usize * 2);
            match (op, self.shift >> 6 & 3) {
                (2, _) => {
                    self.out = (ram[at] as u32) << 8 | ram[at + 1] as u32;
                    self.count = 0;
                    return false;
                }
                (0, 3) => self.write = true,
                (0, 0) => self.write = false,
                (0, 2) if self.write => {
                    ram.fill(0xFF);
                    self.out = 0x1_FFFF;
                    self.count = 0;
                    return true;
                }
                (3, _) if self.write => {
                    ram[at..at + 2].fill(0xFF);
                    self.out = 0x1_FFFF;
                    self.count = 0;
                    return true;
                }
                (1, _) | (0, 1) => return false,
                _ => {}
            }
            self.count = 0;
        } else if self.count == 27 {
            let (op, at, v) = (self.shift >> 24 & 3, (self.shift >> 16 & 0x7F) as usize * 2, self.shift as u16);
            self.count = 0;
            self.out = 0x1_FFFF;
            if self.write {
                let v = v.to_be_bytes();
                if op == 1 { ram[at..at + 2].copy_from_slice(&v) } else { ram.chunks_exact_mut(2).for_each(|c| c.copy_from_slice(&v)) }
                return true;
            }
        }
        false
    }
}

pub struct Mapper {
    pub chip: Chip,
    /// What's in the cartridge's memory.
    pub ram: Vec<u8>,
    /// Whether it's been written to since the host last looked: it takes this, to know to keep it.
    pub written: bool,
    /// Whether the memory's switched on; or for some chips, what's there instead.
    pub on: u8,
    /// What's been written to the chip's registers.
    pub low: u16,
    pub high: u8,
    pub mode: bool,
    /// Where in the ROM each half of what the processor sees of it is.
    pub banks: [usize; 2],
    /// And in the memory.
    pub bank: usize,
    mask: usize,
    pub clock: Clock,
    pub counter: Counter,
    pub tilt: Tilt,
    pub camera: Option<Box<Camera>>,
    pub has_clock: bool,
    has_motor: bool,
    /// Whether the motor's on; and for how long since it was last asked about.
    pub motor: bool,
    motor_at: u64,
    motor_for: u64,
}

impl Mapper {
    pub fn new(c: &Cart) -> Mapper {
        let mut m = Mapper {
            chip: c.chip, ram: vec![0xFF; c.ram], written: false, on: 0, low: 1, high: 0, mode: false, banks: [0, 0x4000], bank: 0, mask: c.rom.len() - 1,
            clock: Clock::default(), counter: Counter::default(), tilt: Tilt::default(), camera: (c.chip == Chip::Camera).then(Box::default), has_clock: c.clock, has_motor: c.rumble, motor: false, motor_at: 0, motor_for: 0,
        };
        m.switch();
        m
    }

    /// Works out what's where.
    fn switch(&mut self) {
        let (low, high) = (self.low as usize, self.high as usize);
        let (mut first, mut second, mut ram) = (0, low, high);
        match self.chip {
            Chip::None => (second, ram) = (1, 0),
            Chip::Mbc1 | Chip::Multicart => {
                let shift = if self.chip == Chip::Mbc1 { 5 } else { 4 };
                // (Five bits decide whether it's 0, which can't be there, however many are used.)
                second = high << shift | low.max(1) & ((1 << shift) - 1);
                (first, ram) = if self.mode { (high << shift, high) } else { (0, 0) };
            }
            Chip::Mbc2 => (second, ram) = (if low & 15 == 0 { 1 } else { low & 15 }, 0),
            Chip::Mbc3 => second = if low == 0 { 1 } else { low },
            Chip::Mbc5 => {
                if self.has_motor {
                    ram &= 7;
                }
            }
            Chip::Mbc7 => ram = 0,
            Chip::Camera => ram &= 15,
            Chip::HuC1 | Chip::HuC3 => {}
        }
        self.banks = [first << 14 & self.mask, second << 14 & self.mask];
        self.bank = if self.ram.is_empty() { 0 } else { (ram << 13) % self.ram.len().next_multiple_of(0x2000) };
    }

    /// Writing to where the ROM is.
    pub fn control(&mut self, a: u16, v: u8, now: u64) {
        match self.chip {
            Chip::None => return,
            Chip::Mbc1 | Chip::Multicart => match a >> 13 {
                0 => self.on = (v & 15 == 10) as u8,
                1 => self.low = v as u16 & 31,
                2 => self.high = v & 3,
                _ => self.mode = v & 1 != 0,
            },
            Chip::Mbc2 => match a >> 8 & 0x41 {
                0 => self.on = (v & 15 == 10) as u8,
                1 => self.low = v as u16 & 15,
                _ => return,
            },
            Chip::Mbc3 => match a >> 13 {
                0 => self.on = (v & 15 == 10) as u8,
                // (The newer one, which only one game has, has a bit more.)
                1 => self.low = v as u16 & if self.mask >= 0x20_0000 { 0xFF } else { 0x7F },
                2 => self.high = v & 15,
                _ => {
                    self.clock.run_to(now);
                    if v & 1 != 0 && self.clock.latch & 1 == 0 {
                        self.clock.latched = self.clock.now;
                    }
                    self.clock.latch = v;
                }
            },
            Chip::Mbc5 => match a >> 12 {
                0 | 1 => self.on = (v == 10) as u8,
                2 => self.low = self.low & 0x100 | v as u16,
                3 => self.low = self.low & 0xFF | (v as u16 & 1) << 8,
                4 | 5 => {
                    self.high = v & 15;
                    if self.has_motor {
                        self.motor_to(v & 8 != 0, now);
                    }
                }
                _ => return,
            },
            Chip::Mbc7 => match a >> 13 {
                0 => self.on = self.on & 2 | (v & 15 == 10) as u8,
                1 => self.low = v as u16 & 0x7F,
                2 => self.on = self.on & 1 | ((v == 0x40) as u8) << 1,
                _ => return,
            },
            Chip::Camera => match a >> 13 {
                0 => self.on = (v & 15 == 10) as u8,
                1 => self.low = v as u16 & 0x3F,
                2 => self.high = v & 0x1F,
                _ => return,
            },
            Chip::HuC1 => match a >> 13 {
                0 => self.on = if v & 15 == 14 { 14 } else { 10 },
                1 => self.low = v as u16 & 0x3F,
                2 => self.high = v & 3,
                _ => return,
            },
            Chip::HuC3 => match a >> 13 {
                0 => self.on = v & 15,
                1 => self.low = v as u16 & 0x7F,
                2 => self.high = v & 15,
                _ => return,
            },
        }
        self.switch();
    }

    /// Where in its memory something the processor sees at $A000 is, if it's memory that's there.
    pub fn slot(&self, a: u16) -> Option<usize> {
        let on = match self.chip {
            Chip::HuC3 => matches!(self.on, 0 | 10),
            Chip::HuC1 => self.on != 14,
            Chip::Camera => self.high & 16 == 0,
            Chip::Mbc3 => self.on != 0 && self.high < 8,
            Chip::Mbc7 => false,
            Chip::None => true,
            _ => self.on != 0,
        };
        (on && !self.ram.is_empty()).then(|| (self.bank + (a as usize & 0x1FFF)) % self.ram.len())
    }
    pub fn read(&mut self, a: u16, now: u64) -> u8 {
        if self.chip == Chip::Mbc3 && self.on != 0 && self.high >= 8 {
            return if self.has_clock && self.high < 13 { self.clock.latched[self.high as usize - 8] } else { 0xFF };
        }
        self.look(a, now)
    }
    /// The same, without its making any difference.
    pub fn look(&self, a: u16, now: u64) -> u8 {
        match self.chip {
            Chip::Mbc2 => self.slot(a).map_or(0xFF, |i| self.ram[i] | 0xF0),
            Chip::Mbc3 if self.on != 0 && (8..13).contains(&self.high) && self.has_clock => self.clock.latched[self.high as usize - 8],
            Chip::Mbc7 => if self.on == 3 && a < 0xB000 { self.tilt.read(a) } else { 0xFF },
            Chip::Camera if self.high & 16 != 0 => if a & 0x7F == 0 { self.camera.as_ref().map_or(0, |c| c.status(now)) } else { 0 },
            // (While it's taking a picture its memory's busy.)
            Chip::Camera if self.camera.as_ref().is_some_and(|c| c.status(now) & 1 != 0) => 0,
            Chip::HuC1 if self.on == 14 => 0xC0,
            Chip::HuC3 => match self.on {
                0 | 10 => self.slot(a).map_or(0xFF, |i| self.ram[i]),
                12 => 0x80 | self.counter.read,
                13 => 1,
                _ => 0xFF,
            },
            _ => self.slot(a).map_or(0xFF, |i| self.ram[i]),
        }
    }
    pub fn write(&mut self, a: u16, v: u8, now: u64) {
        match self.chip {
            Chip::Mbc3 if self.high >= 8 => {
                if self.on != 0 && self.high < 13 && self.has_clock {
                    self.clock.run_to(now);
                    let i = self.high as usize - 8;
                    self.clock.now[i] = v & LIMITS[i];
                    if i == 0 {
                        self.clock.part = 0;
                    }
                    self.written = true;
                }
            }
            Chip::Mbc7 => {
                if self.on == 3 && a < 0xB000 {
                    self.written |= self.tilt.write(a, v, &mut self.ram);
                }
            }
            Chip::Camera if self.high & 16 != 0 => {
                if let Some(c) = &mut self.camera {
                    self.written |= c.write(a & 0x7F, v, now, &mut self.ram);
                }
            }
            Chip::HuC1 if self.on == 14 => {}
            Chip::HuC3 if self.on == 11 => {
                self.counter.run_to(now);
                self.counter.command(v);
                self.written |= matches!(v >> 4, 2 | 3);
            }
            Chip::HuC3 if self.on != 10 => {}
            Chip::Camera if self.on == 0 => {}
            _ => {
                if let Some(i) = self.slot(a) {
                    let v = if self.chip == Chip::Mbc2 { v | 0xF0 } else { v };
                    self.written |= self.ram[i] != v;
                    self.ram[i] = v;
                }
            }
        }
    }

    fn motor_to(&mut self, on: bool, now: u64) {
        if self.motor {
            self.motor_for += now - self.motor_at;
        }
        (self.motor, self.motor_at) = (on, now);
    }
    /// How much of the time since this was last asked the motor's been on.
    pub fn shaking(&mut self, now: u64, since: u64) -> f64 {
        self.motor_to(self.motor, now);
        std::mem::take(&mut self.motor_for) as f64 / (now - since).max(1) as f64
    }

    pub fn run_to(&mut self, now: u64) {
        match self.chip {
            Chip::Mbc3 if self.has_clock => self.clock.run_to(now),
            Chip::HuC3 => self.counter.run_to(now),
            _ => {}
        }
    }

    // MARK: What's kept

    /// What a battery would keep: the memory, then the clock and what time it is, as other emulators have it.
    pub fn kept(&mut self, now: u64, time: i64) -> Vec<u8> {
        self.run_to(now);
        let mut v = self.ram.clone();
        if self.has_clock {
            if self.chip == Chip::HuC3 {
                v.extend(self.counter.minutes.to_le_bytes());
                v.extend(self.counter.days.to_le_bytes());
                v.extend(self.counter.alarm);
            } else {
                self.clock.now.iter().chain(&self.clock.latched).for_each(|b| v.extend((*b as u32).to_le_bytes()));
            }
            v.extend(time.to_le_bytes());
        }
        v
    }
    /// Puts it back. (Others' can be of other sizes, and have only half of the time.)
    pub fn load(&mut self, d: &[u8], now: u64, time: i64) -> bool {
        if d.is_empty() || self.ram.is_empty() && !self.has_clock {
            return false;
        }
        let n = self.ram.len().min(d.len());
        self.ram[..n].copy_from_slice(&d[..n]);
        if self.chip == Chip::Mbc2 {
            self.ram.iter_mut().for_each(|b| *b |= 0xF0);
        }
        let rest = &d[n..];
        let when = |b: &[u8]| b.iter().rev().fold(0i64, |v, b| v << 8 | *b as i64);
        let past = |then: i64| (time - then).max(0) as u64;
        if self.has_clock && self.chip == Chip::HuC3 && rest.len() >= 24 {
            self.counter.run_to(now);
            self.counter.minutes = u16::from_le_bytes([rest[0], rest[1]]).min(1439);
            self.counter.days = u16::from_le_bytes([rest[2], rest[3]]);
            self.counter.alarm.copy_from_slice(&rest[4..16]);
            self.counter.skip(past(when(&rest[16..24])) / 60);
        } else if self.has_clock && rest.len() >= 44 {
            self.clock.run_to(now);
            for i in 0..5 {
                (self.clock.now[i], self.clock.latched[i]) = (rest[i * 4] & LIMITS[i], rest[20 + i * 4] & LIMITS[i]);
            }
            self.clock.skip(past(when(&rest[40..rest.len().min(48)])));
        }
        true
    }
    /// What's in another, kept: for when it's switched off and on.
    pub fn carry(&mut self, was: &mut Mapper, now: u64) {
        was.run_to(now);
        self.ram.clone_from(&was.ram);
        self.written = was.written;
        self.clock = Clock { at: 0, latch: 0, ..was.clock.clone() };
        self.counter = Counter { at: 0, ..was.counter.clone() };
        (self.tilt.x, self.tilt.y) = (was.tilt.x, was.tilt.y);
        if let (Some(a), Some(b)) = (&mut self.camera, &was.camera) {
            a.scene.clone_from(&b.scene);
        }
    }
}

impl Sync for Mapper {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.ram);
        self.on.sync(s);
        self.low.sync(s);
        self.high.sync(s);
        self.mode.sync(s);
        self.clock.sync(s);
        self.counter.sync(s);
        self.tilt.sync(s);
        if let Some(c) = &mut self.camera {
            c.sync(s);
        }
        self.motor.sync(s);
        self.motor_at.sync(s);
        self.motor_for.sync(s);
        if s.loading() {
            self.switch();
        }
    }
}
