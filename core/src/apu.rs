//! The sound: two square waves, one of them with a sweep, a wave of the
//! program's own, and noise.
//!
//! It runs at 2 MHz, which is as finely as anything in it happens, and is
//! caught up whenever something looks at it or changes it. The slow parts,
//! the lengths, envelopes and sweep, are clocked by the divider that the
//! timers use, so that comes from outside: see `beat` and `half_beat`.

use crate::state::{State, Sync};
use crate::sync_fields;

/// What the host's given: a pair of numbers this many times a second.
pub const SAMPLE_HZ: u32 = 48_000;
/// The clocks of the machine (8 MHz) to one of these (2 MHz).
pub const STEP: u64 = 4;
const TICKS: u32 = 2_097_152;
pub const CHANNELS: [&str; 4] = ["Pulse 1", "Pulse 2", "Wave", "Noise"];

// Registers, from $FF10.
pub const NR10: usize = 0x00;
pub const NR30: usize = 0x0A;
pub const NR32: usize = 0x0C;
pub const NR43: usize = 0x12;
pub const NR50: usize = 0x14;
pub const NR51: usize = 0x15;
pub const NR52: usize = 0x16;
/// The bits of each that always read as 1.
const ONES: [u8; 0x17] = [0x80, 0x3F, 0x00, 0xFF, 0xBF, 0xFF, 0x3F, 0x00, 0xFF, 0xBF, 0x7F, 0xFF, 0x9F, 0xFF, 0xBF, 0xFF, 0xFF, 0x00, 0x00, 0xBF, 0x00, 0x00, 0x70];
const DUTIES: [u8; 4] = [0b1000_0000, 0b1000_0001, 0b1110_0001, 0b0111_1110];

#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub on: bool,
    /// Eleven bits; and where it's got to in going round.
    pub frequency: u16,
    pub at: u8,
    left: u16,
    /// It's just gone on to its next step.
    fresh: bool,
    /// How long it was before its first.
    delay: u16,
    /// It hasn't made anything of its own since it started.
    hushed: bool,
    pub volume: u8,
    /// Beats until the envelope moves; whether it's about to; and whether it's gone as far as it goes.
    count: u8,
    due: bool,
    locked: bool,
    up: bool,
    pub length: u16,
    pub timed: bool,
    /// What it's making, from 0 to 15.
    pub out: u8,
}
sync_fields!(Voice { on, frequency, at, left, fresh, delay, hushed, volume, count, due, locked, up, length, timed, out });

#[derive(Default)]
pub struct Sweep {
    count: u8,
    shadow: u16,
    addend: u16,
    /// The last sum that was finished, which writing the register looks at again.
    done: u16,
    /// 1 MHz cycles until the sum's begun, and then until it's done.
    begins: u8,
    working: u8,
    /// Just after the channel's started: what it goes by can't change yet.
    held: u8,
    whole: bool,
    /// There's nothing to work out, so it's done as it's begun.
    at_once: bool,
}
sync_fields!(Sweep { count, shadow, addend, done, begins, working, held, whole, at_once });

pub struct Apu {
    pub cgb: bool,
    pub regs: [u8; 0x17],
    pub voices: [Voice; 4],
    sweep: Sweep,
    pub wave: [u8; 16],
    /// The byte the wave's playing from, and whether it was got just now.
    byte: u8,
    fetched: bool,
    /// The noise's shift register, and what clocks it.
    pub noise: u16,
    noise_count: u16,
    noise_fresh: bool,
    /// Which quarter of a cycle the noise is on; whether it's been counting, and with its converter on; and whether it's counted since it was last started.
    align: u8,
    counting: bool,
    mute_start: bool,
    stepped: bool,
    now: u64,
    /// Which half of a 1 MHz cycle it is.
    phase: bool,
    pub beats: u8,
    /// Turned on with the divider's bit already up, the first beat isn't one.
    skip: u8,
    // On the way to the host: sums over 192nds of a millisecond, then a filter to four times fewer.
    sum: [i32; 2],
    count: u32,
    part: u32,
    line: [[f32; 32]; 2],
    end: u8,
    quarter: u8,
    held: [f32; 2],
    mix: [[i32; 2]; 4],
    pub output: Vec<i16>,
    pub muted: u8,
    pub levels: [i16; 4],
}

