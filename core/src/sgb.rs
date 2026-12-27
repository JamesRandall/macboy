//! What a Super Game Boy adds: commands that come in on the buttons' wires,
//! which colour the picture a square at a time, put a border round it and
//! let more than one person play. It does what the commands ask, without
//! the SNES they'd be run on: so programs and sounds for that go nowhere.

use crate::board::rgb;
use crate::ppu::{Frame, HEIGHT, WIDTH};
use crate::state::{State, Sync};

/// Where the picture goes in the border.
const LEFT: usize = 48;
const TOP: usize = 40;

pub struct Sgb {
    packet: [u8; 16 * 7],
    bits: u16,
    /// Waiting for the start of a packet, or for the wires to go up between two bits.
    ready: bool,
    up: bool,
    stop: bool,
    last: u8,
    pub players: u8,
    pub player: u8,
    palettes: [[u16; 4]; 4],
    /// Which palette each square of the picture uses.
    squares: [u8; 360],
    /// What games send ahead to choose from.
    library: Vec<u16>,
    layouts: Vec<u8>,
    tiles: Vec<u8>,
    map: Vec<u8>,
    colours: [u16; 64],
    has_border: bool,
    /// 1 keeps the last picture, 2 is black, and 3 the first colour.
    mask: u8,
    kept: Vec<u16>,
    /// A command that's waiting to read something off the screen, and how many pictures it'll wait.
    waiting: u8,
    argument: u8,
    count: u8,
    pub commands: u32,
}

impl Default for Sgb {
    fn default() -> Sgb {
        // (Warm greys, until it's told otherwise.)
        let first = [0x6BDF, 0x3ADA, 0x214F, 0x0843];
        Sgb {
            packet: [0; 112], bits: 0, ready: false, up: true, stop: false, last: 0x30, players: 1, player: 0, palettes: [first; 4], squares: [0; 360], library: vec![0; 2048], layouts: vec![0; 0x1000], tiles: vec![0; 0x2000], map: vec![0; 0x800], colours: [0; 64], has_border: false, mask: 0,
            kept: vec![0; WIDTH * HEIGHT], waiting: 0, argument: 0, count: 0, commands: 0,
        }
    }
}

impl Sgb {
    /// Something's been written to the buttons' register. True if what's on the screen has changed.
    pub fn wire(&mut self, v: u8, shown: &[u16]) -> bool {
        let was = std::mem::replace(&mut self.last, v & 0x30);
        if v & 0x20 != 0 && was & 0x20 == 0 && self.players > 1 {
            self.player = (self.player + 1) & (self.players - 1);
        }
        match v & 0x30 {
            0x30 => self.up = true,
            // Both down: a packet starts.
            0 => {
                if self.up {
                    if self.bits as usize % 128 != 0 {
                        self.bits = 0;
                    }
                    (self.ready, self.up, self.stop) = (true, false, false);
                }
            }
            one => {
                if !self.ready || !self.up {
                    return false;
                }
                self.up = false;
                if self.stop {
                    // (Each packet ends with a 0.)
                    (self.ready, self.stop) = (false, false);
                    if one != 0x20 {
                        self.bits = 0;
                        return false;
                    }
                    let packets = if self.packet[0] >= 0xF1 { 1 } else { (self.packet[0] & 7).max(1) } as u16;
                    if self.bits >= packets * 128 {
                        self.bits = 0;
                        self.commands += 1;
                        return self.command(shown);
                    }
                    return false;
                }
                let at = self.bits as usize;
                if at < 896 {
                    let b = &mut self.packet[at / 8];
                    *b = *b & !(1 << (at & 7)) | ((one == 0x10) as u8) << (at & 7);
                    self.bits += 1;
                    self.stop = self.bits % 128 == 0;
                }
            }
        }
        false
    }

