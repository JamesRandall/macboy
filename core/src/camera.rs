//! The Camera's sensor: 128 by 112 dots of light, sharpened and dithered by
//! the chip as its registers say, into tiles in the cartridge's memory.
//!
//! What it's looking at is a picture it's given. Until then that's a view
//! from a window, made here, so there's always something in front of it.

use crate::state::{State, Sync};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 112;

pub struct Camera {
    regs: [u8; 0x36],
    /// When it'll have finished the picture it's taking.
    until: u64,
    /// How light each dot is.
    pub scene: Vec<u8>,
}
impl Default for Camera {
    fn default() -> Camera {
        Camera { regs: [0; 0x36], until: 0, scene: view() }
    }
}
impl Sync for Camera {
    fn sync(&mut self, s: &mut State) {
        self.regs.sync(s);
        self.until.sync(s);
        s.bytes(&mut self.scene);
    }
}

/// Hills, a sun, and some clouds.
fn view() -> Vec<u8> {
    (0..WIDTH * HEIGHT).map(|i| {
        let (x, y) = ((i % WIDTH) as f32, (i / WIDTH) as f32);
        let hill = |at: f32, size: f32, wide: f32, off: f32| y > at + (x / wide + off).sin() * size;
        let sun = ((x - 92.0).powi(2) + (y - 30.0).powi(2)).sqrt();
        let cloud = ((x - 34.0).powi(2) / 5.0 + (y - 26.0).powi(2)).sqrt().min(((x - 50.0).powi(2) / 4.0 + (y - 31.0).powi(2)).sqrt());
        (if hill(94.0, 5.0, 11.0, 2.0) { 40.0 + y / 4.0 } else if hill(76.0, 9.0, 21.0, 0.5) { 95.0 } else if hill(62.0, 7.0, 15.0, 4.0) { 135.0 } else if sun < 13.0 { 250.0 } else if cloud < 7.0 { 235.0 } else { 150.0 + y / 1.6 }) as u8
    }).collect()
}

impl Camera {
    pub fn status(&self, now: u64) -> u8 {
        self.regs[0] & 6 | (now < self.until) as u8
    }
    /// True if it's put a picture in its memory.
    pub fn write(&mut self, a: u16, v: u8, now: u64, ram: &mut [u8]) -> bool {
        let Some(r) = self.regs.get_mut(a as usize) else { return false };
        *r = v;
        if a != 0 || v & 1 == 0 {
            return false;
        }
        let exposure = u16::from_be_bytes([self.regs[2], self.regs[3]]) as u64;
        let slow = if self.regs[1] & 0x80 != 0 { 0 } else { 512 };
        // (In the machine's clocks, of which there are eight to a cycle.)
        self.until = now + (32446 + slow + 16 * exposure) * 8;
        self.take(ram, exposure as i32);
        true
    }

    fn take(&self, ram: &mut [u8], exposure: i32) {
        // What the light comes to, over the time it's given.
        let light = |x: i32, y: i32| -> i32 {
            let v = self.scene[y.clamp(0, HEIGHT as i32 - 1) as usize * WIDTH + x.clamp(0, WIDTH as i32 - 1) as usize] as i32;
            (v * exposure / 0x300).min(255) - 128
        };
        let signed = |v: i32| if self.regs[4] >> 3 & 1 != 0 { -v } else { v };
        let edge = [2, 3, 4, 5, 8, 12, 16, 20][(self.regs[4] >> 4 & 7) as usize];
        let mode = (self.regs[1] >> 5 & 3, self.regs[4] >> 7, self.regs[0] >> 1 & 3);
        for (y, x) in (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (y, x))) {
            let p = |dx: i32, dy: i32| light(x + dx, y + dy);
            let here = p(0, 0);
            let (across, down) = (2 * here - p(-1, 0) - p(1, 0), 2 * here - p(0, -1) - p(0, 1));
            let v = match mode {
                (2, 0, _) => here + across * edge / 4,
                (3, 0, _) => here + (across + down) * edge / 4,
                (1, 0, _) => here + down * edge / 4,
                (_, 1, 3) => (across + down) * edge / 4,
                _ => here,
            };
            let v = signed(v).clamp(-128, 127) + 128;
            // Three levels for each of sixteen dots are what dithers it.
            let at = 6 + ((y & 3) * 4 + (x & 3)) as usize * 3;
            let shade = self.regs[at..at + 3].iter().filter(|t| v >= **t as i32).count() as u8;
            let shade = 3 - shade;
            let to = 0x100 + (y as usize / 8 * 16 + x as usize / 8) * 16 + (y as usize & 7) * 2;
            let bit = 7 - (x & 7);
            for plane in 0..2 {
                ram[to + plane] = ram[to + plane] & !(1 << bit) | (shade >> plane & 1) << bit;
            }
        }
    }
}