/// What keeps everything above 20 kHz out, going from 192 kHz to 48.
fn taps() -> &'static [f32; 32] {
    static T: std::sync::OnceLock<[f32; 32]> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let raw: [f64; 32] = std::array::from_fn(|i| {
            let x = i as f64 - 15.5;
            let window = 0.42 + 0.5 * (std::f64::consts::PI * x / 16.0).cos() + 0.08 * (2.0 * std::f64::consts::PI * x / 16.0).cos();
            let a = std::f64::consts::PI * x * 0.23;
            a.sin() / a * window
        });
        let all: f64 = raw.iter().sum();
        raw.map(|v| (v / all) as f32)
    })
}

impl Apu {
    pub fn new(cgb: bool) -> Apu {
        // (What's in the wave memory when it's switched on is different on every console: this is what one had.)
        let wave = if cgb { std::array::from_fn(|i| if i & 1 == 0 { 0 } else { 0xFF }) } else { [0x84, 0x40, 0x43, 0xAA, 0x2D, 0x78, 0x92, 0x3C, 0x60, 0x59, 0x59, 0xB0, 0x34, 0xB8, 0x2E, 0xDA] };
        Apu {
            cgb, regs: [0; 0x17], voices: Default::default(), sweep: Sweep::default(), wave, byte: 0, fetched: false, noise: 0, noise_count: 0, noise_fresh: false, align: 0, counting: false, mute_start: false, stepped: false, now: 0, phase: false, beats: 0, skip: 0,
            sum: [0; 2], count: 0, part: 0, line: [[0.0; 32]; 2], end: 0, quarter: 0, held: [0.0; 2], mix: [[0; 2]; 4], output: vec![], muted: 0, levels: [0; 4],
        }
    }
    pub fn on(&self) -> bool {
        self.regs[NR52] & 0x80 != 0
    }
    /// Whether a channel's converter is: which is all that lets it be on.
    pub fn converter(&self, n: usize) -> bool {
        if n == 2 { self.regs[NR30] & 0x80 != 0 } else { self.regs[n * 5 + 2] & 0xF8 != 0 }
    }
    /// The note a channel's playing, or how often the noise shifts.
    pub fn hz(&self, n: usize) -> f64 {
        match n {
            3 => { let v = self.regs[NR43]; 524_288.0 / if v & 7 == 0 { 1.0 } else { 2.0 * (v & 7) as f64 } / 2f64.powi((v >> 4) as i32) },
            _ => (if n == 2 { 65_536.0 } else { 131_072.0 }) / (2048 - self.voices[n].frequency) as f64,
        }
    }

    // MARK: Going along

    pub fn run_to(&mut self, now: u64) {
        let ticks = (now.saturating_sub(self.now)) / STEP;
        self.now += ticks * STEP;
        let mut left = ticks as u32;
        while left > 0 {
            // (As far as the next thing to happen it's all the same.)
            let same = self.same().min(left);
            if same > 0 {
                self.pass(same);
                left -= same;
            } else {
                self.tick();
                left -= 1;
            }
        }
    }
    /// How long until something happens.
    fn same(&self) -> u32 {
        let mut n = (TICKS - 1).saturating_sub(self.part) / (SAMPLE_HZ * 4);
        if self.on() {
            let s = &self.sweep;
            if s.begins > 0 || s.working > 0 || s.at_once {
                return 0;
            }
            for v in &self.voices[..3] {
                if v.on {
                    n = n.min(v.left as u32);
                }
            }
            if self.counting {
                n = n.min((self.voices[3].left as u32).saturating_sub(1));
            }
        }
        n
    }
    fn pass(&mut self, n: u32) {
        self.phase ^= n & 1 != 0;
        if self.on() {
            self.align = self.align.wrapping_add(n as u8);
            self.sweep.held = self.sweep.held.saturating_sub(n as _);
            for v in &mut self.voices[..3] {
                if v.on {
                    v.fresh = false;
                    v.left -= n as u16;
                }
            }
            self.fetched = false;
            if self.counting {
                self.noise_fresh = false;
                self.voices[3].left -= n as u16;
            }
        }
        for m in &self.mix {
            self.sum[0] += m[0] * n as i32;
            self.sum[1] += m[1] * n as i32;
        }
        self.count += n;
        self.part += SAMPLE_HZ * 4 * n;
    }