    fn command(&mut self, shown: &[u16]) -> bool {
        let p = self.packet;
        let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]) & 0x7FFF;
        match p[0] >> 3 {
            // Two palettes at once: PAL01, PAL23, PAL03 and PAL12. The first colour's everybody's.
            n @ 0..=3 => {
                let (a, b) = [(0, 1), (2, 3), (0, 3), (1, 2)][n as usize];
                (0..4).for_each(|i| self.palettes[i][0] = word(1));
                for i in 1..4 {
                    self.palettes[a][i] = word(1 + i * 2);
                    self.palettes[b][i] = word(7 + i * 2);
                }
                true
            }
            // ATTR_BLK: boxes, with what's inside, on the edge and outside.
            4 => {
                for s in p[2..].chunks_exact(6).take(p[1].min(18) as usize) {
                    let [how, pal, x0, y0, x1, y1] = s.try_into().unwrap();
                    let (inside, mut edge, outside) = (pal & 3, pal >> 2 & 3, pal >> 4 & 3);
                    let (mut on, only) = (how & 7, how & 7);
                    // (If only one side of the edge changes, the edge goes with it.)
                    if only == 1 { (on, edge) = (3, inside) }
                    if only == 4 { (on, edge) = (6, outside) }
                    for y in 0..18u8 {
                        for x in 0..20u8 {
                            let part = if x > x0 && x < x1 && y > y0 && y < y1 { (1, inside) } else if x < x0 || x > x1 || y < y0 || y > y1 { (4, outside) } else { (2, edge) };
                            if on & part.0 != 0 {
                                self.squares[y as usize * 20 + x as usize] = part.1;
                            }
                        }
                    }
                }
                true
            }
            // ATTR_LIN: whole rows and columns.
            5 => {
                for s in p[2..].iter().take(p[1].min(110) as usize) {
                    let n = (s & 31) as usize;
                    if s & 0x80 != 0 { (0..20).filter(|_| n < 18).for_each(|x| self.squares[n * 20 + x] = s >> 5 & 3) } else { (0..18).filter(|_| n < 20).for_each(|y| self.squares[y * 20 + n] = s >> 5 & 3) }
                }
                true
            }
            // ATTR_DIV: two halves, and the line between them.
            6 => {
                let n = (p[2] & 31) as usize;
                for (i, s) in self.squares.iter_mut().enumerate() {
                    let at = if p[1] & 0x40 != 0 { i / 20 } else { i % 20 };
                    *s = match at.cmp(&n) { std::cmp::Ordering::Less => p[1] >> 2 & 3, std::cmp::Ordering::Equal => p[1] >> 4 & 3, _ => p[1] & 3 };
                }
                true
            }
            // ATTR_CHR: each one in turn.
            7 => {
                let (mut x, mut y) = (p[1] as usize, p[2] as usize);
                for i in 0..(u16::from_le_bytes([p[3], p[4]]) as usize).min(360) {
                    if x >= 20 || y >= 18 || 6 + i / 4 >= p.len() {
                        break;
                    }
                    self.squares[y * 20 + x] = p[6 + i / 4] >> (6 - i % 4 * 2) & 3;
                    if p[5] & 1 == 0 {
                        x += 1;
                        if x == 20 { (x, y) = (0, y + 1) }
                    } else {
                        y += 1;
                        if y == 18 { (x, y) = (x + 1, 0) }
                    }
                }
                true
            }
            // PAL_SET: four from those sent before, and maybe a layout.
            0x0A => {
                for i in 0..4 {
                    let n = (u16::from_le_bytes([p[1 + i * 2], p[2 + i * 2]]) & 511) as usize * 4;
                    self.palettes[i].copy_from_slice(&self.library[n..n + 4]);
                }
                let first = self.palettes[0][0];
                (1..4).for_each(|i| self.palettes[i][0] = first);
                if p[9] & 0x80 != 0 {
                    self.layout(p[9] & 63);
                }
                if p[9] & 0x40 != 0 {
                    self.mask = 0;
                }
                true
            }
            // PAL_TRN, CHR_TRN, PCT_TRN and ATTR_TRN read a picture.
            n @ (0x0B | 0x13 | 0x14 | 0x15) => {
                (self.waiting, self.argument, self.count) = (n, p[1], 3);
                false
            }
            0x11 => {
                self.players = match p[1] & 3 { 0 => 1, 1 => 2, _ => 4 };
                self.player &= self.players - 1;
                false
            }
            0x16 => {
                self.layout(p[1] & 63);
                if p[1] & 0x40 != 0 {
                    self.mask = 0;
                }
                true
            }
            0x17 => {
                self.mask = p[1] & 3;
                if self.mask == 1 {
                    self.kept.copy_from_slice(shown);
                }
                true
            }
            _ => false,
        }
    }
    fn layout(&mut self, n: u8) {
        if n < 45 {
            let from = &self.layouts[n as usize * 90..][..90];
            for (i, s) in self.squares.iter_mut().enumerate() {
                *s = from[i / 4] >> (6 - i % 4 * 2) & 3;
            }
        }
    }

    /// Another picture's finished.
    pub fn frame(&mut self, shown: &[u16]) {
        if self.count == 0 {
            return;
        }
        self.count -= 1;
        if self.count > 0 {
            return;
        }
        // Four thousand bytes, read as the tiles they look like.
        let mut d = vec![0u8; 0x1000];
        for (i, b) in d.chunks_exact_mut(2).enumerate() {
            let (tile, row) = (i / 8, i % 8);
            let at = (tile / 20 * 8 + row) * WIDTH + tile % 20 * 8;
            for x in 0..8 {
                let s = shown[at + x] & 3;
                b[0] |= ((s & 1) as u8) << (7 - x);
                b[1] |= ((s >> 1) as u8) << (7 - x);
            }
        }
        match std::mem::take(&mut self.waiting) {
            0x0B => self.library.iter_mut().zip(d.chunks_exact(2)).for_each(|(p, b)| *p = u16::from_le_bytes([b[0], b[1]]) & 0x7FFF),
            0x13 => {
                let at = (self.argument & 1) as usize * 0x1000;
                self.tiles[at..at + 0x1000].copy_from_slice(&d);
            }
            0x14 => {
                self.map.copy_from_slice(&d[..0x800]);
                self.colours.iter_mut().zip(d[0x800..].chunks_exact(2)).for_each(|(p, b)| *p = u16::from_le_bytes([b[0], b[1]]) & 0x7FFF);
                self.has_border = true;
            }
            0x15 => self.layouts.copy_from_slice(&d),
            _ => {}
        }
    }

    pub fn compose(&self, f: &mut Frame, shown: &[u16], border: bool) {
        let first = rgb(self.palettes[0][0]);
        let (left, top) = if border { (LEFT, TOP) } else { (0, 0) };
        let from = if self.mask == 1 { &self.kept } else { shown };
        if border {
            f.pixels.fill(if self.has_border { first } else { 0xFF26_2226 });
        }
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let s = (from[y * WIDTH + x] & 3) as usize;
                f.pixels[(y + top) * f.width + x + left] = match self.mask {
                    2 => 0xFF00_0000,
                    3 => first,
                    _ => rgb(self.palettes[self.squares[y / 8 * 20 + x / 8] as usize & 3][s]),
                };
            }
        }
        if !border || !self.has_border {
            return;
        }
        for y in 0..224 {
            for x in 0..256 {
                let at = (y / 8 * 32 + x / 8) * 2;
                let e = u16::from_le_bytes([self.map[at], self.map[at + 1]]);
                let (tx, ty) = (if e & 0x4000 != 0 { 7 - x % 8 } else { x % 8 }, if e & 0x8000 != 0 { 7 - y % 8 } else { y % 8 });
                let t = (e as usize & 0xFF) * 32 + ty * 2;
                let bit = |b: u8| (b >> (7 - tx) & 1) as usize;
                let c = bit(self.tiles[t]) | bit(self.tiles[t + 1]) << 1 | bit(self.tiles[t + 16]) << 2 | bit(self.tiles[t + 17]) << 3;
                // (Where there's nothing in it, what's behind shows.)
                if c != 0 {
                    f.pixels[y * 256 + x] = rgb(self.colours[((e as usize >> 10 & 7) * 16 + c) & 63]);
                }
            }
        }
    }
    pub fn has_border(&self) -> bool {
        self.has_border
    }
    pub fn palettes(&self) -> &[[u16; 4]; 4] {
        &self.palettes
    }
}

impl Sync for Sgb {
    fn sync(&mut self, s: &mut State) {
        macro_rules! all { ($($f:ident)*) => { $(self.$f.sync(s);)* } }
        all!(packet bits ready up stop last players player palettes squares colours has_border mask waiting argument count commands);
        s.bytes(&mut self.layouts);
        s.bytes(&mut self.tiles);
        s.bytes(&mut self.map);
        for v in [&mut self.library, &mut self.kept] {
            v.iter_mut().for_each(|p| p.sync(s));
        }
        // (However a file's been changed, none of these can be past the end of anything.)
        self.bits = self.bits.min(896);
        if !matches!(self.players, 1 | 2 | 4) {
            self.players = 1;
        }
        self.player &= self.players - 1;
    }
}
