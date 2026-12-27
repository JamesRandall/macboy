//! What the console does before a game starts. Its own boot ROM is
//! Nintendo's, so this is ours: a short opening of our own, for those who'd
//! like one, and otherwise the state that a console's leaves everything in,
//! gone to directly. If the user's copied one from a console of theirs,
//! that can be used in its place.

use crate::board::{Board, Model};
use crate::cart::Colour;
use crate::cpu::Cpu;
use crate::expr::Nothing;
use std::sync::{Arc, OnceLock};

/// A grey console's, and a Color's.
pub const SIZES: [usize; 2] = [0x100, 0x900];

/// Whether a file's a console's boot ROM, and whose. (By its size and how they all begin: and by what it adds up to, if that's known.)
pub fn which(b: &[u8]) -> Option<&'static str> {
    if !SIZES.contains(&b.len()) || b[0] != 0x31 || b[1] != 0xFE || b[2] != 0xFF {
        return None;
    }
    let mut c = flate2::Crc::new();
    c.update(b);
    Some(match c.sum() {
        0x59C8_598E => "Game Boy",
        0xC2F5_CC97 => "Game Boy, the earliest",
        0xE692_0754 => "Game Boy Pocket",
        0xEC8A_83B9 => "Super Game Boy",
        0x53D0_DD63 => "Super Game Boy 2",
        0x4188_4E46 => "Game Boy Color",
        0xE8EF_5318 | 0x7CF2_B0F2 => "Game Boy Color, the earliest",
        0xFFD6_B0F1 => "Game Boy Advance, for Color games",
        _ if b.len() == SIZES[0] => "A Game Boy’s that isn’t known",
        _ => "A Game Boy Color’s that isn’t known",
    })
}
/// Whether one's for a kind of console.
pub fn suits(b: &[u8], m: Model) -> bool {
    let known = which(b).unwrap_or("");
    b.len() == SIZES[m.cgb() as usize] && known.starts_with("Super") == (m == Model::Super) && (m != Model::Pocket || known.contains("Pocket") || known == "Game Boy")
}

/// Ours, which doesn't start as a console's does, so it can't be taken for one.
pub fn ours(m: Model) -> Arc<[u8]> {
    static MADE: OnceLock<[Arc<[u8]>; 4]> = OnceLock::new();
    MADE.get_or_init(|| [(Model::Dmg, 1, 0x13), (Model::Pocket, 0xFF, 0x13), (Model::Super, 1, 0x14), (Model::Color, 0x11, 0)].map(|(m, a, c)| {
        let source = format!("DEF COLOR EQU {}\nDEF REG_A EQU {a}\nDEF REG_C EQU {c}\n{}", m.cgb() as u8, include_str!("../../resources/boot/Boot.asm"));
        let p = crate::asm::assemble(&source, "Boot.asm", 0, false, &Nothing).unwrap_or_else(|e| panic!("Boot.asm: {e}"));
        let mut b = vec![0u8; SIZES[m.cgb() as usize]];
        for l in &p.lines {
            let at = crate::place::logical(l.address) as usize;
            b[at..at + l.bytes.len()].copy_from_slice(&l.bytes);
        }
        b.into()
    }))[m as usize].clone()
}