    #[inline]
    fn tick(&mut self) {
        self.phase = !self.phase;
        if self.on() {
            self.align = self.align.wrapping_add(1);
            self.sweep_tick();
            for n in 0..2 {
                let v = &mut self.voices[n];
                if v.on {
                    v.fresh = v.left == 0;
                    if v.left == 0 {
                        v.left = (v.frequency ^ 0x7FF) * 2 + 1;
                        v.at = (v.at + 1) & 7;
                        v.hushed = false;
                        self.pulse(n);
                    } else {
                        v.left -= 1;
                    }
                }
            }
            self.fetched = false;
            let v = &mut self.voices[2];
            if v.on {
                if v.left == 0 {
                    v.left = v.frequency ^ 0x7FF;
                    v.at = (v.at + 1) & 31;
                    self.byte = self.wave[v.at as usize / 2];
                    self.fetched = true;
                    self.sample();
                } else {
                    v.left -= 1;
                }
            }
            // (Once it's been started it never stops counting, whether or not there's anything to hear.)
            if self.counting {
                self.noise_fresh = false;
                self.voices[3].left -= 1;
                if self.voices[3].left == 0 {
                    self.voices[3].left = self.divisor();
                    self.noise_fresh = true;
                    if self.count_noise() && self.voices[3].on {
                        self.shift();
                    }
                }
            }
        }
        for m in &self.mix {
            self.sum[0] += m[0];
            self.sum[1] += m[1];
        }
        self.count += 1;
        self.part += SAMPLE_HZ * 4;
        if self.part >= TICKS {
            self.part -= TICKS;
            self.sample_out();
        }
    }
    /// True if the bit it goes by rose.
    fn count_noise(&mut self) -> bool {
        let bit = self.regs[NR43] >> 4;
        let was = self.noise_count >> bit & 1;
        self.noise_count = (self.noise_count + 1) & 0x3FFF;
        self.stepped = true;
        was == 0 && self.noise_count >> bit & 1 != 0
    }
    fn sweep_tick(&mut self) {
        let s = &mut self.sweep;
        if !self.phase {
            let mut one = 1;
            if s.begins > 1 {
                s.begins -= 1;
                one = 0;
            } else {
                let now = s.begins > 0 && s.working == 0 && s.at_once;
                s.at_once = false;
                one -= std::mem::take(&mut s.begins);
                if now {
                    self.add_up();
                }
            }
            let s = &mut self.sweep;
            if s.working > 0 && (self.regs[NR10] & 7 != 0 || s.whole) {
                if s.working > one {
                    s.working -= one;
                } else {
                    s.working = 0;
                    self.add_up();
                }
            }
        }
        self.sweep.held = self.sweep.held.saturating_sub(1);
    }
    fn divisor(&self) -> u16 {
        match self.regs[NR43] & 7 { 0 => 2, n => (n as u16) << 2 }
    }
    fn shift(&mut self) {
        let r = &mut self.noise;
        let bit = !(*r ^ *r >> 1) & 1;
        let mask = if self.regs[NR43] & 8 != 0 { 0x4040 } else { 0x4000 };
        *r = *r >> 1 & !mask | if bit != 0 { mask } else { 0 };
        self.hiss();
    }

    // MARK: What each is making

