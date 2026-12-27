//! A Game Boy Printer on the end of the cable. What it prints piles up as one
//! long strip, until it's torn off.

use crate::board::HZ;
use crate::state::{State, Sync};

const ROOM: usize = 0x2000;
/// As much paper as there is: 160 dots across.
const PAPER: usize = 160 * 4096;

#[derive(Default)]
pub struct Printer {
    /// What it's going to send back with the next byte.
    pub answer: u8,
    at: u32,
    command: u8,
    packed: bool,
    length: u16,
    sum: u16,
    sent: u16,
    data: Vec<u8>,
    ram: Vec<u8>,
    status: u8,
    until: u64,
    /// A byte a dot, from 0 for white to 3.
    pub paper: Vec<u8>,
}

impl Printer {
    pub fn byte(&mut self, v: u8, now: u64) {
        self.answer = 0;
        self.at += 1;
        match self.at {
            1 => if v != 0x88 { self.at = 0 },
            2 => if v != 0x33 { self.at = if v == 0x88 { 1 } else { 0 } },
            3 => {
                (self.command, self.sum) = (v, v as u16);
                self.data.clear();
            }
            4 => {
                self.packed = v & 1 != 0;
                self.add(v);
            }
            5 => {
                self.length = v as u16;
                self.add(v);
            }
            6 => {
                self.length |= (v as u16) << 8;
                self.add(v);
            }
            n => {
                // What's left counts on from the end of what it carries.
                match n - 7 {
                    i if i < self.length as u32 => {
                        self.add(v);
                        if self.data.len() < 0x1000 {
                            self.data.push(v);
                        }
                    }
                    i => match i - self.length as u32 {
                        0 => self.sent = v as u16,
                        1 => {
                            self.sent |= (v as u16) << 8;
                            self.answer = 0x81;
                        }
                        2 => {
                            self.run(now);
                            self.answer = self.status;
                        }
                        _ => self.at = 0,
                    },
                }
                if n - 7 == self.length as u32 + 2 {
                    self.at = 0;
                }
            }
        }
    }
    fn add(&mut self, v: u8) {
        self.sum = self.sum.wrapping_add(v as u16);
    }

    fn run(&mut self, now: u64) {
        if self.sum != self.sent {
            self.status |= 1;
            return;
        }
        self.status &= !1;
        if self.status & 2 != 0 && now >= self.until {
            self.status = self.status & !2 | 4;
        }
        match self.command {
            1 => {
                self.ram.clear();
                self.status = 0;
            }
            2 => {
                let n = self.data.len();
                if n >= 4 && !self.ram.is_empty() {
                    let (feed, shades) = (self.data[1], self.data[2]);
                    self.print(shades, feed & 15);
                    // (Ten lines or so a second.)
                    self.until = now + HZ / 60 * (self.ram.len() as u64 / 40);
                    self.status = 6;
                    self.ram.clear();
                }
            }
            4 => {
                let d = std::mem::take(&mut self.data);
                if self.packed {
                    let mut i = 0;
                    while i < d.len() && self.ram.len() < ROOM {
                        let n = (d[i] & 0x7F) as usize;
                        if d[i] & 0x80 != 0 {
                            self.ram.extend(std::iter::repeat_n(d.get(i + 1).copied().unwrap_or(0), n + 2));
                            i += 2;
                        } else {
                            self.ram.extend(d.iter().skip(i + 1).take(n + 1));
                            i += n + 2;
                        }
                    }
                } else {
                    self.ram.extend(&d);
                }
                self.ram.truncate(ROOM);
                if !self.ram.is_empty() {
                    self.status |= 8;
                }
            }
            _ => {}
        }
    }
    /// Rows of twenty tiles, and then some empty paper.
    fn print(&mut self, shades: u8, feed: u8) {
        let shades = if shades == 0 { 0xE4 } else { shades };
        for row in self.ram.chunks_exact(320) {
            for y in 0..8 {
                for x in 0..160 {
                    let t = x / 8 * 16 + y * 2;
                    let bit = 7 - x % 8;
                    let c = row[t] >> bit & 1 | (row[t + 1] >> bit & 1) << 1;
                    self.paper.push(shades >> (c * 2) & 3);
                }
            }
        }
        self.paper.extend(std::iter::repeat_n(0, feed as usize * 160 * 2));
        let over = self.paper.len().saturating_sub(PAPER);
        self.paper.drain(..over);
    }
}

impl Sync for Printer {
    fn sync(&mut self, s: &mut State) {
        macro_rules! all { ($($f:ident)*) => { $(self.$f.sync(s);)* } }
        all!(answer at command packed length sum sent status until);
        s.vec(&mut self.data, 0x1000);
        s.vec(&mut self.ram, ROOM);
        s.vec(&mut self.paper, PAPER);
    }
}