/// Colours for games that have none: a background's four, then those of each palette of sprites. None of them are Nintendo's.
pub struct Scheme {
    pub name: &'static str,
    pub colours: [[u32; 4]; 3],
}
pub const SCHEMES: [Scheme; 12] = [
    Scheme { name: "Harbour", colours: [[0xF4F8F0, 0x7CB8D8, 0x3A6EA5, 0x14223C], [0xFFFFFF, 0xF2A65A, 0xC8502A, 0x3C1410], [0xFFFFFF, 0xF2D060, 0xB07C20, 0x3A2408]] },
    Scheme { name: "Orchard", colours: [[0xFBF8E3, 0xA8CC60, 0x4C8A3C, 0x18301C], [0xFFFFFF, 0xF08078, 0xB02838, 0x380818], [0xFFFFFF, 0xF8C860, 0xC07028, 0x40200C]] },
    Scheme { name: "Brickwork", colours: [[0xFFF4E4, 0xE8A878, 0xA85038, 0x381410], [0xFFFFFF, 0x80C8C0, 0x287C80, 0x0C2C38], [0xFFFFFF, 0xF0D870, 0xA89030, 0x382C08]] },
    Scheme { name: "Heather", colours: [[0xF8F2FA, 0xC4A0D4, 0x7850A0, 0x241438], [0xFFFFFF, 0x90D080, 0x38884C, 0x0C3018], [0xFFFFFF, 0xF8B060, 0xC86020, 0x401808]] },
    Scheme { name: "Sandstone", colours: [[0xFFF9E8, 0xE4C88C, 0xA07C48, 0x3A2A18], [0xFFFFFF, 0x78B0E8, 0x3060B0, 0x101C48], [0xFFFFFF, 0xE88890, 0xA83048, 0x380C18]] },
    Scheme { name: "Lagoon", colours: [[0xF0FBF6, 0x70D0B8, 0x208878, 0x08302C], [0xFFFFFF, 0xF8A0A8, 0xD04868, 0x401024], [0xFFFFFF, 0xF8E070, 0xC09820, 0x3C2C04]] },
    Scheme { name: "Ember", colours: [[0xFFF6D8, 0xF8B848, 0xD0581C, 0x3C1008], [0xFFFFFF, 0xA0B8F0, 0x5060C0, 0x181848], [0xFFFFFF, 0xA8D878, 0x508C30, 0x1C3408]] },
    Scheme { name: "Slate", colours: [[0xF6F8FA, 0xB0BCC8, 0x5C6C80, 0x181E28], [0xFFFFFF, 0xF89068, 0xC84030, 0x3C100C], [0xFFFFFF, 0x80C8E8, 0x2878B0, 0x0C2440]] },
    Scheme { name: "Rosehip", colours: [[0xFFF2F2, 0xF0A0A8, 0xB84460, 0x381020], [0xFFFFFF, 0x98D090, 0x3C8850, 0x10301C], [0xFFFFFF, 0x98B8F0, 0x4060B8, 0x141C48]] },
    Scheme { name: "Meadow", colours: [[0xF4FCE0, 0xB8DC58, 0x60982C, 0x203408], [0xFFFFFF, 0xC8A0E0, 0x7848A0, 0x281040], [0xFFFFFF, 0xF8B878, 0xC06828, 0x40200C]] },
    Scheme { name: "Night", colours: [[0xE8F0FF, 0x90A0E0, 0x4850A0, 0x101438], [0xFFFFFF, 0xF8D868, 0xC88C20, 0x402808], [0xFFFFFF, 0xF090B8, 0xB83C78, 0x3C1028]] },
    Scheme { name: "Paper", colours: [[0xFFFFFF, 0xB4B0A8, 0x68645C, 0x1C1A18], [0xFFFFFF, 0xB4B0A8, 0x68645C, 0x1C1A18], [0xFFFFFF, 0xB4B0A8, 0x68645C, 0x1C1A18]] },
];
/// Which a game gets if nobody's chosen: whatever its name comes to, so it's always the same one.
pub fn scheme(title: &[u8]) -> usize {
    title.iter().fold(7usize, |h, b| (h * 31 + *b as usize) % 65_521) % (SCHEMES.len() - 1)
}
fn fifteen(c: u32) -> u16 {
    let e = |s: u32| ((c >> s & 0xFF) * 31 + 127) as u16 / 255;
    e(16) | e(8) << 5 | e(0) << 10
}
/// Puts a scheme's colours where the Color's hardware looks for those of a grey game.
pub fn colour(b: &mut Board, chosen: Option<usize>) {
    let s = &SCHEMES[chosen.filter(|s| *s < SCHEMES.len()).unwrap_or_else(|| scheme(&b.cart.rom[0x134..0x144]))];
    for (n, four) in s.colours.iter().enumerate() {
        let (which, at) = [(0, 0), (1, 0), (1, 8)][n];
        for (i, c) in four.iter().enumerate() {
            b.ppu.palettes[which][at + i * 2..][..2].copy_from_slice(&fifteen(*c).to_le_bytes());
        }
    }
}