    fn set(&mut self, n: usize, v: u8) {
        self.voices[n].out = v;
        self.place(n);
    }
    /// Where a channel comes out, and how loud.
    fn place(&mut self, n: usize) {
        let v = if self.on() && self.converter(n) { self.voices[n].out as i32 * 2 - 15 } else { 0 };
        self.levels[n] = if self.voices[n].on { self.voices[n].out as i16 } else { 0 };
        let muted = self.muted >> n & 1 != 0;
        let (to, loud) = (self.regs[NR51], self.regs[NR50]);
        self.mix[n] = [(to >> (4 + n) & 1, loud >> 4 & 7), (to >> n & 1, loud & 7)].map(|(on, loud)| if on != 0 && !muted { v * (loud as i32 + 1) } else { 0 });
    }
    pub fn place_all(&mut self) {
        (0..4).for_each(|n| self.place(n));
    }
    fn pulse(&mut self, n: usize) {
        let v = &self.voices[n];
        if v.hushed {
            return;
        }
        let high = DUTIES[(self.regs[n * 5 + 1] >> 6) as usize] >> v.at & 1 != 0;
        self.set(n, if v.on && high { v.volume } else { 0 });
    }
    fn sample(&mut self) {
        let v = &self.voices[2];
        let b = if v.at & 1 == 0 { self.byte >> 4 } else { self.byte & 15 };
        self.set(2, if v.on { b >> [4, 0, 1, 2][(self.regs[NR32] >> 5 & 3) as usize] } else { 0 });
    }
    fn hiss(&mut self) {
        let v = &self.voices[3];
        self.set(3, if v.on && self.noise & 1 != 0 { v.volume } else { 0 });
    }
    fn refresh(&mut self, n: usize) {
        match n { 2 => self.sample(), 3 => self.hiss(), _ => self.pulse(n) }
    }
    fn off(&mut self, n: usize) {
        self.voices[n].on = false;
        self.set(n, 0);
    }

    // MARK: The slow parts

    /// The divider's bit fell: 512 times a second.
    pub fn beat(&mut self) {
        if !self.on() {
            return;
        }
        match self.skip {
            1 => return self.skip = 2,
            2 => self.skip = 0,
            _ => self.beats = self.beats.wrapping_add(1),
        }
        if self.beats & 7 == 7 {
            for n in [0, 1, 3] {
                if !self.voices[n].due {
                    self.voices[n].count = self.voices[n].count.wrapping_sub(1) & 7;
                }
            }
        }
        for n in [0, 1, 3] {
            if std::mem::take(&mut self.voices[n].due) {
                self.envelope(n);
            }
        }
        if self.beats & 1 == 1 {
            for n in 0..4 {
                let v = &mut self.voices[n];
                if v.timed && v.length > 0 {
                    v.length -= 1;
                    if v.length == 0 {
                        self.off(n);
                    }
                }
            }
        }
        if self.beats & 3 == 3 {
            self.sweep.count = (self.sweep.count + 1) & 7;
            self.slide();
        }
    }
    /// And when it rises, between them: envelopes get ready.
    pub fn half_beat(&mut self) {
        if !self.on() {
            return;
        }
        for n in [0, 1, 3] {
            let e = self.regs[n * 5 + 2];
            if self.voices[n].on && self.voices[n].count == 0 {
                self.ready(n, e & 7 != 0, e & 8 != 0);
                self.voices[n].count = e & 7;
            }
        }
    }
    fn ready(&mut self, n: usize, due: bool, up: bool) {
        let v = &mut self.voices[n];
        if v.due == due {
            return;
        }
        if due {
            v.due = true;
            v.locked = v.volume == 15 && up || v.volume == 0 && !up;
            v.up = up;
        } else {
            v.due = false;
        }
    }
    fn envelope(&mut self, n: usize) {
        let e = self.regs[n * 5 + 2];
        let v = &mut self.voices[n];
        if v.locked || e & 7 == 0 {
            return;
        }
        v.volume = (if e & 8 != 0 { v.volume.wrapping_add(1) } else { v.volume.wrapping_sub(1) }) & 15;
        if v.on {
            self.refresh(n);
        }
    }

