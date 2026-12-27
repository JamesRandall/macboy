//! Addresses, as everything that looks at the machine writes them.
//!
//! The processor's are sixteen bits, and what's at most of them depends on
//! which bank is there. So a place says both, as RGBDS has them: `03:4120` is
//! $4120 when bank 3's there. As a number that's the bank above the sixteen
//! bits, and then a 1 to say that's what it is. Any number that fits in
//! sixteen bits is wherever the processor sees there now.

pub const PLACE: u32 = 1 << 28;
/// As many as the biggest cartridges have, with one over for the boot ROM.
const BANKS: u32 = 0xFFF;
/// The bank that's the boot ROM's.
pub const BOOT: u16 = 0xFFF;

pub fn new(bank: u16, a: u16) -> u32 {
    PLACE | (bank as u32 & BANKS) << 16 | a as u32
}
pub fn is(a: u32) -> bool {
    a >> 28 == 1
}
pub fn bank(a: u32) -> u16 {
    (a >> 16 & BANKS) as u16
}
/// The sixteen bits the processor has for it.
pub fn logical(a: u32) -> u16 {
    a as u16
}
/// Whether there's more than one bank for an address to be in.
pub fn banked(a: u16) -> bool {
    matches!(a, 0x4000..=0xBFFF | 0xD000..=0xDFFF | 0xF000..=0xFDFF)
}
pub fn text(a: u32) -> String {
    match (is(a), bank(a)) {
        (false, _) => format!("${:04X}", a as u16),
        (_, BOOT) => format!("BOOT:{:04X}", a as u16),
        (_, b) => format!("{b:02X}:{:04X}", a as u16),
    }
}
/// `03:4120`; dollar signs are allowed.
pub fn parse(s: &str) -> Option<u32> {
    let (b, a) = s.trim().split_once(':')?;
    let hex = |s: &str, max: usize| {
        let s = s.trim().trim_start_matches('$');
        (!s.is_empty() && s.len() <= max).then(|| u32::from_str_radix(s, 16).ok()).flatten()
    };
    let bank = if b.trim().eq_ignore_ascii_case("boot") { BOOT } else { hex(b, 3)? as u16 };
    Some(new(bank, hex(a, 4)? as u16))
}
/// One number for the places that are the same place: how far into which of the machine's memories it is.
pub fn fold(p: u32) -> u32 {
    let (b, a) = (bank(p) as u32, p & 0xFFFF);
    if b == BOOT as u32 {
        return 0x500_0000 | a;
    }
    match a {
        0..=0x7FFF => b << 14 | a & 0x3FFF,
        0x8000..=0x9FFF => 0x100_0000 | b << 13 | a & 0x1FFF,
        0xA000..=0xBFFF => 0x200_0000 | b << 13 | a & 0x1FFF,
        0xC000..=0xCFFF | 0xE000..=0xEFFF => 0x300_0000 | a & 0xFFF,
        // (Bank 0 there is bank 1.)
        0xD000..=0xDFFF | 0xF000..=0xFDFF => 0x300_0000 | b.max(1) << 12 | a & 0xFFF,
        _ => 0x400_0000 | a,
    }
}