/// A Super Game Boy's sends the header to the SNES, and a 1 goes quicker than a 0: so this is how many there are, in six packets with a sum in each.
fn packets(rom: &[u8]) -> u16 {
    let header = &rom[0x104..0x150];
    (0u8..6).map(|i| {
        let d = &header[i as usize * 14..((i as usize + 1) * 14).min(header.len())];
        let sum = d.iter().fold(0u8, |v, b| v.wrapping_add(*b));
        (0xF1 + i * 2).count_ones() + sum.count_ones() + d.iter().map(|b| b.count_ones()).sum::<u32>()
    }).sum::<u32>() as u16
}

/// Before our own opening: what it can't do for itself in the room it has.
pub fn prepare(b: &mut Board, chosen: Option<usize>) {
    if b.model.cgb() && b.cart.colour == Colour::No {
        colour(b, chosen);
    }
}

/// Everything as a console's boot ROM leaves it, down to where in the picture it is.
pub fn skip(cpu: &mut Cpu, b: &mut Board, chosen: Option<usize>) {
    use crate::cpu::Bus;
    let grey = b.cart.colour == Colour::No;
    let (af, bc, de, hl) = match b.model {
        // (Whether the header's sum was 0 is still in the flags.)
        Model::Dmg => (if b.cart.checksum == 0 { 0x0180 } else { 0x01B0 }, 0x0013, 0x00D8, 0x014D),
        Model::Pocket => (if b.cart.checksum == 0 { 0xFF80 } else { 0xFFB0 }, 0x0013, 0x00D8, 0x014D),
        Model::Super => (0x0100, 0x0014, 0x0000, 0xC060),
        Model::Color if grey => (0x1180, 0x0000, 0x0008, 0x007C),
        Model::Color => (0x1180, 0x0000, 0xFF56, 0x000D),
    };
    cpu.set_af(af);
    cpu.set_bc(bc);
    cpu.set_de(de);
    cpu.set_hl(hl);
    (cpu.sp, cpu.pc) = (0xFFFE, 0x0100);
    // The sound's on, and a note's just finished.
    for (r, v) in [(0x26, 0x80), (0x11, 0x80), (0x12, 0xF3), (0x25, 0xF3), (0x24, 0x77), (0x13, 0xC1), (0x14, 0x87)] {
        b.apu.write(r - 0x10, v, false);
    }
    b.apu.voices[0].volume = 0;
    b.apu.voices[0].out = 0;
    if b.model == Model::Super {
        b.apu.write(0x26 - 0x10, 0, false);
        b.apu.write(0x26 - 0x10, 0x80, false);
        for (r, v) in [(0x11, 0x80), (0x12, 0xF3), (0x25, 0xF3), (0x24, 0x77)] {
            b.apu.write(r - 0x10, v, false);
        }
    }
    b.ppu.lcdc = 0x91;
    b.ppu.bgp = 0xFC;
    if b.model.cgb() {
        (b.ppu.obp, b.ppu.wy) = ([0, 0], 0);
        b.ppu.palettes[0] = std::array::from_fn(|i| if i & 1 == 0 { 0xFF } else { 0x7F });
        b.ppu.index = if grey { [0x88, 0x90] } else { [0x80, 0x80] };
        if grey {
            colour(b, chosen);
        }
        b.hand_over(!grey);
        b.set_divider(if grey { 0x2674 } else { 0x1E9C });
        b.ppu.jump(144, 168);
    } else {
        b.ppu.obp = [0xFF, 0xFF];
        b.hand_over(true);
        b.set_divider(if b.model == Model::Super { 0xDD70 - packets(&b.cart.rom) * 4 } else { 0xABC8 });
        b.ppu.jump(153, 400);
    }
    b.iflag = 1;
    if matches!(b.model, Model::Super | Model::Color) {
        b.set_pads(0x30);
    }
    b.idle();
}