    fn slide(&mut self) {
        let r = self.regs[NR10];
        if r & 0x70 == 0 || self.sweep.count != 7 {
            return;
        }
        if r & 7 != 0 {
            self.voices[0].frequency = self.sweep.shadow.wrapping_add(self.sweep.addend).wrapping_add((r >> 3 & 1) as u16) & 0x7FF;
        }
        let s = &mut self.sweep;
        if s.held == 0 {
            s.addend = self.voices[0].frequency >> (r & 7);
        }
        s.working = r & 7;
        s.begins = 1;
        s.whole = r & 7 == 0;
        s.at_once = s.whole;
        s.count = (r >> 4 & 7) ^ 7;
    }
    /// The sum's done: too high, and the channel stops.
    fn add_up(&mut self) {
        let down = self.regs[NR10] & 8 != 0;
        let s = &mut self.sweep;
        if s.held == 0 {
            s.shadow = self.voices[0].frequency;
        }
        if down {
            s.addend ^= 0x7FF;
        }
        s.done = s.addend;
        if !down && s.shadow + s.addend > 0x7FF {
            self.off(0);
        }
    }
    /// Its register's written as it's working.
    fn meddle_sweep(&mut self, was: u8, v: u8) {
        let s = &mut self.sweep;
        if s.begins == 2 {
            s.working = v & 7;
            if s.working == 0 {
                s.begins = 0;
            }
        }
        if v & 7 != 0 && was & 7 == 0 && !self.phase && s.working > 1 {
            s.working -= 1;
        }
    }

    // MARK: Registers

    pub fn read(&mut self, r: usize) -> u8 {
        match r {
            NR52 => self.regs[NR52] & 0x80 | 0x70 | (0..4).fold(0, |v, n| v | (self.voices[n].on as u8) << n),
            0..=0x15 => self.regs[r] | ONES[r],
            // The wave: while it's playing, all that can be got at is where it's playing from.
            0x20..=0x2F => match self.wave_slot(r) { Some(i) => self.wave[i], None => 0xFF },
            _ => 0xFF,
        }
    }
    pub fn peek(&self, r: usize) -> u8 {
        match r {
            NR52 => self.regs[NR52] & 0x80 | 0x70 | (0..4).fold(0, |v, n| v | (self.voices[n].on as u8) << n),
            0..=0x15 => self.regs[r] | ONES[r],
            0x20..=0x2F => self.wave[r & 15],
            _ => 0xFF,
        }
    }
    fn wave_slot(&self, r: usize) -> Option<usize> {
        if !self.voices[2].on {
            return Some(r & 15);
        }
        // (And on the older console, only just as it's got.)
        (self.cgb || self.fetched).then_some(self.voices[2].at as usize / 2)
    }
    /// What all four are making: PCM12 and PCM34.
    pub fn making(&self, second: bool) -> u8 {
        let n = second as usize * 2;
        let v = |n: usize| if self.voices[n].on { self.voices[n].out } else { 0 };
        v(n) | v(n + 1) << 4
    }

    /// `high` is whether the bit of the divider that clocks it is up.
    pub fn write(&mut self, r: usize, v: u8, high: bool) {
        if (0x20..0x30).contains(&r) {
            if let Some(i) = self.wave_slot(r) {
                self.wave[i] = v;
            }
            return;
        }
        if r > NR52 {
            return;
        }
        if r == NR52 {
            return self.power(v & 0x80 != 0, high);
        }
        if !self.on() {
            // (The older console's lengths can still be set.)
            if !self.cgb {
                match r {
                    0x01 | 0x06 | 0x10 => self.voices[r / 5].length = 64 - (v & 63) as u16,
                    0x0B => self.voices[2].length = 256 - v as u16,
                    _ => {}
                }
            }
            return;
        }
        let was = std::mem::replace(&mut self.regs[r], v);
        let n = r / 5;
        match r {
            NR10 => {
                if self.sweep.working > 0 || self.sweep.begins > 0 {
                    self.meddle_sweep(was, v);
                }
                // (Having taken something away, it can't go back to adding.)
                if self.sweep.shadow + self.sweep.done + (was >> 3 & 1) as u16 > 0x7FF && v & 8 == 0 {
                    self.off(0);
                }
                self.slide();
            }
            0x01 | 0x06 => {
                self.voices[n].length = 64 - (v & 63) as u16;
            }
            0x02 | 0x07 | 0x11 => {
                if v & 0xF8 == 0 {
                    self.off(n);
                } else if self.voices[n].on {
                    self.meddle(n, was, v);
                    self.refresh(n);
                }
                self.place(n);
            }
            0x03 | 0x08 | 0x0D => self.voices[n].frequency = self.voices[n].frequency & 0x700 | v as u16,
            0x04 | 0x09 => self.start_pulse(n, v),
            NR30 => {
                if v & 0x80 == 0 {
                    self.off(2);
                }
                self.place(2);
            }
            0x0B => self.voices[2].length = 256 - v as u16,
            NR32 => {
                if self.voices[2].on {
                    self.sample();
                }
            }
            0x0E => self.start_wave(v),
            0x10 => self.voices[3].length = 64 - (v & 63) as u16,
            NR43 => {
                // (Changing which bit of the count it goes by can look like that bit rising.)
                let bit = |v: u8| self.noise_count >> (v >> 4) & 1;
                if self.voices[3].on && bit(was) == 0 && bit(v) != 0 {
                    self.shift();
                }
                if self.noise_fresh && self.counting {
                    self.voices[3].left = self.divisor();
                }
            }
            0x13 => self.start_noise(v),
            NR50 | NR51 => self.place_all(),
            _ => {}
        }
    }

    fn power(&mut self, on: bool, high: bool) {
        if on == self.on() {
            return;
        }
        let lengths = self.voices.map(|v| v.length);
        self.regs = [0; 0x17];
        self.voices = Default::default();
        self.sweep = Sweep::default();
        self.noise = 0;
        self.noise_count = 0;
        (self.counting, self.mute_start, self.align) = (false, false, 0);
        self.byte = 0;
        if !self.cgb {
            (0..4).for_each(|n| self.voices[n].length = lengths[n]);
        }
        if on {
            self.regs[NR52] = 0x80;
            self.phase = true;
            (self.beats, self.skip) = if high { (1, 1) } else { (0, 0) };
        }
        self.place_all();
    }

    /// Writing to an envelope while it's going moves the volume, in ways nobody meant it to.
    fn meddle(&mut self, n: usize, was: u8, v: u8) {
        let c = &mut self.voices[n];
        if c.due {
            c.count = v & 7;
        }
        let mut tick = v & 7 != 0 && was & 7 == 0 && !c.locked;
        if v & 15 == 8 && was & 15 == 8 && !c.locked {
            tick = true;
        }
        if (v ^ was) & 8 != 0 {
            if v & 8 != 0 {
                c.volume = if was & 7 == 0 && !c.locked { c.volume ^ 15 } else { 14u8.wrapping_sub(c.volume) & 15 };
                tick = false;
            } else {
                c.volume = 16u8.wrapping_sub(c.volume) & 15;
            }
        }
        if tick {
            c.volume = (if v & 8 != 0 { c.volume.wrapping_add(1) } else { c.volume.wrapping_sub(1) }) & 15;
        } else if v & 7 == 0 && c.due {
            self.ready(n, false, false);
        }
    }

    /// The fourth register's length bit, which all of them have. `whole` is how long it can be.
    fn time(&mut self, n: usize, v: u8, whole: u16) {
        let on = v & 0x40 != 0;
        let odd = self.beats & 1 != 0;
        let c = &mut self.voices[n];
        // (Turned on half way between two beats, it counts one at once.)
        if on && !c.timed && odd && c.length > 0 {
            c.length -= 1;
            if c.length == 0 {
                if v & 0x80 != 0 {
                    c.length = whole - 1;
                } else {
                    c.timed = on;
                    return self.off(n);
                }
            }
        }
        c.timed = on;
    }
    fn begin(&mut self, n: usize, whole: u16) {
        let v = &mut self.voices[n];
        if v.length == 0 {
            (v.length, v.timed) = (whole, false);
        }
    }

    fn start_pulse(&mut self, n: usize, v: u8) {
        let e = self.regs[n * 5 + 2];
        let phase = self.phase as u16;
        let cgb = self.cgb;
        let c = &mut self.voices[n];
        let was = c.frequency;
        c.frequency = c.frequency & 0xFF | (v as u16 & 7) << 8;
        if c.fresh && c.on {
            c.left = (c.frequency ^ 0x7FF) * 2 + 1;
        }
        let mut heard = false;
        let going = c.on;
        if v & 0x80 != 0 {
            // (A Color can go on a step as it's started. One that's going already starts a little sooner.)
            let mut more = 0;
            let far = |by: i32| (c.left as i32 - by - c.delay as i32) / 2 & 0x400 == 0;
            if !c.on {
                if cgb && v & 4 == 0 && far(0) {
                    c.at = (c.at + 1) & 7;
                    heard = true;
                }
                c.delay = 6 - phase;
            } else {
                if cgb && !c.fresh && v & 4 == 0 && far(1) {
                    c.at = (c.at + 1) & 7;
                    c.hushed = false;
                } else if cgb && c.frequency == 0x7FF && was != 0x7FF && c.hushed {
                    more = 2;
                }
                c.delay = 4 - phase + more;
            }
            c.left = (c.frequency ^ 0x7FF) * 2 + c.delay;
            c.volume = e >> 4;
            c.count = e & 7;
            (c.due, c.locked) = (false, false);
            if c.on {
                self.pulse(n);
            } else if e & 0xF8 != 0 {
                c.on = true;
                c.hushed = !heard;
                self.set(n, 0);
            }
            self.begin(n, 64);
            if n == 0 {
                let (r, cgb) = (self.regs[NR10], self.cgb);
                let s = &mut self.sweep;
                (s.at_once, s.shadow, s.done, s.addend) = (false, 0, 0, 0);
                if r & 7 != 0 {
                    s.working = r & 7;
                    s.begins = 2 + !going as u8;
                    s.whole = false;
                    s.addend = self.voices[0].frequency >> (r & 7);
                }
                s.held = 2 - self.phase as u8 + cgb as u8 * 2;
                s.count = (r >> 4 & 7) ^ 7;
            }
        }
        self.time(n, v, 64);
    }
    fn start_wave(&mut self, v: u8) {
        let dac = self.converter(2);
        let c = &mut self.voices[2];
        c.frequency = c.frequency & 0xFF | (v as u16 & 7) << 8;
        if v & 0x80 != 0 {
            // (Started again just as it's about to read, the older console's makes a mess of the start of the wave.)
            if !self.cgb && c.on && c.left == 0 {
                let from = (c.at as usize + 1) / 2 & 15;
                if from < 4 { self.wave[0] = self.wave[from] } else { self.wave.copy_within(from & !3..(from & !3) + 4, 0) }
            }
            c.at = 0;
            if c.on && c.left == 0 {
                self.byte = self.wave[0];
            }
            c.on = dac;
            c.left = (c.frequency ^ 0x7FF) + 3;
            self.begin(2, 256);
        }
        self.time(2, v, 256);
    }
    /// How long the noise is before it first counts, which depends on what it was doing, and in odd ways. (These, too, were worked out by SameBoy's author.)
    fn noise_wait(&mut self, heard: bool, on: bool) -> (u16, u16, bool) {
        let mute = std::mem::replace(&mut self.mute_start, !heard);
        let counting = std::mem::replace(&mut self.counting, true);
        let mut d = self.regs[NR43] as i32 & 7;
        let (left, align) = (self.voices[3].left, self.align & 3);
        let (mut step, mut early) = (false, false);
        if d > 1 && left == 1 {
            self.noise_count = (self.noise_count + 1) & 0x3FFF;
        } else if left == 2 && align == 0 && on {
            if d == 0 {
                d = 8;
            } else if d == 1 {
                early = !self.stepped;
                step = self.count_noise();
            }
        }
        let mut n = d * 4 + 6;
        n += match (align, d) {
            (1 | 3, 0) => if counting { -1 } else { 1 },
            (3, 1) if !on => 1,
            (3, _) => -3,
            (1, 1) if on => -5,
            (1, _) => -1,
            (_, 0) => 0,
            (2, _) => -2,
            (_, 1) => if on && self.regs[NR43] & 0xF0 == 0 { -4 } else { 0 },
            _ => -4,
        };
        if align == 0 {
            if d > 1 {
                n += if heard { 0 } else { 4 };
            } else if counting && !on {
                n += if d == 1 { -4 } else if mute { 28 } else { 0 };
            }
        }
        if early {
            n -= 4;
        }
        self.stepped = false;
        (n.max(1) as u16, if d == 0 && on && align == 3 { 0x55 } else { 0 }, step)
    }
    fn start_noise(&mut self, v: u8) {
        if v & 0x80 != 0 {
            let e = self.regs[0x11];
            let on = self.voices[3].on;
            let (wait, seed, step) = self.noise_wait(e & 0xF8 != 0, on);
            let c = &mut self.voices[3];
            c.left = wait;
            c.volume = e >> 4;
            c.count = e & 7;
            (c.due, c.locked) = (false, false);
            self.noise = seed;
            if e & 0xF8 != 0 {
                c.on = true;
            }
            if step {
                self.shift();
            }
            self.hiss();
            self.begin(3, 64);
        }
        self.time(3, v, 64);
    }

    // MARK: On its way out

    fn sample_out(&mut self) {
        let n = self.count.max(1) as f32;
        self.count = 0;
        let end = self.end as usize;
        for side in 0..2 {
            self.line[side][end] = std::mem::take(&mut self.sum[side]) as f32 / n;
        }
        self.end = (self.end + 1) & 31;
        self.quarter = (self.quarter + 1) & 3;
        if self.quarter != 0 {
            return;
        }
        let t = taps();
        // (There's a capacitor in the way out, that takes away anything that doesn't change.)
        let leak = 0.99634;
        for side in 0..2 {
            let l = &self.line[side];
            let v: f32 = (0..32).map(|i| l[(self.end as usize + i) & 31] * t[i]).sum();
            let out = v - self.held[side];
            self.held[side] = v - out * leak;
            // Four channels at 15, times 8, is as loud as it gets.
            self.output.push((out * (26_000.0 / 480.0)).clamp(-32768.0, 32767.0) as i16);
        }
        // (If nobody's taking it, there's no use in keeping it.)
        if self.output.len() > 1 << 20 {
            self.output.clear();
        }
    }
}

impl Sync for Apu {
    fn sync(&mut self, s: &mut State) {
        self.regs.sync(s);
        self.voices.sync(s);
        self.sweep.sync(s);
        self.wave.sync(s);
        self.byte.sync(s);
        self.fetched.sync(s);
        self.noise.sync(s);
        self.noise_count.sync(s);
        self.noise_fresh.sync(s);
        self.align.sync(s);
        self.counting.sync(s);
        self.mute_start.sync(s);
        self.stepped.sync(s);
        self.now.sync(s);
        self.phase.sync(s);
        self.beats.sync(s);
        self.skip.sync(s);
        self.sum.sync(s);
        self.count.sync(s);
        self.part.sync(s);
        self.line.sync(s);
        self.end.sync(s);
        self.quarter.sync(s);
        self.held.sync(s);
        if s.loading() {
            self.output.clear();
            self.place_all();
        }
    }
}
