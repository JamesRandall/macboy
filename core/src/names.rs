//! What the hardware's registers are called: as hardware.inc has them, which is what most who write for it use.

use crate::place;

pub const REGISTERS: [(u16, &str); 64] = [
    (0xFF00, "rP1"), (0xFF01, "rSB"), (0xFF02, "rSC"), (0xFF04, "rDIV"), (0xFF05, "rTIMA"), (0xFF06, "rTMA"), (0xFF07, "rTAC"), (0xFF0F, "rIF"),
    (0xFF10, "rNR10"), (0xFF11, "rNR11"), (0xFF12, "rNR12"), (0xFF13, "rNR13"), (0xFF14, "rNR14"), (0xFF16, "rNR21"), (0xFF17, "rNR22"), (0xFF18, "rNR23"), (0xFF19, "rNR24"),
    (0xFF1A, "rNR30"), (0xFF1B, "rNR31"), (0xFF1C, "rNR32"), (0xFF1D, "rNR33"), (0xFF1E, "rNR34"), (0xFF20, "rNR41"), (0xFF21, "rNR42"), (0xFF22, "rNR43"), (0xFF23, "rNR44"), (0xFF24, "rNR50"), (0xFF25, "rNR51"), (0xFF26, "rNR52"),
    (0xFF30, "rWAVE"), (0xFF40, "rLCDC"), (0xFF41, "rSTAT"), (0xFF42, "rSCY"), (0xFF43, "rSCX"), (0xFF44, "rLY"), (0xFF45, "rLYC"), (0xFF46, "rDMA"), (0xFF47, "rBGP"), (0xFF48, "rOBP0"), (0xFF49, "rOBP1"), (0xFF4A, "rWY"), (0xFF4B, "rWX"),
    (0xFF4C, "rKEY0"), (0xFF4D, "rKEY1"), (0xFF4F, "rVBK"), (0xFF50, "rBANK"), (0xFF51, "rHDMA1"), (0xFF52, "rHDMA2"), (0xFF53, "rHDMA3"), (0xFF54, "rHDMA4"), (0xFF55, "rHDMA5"), (0xFF56, "rRP"),
    (0xFF68, "rBCPS"), (0xFF69, "rBCPD"), (0xFF6A, "rOCPS"), (0xFF6B, "rOCPD"), (0xFF6C, "rOPRI"), (0xFF70, "rSVBK"), (0xFF72, "rSPARE72"), (0xFF73, "rSPARE73"), (0xFF74, "rSPARE74"), (0xFF75, "rSPARE75"), (0xFF76, "rPCM12"), (0xFF77, "rPCM34"),
];
/// Others that the same places go by, IE, and where each memory is.
const ALSO: [(u16, &str); 26] = [
    (0xFFFF, "rIE"), (0xFF00, "rJOYP"), (0xFF4D, "rSPD"), (0xFF68, "rBGPI"), (0xFF69, "rBGPD"), (0xFF6A, "rOBPI"), (0xFF6B, "rOBPD"), (0xFF70, "rWBK"), (0xFF55, "rVDMA_LEN"), (0xFF50, "rBOOT"),
    (0x8000, "_VRAM"), (0x8000, "_VRAM8000"), (0x8800, "_VRAM8800"), (0x9000, "_VRAM9000"), (0x9800, "_SCRN0"), (0x9C00, "_SCRN1"), (0x9800, "TILEMAP0"), (0x9C00, "TILEMAP1"), (0xA000, "_SRAM"), (0xC000, "_RAM"), (0xD000, "_RAMBANK"), (0xFE00, "_OAMRAM"), (0xFE00, "OAMRAM"), (0xFF00, "_IO"), (0xFF30, "_AUD3WAVERAM"), (0xFF80, "_HRAM"),
];

/// A register's name, for somewhere it's at.
pub fn hardware(a: u32) -> Option<String> {
    match a as u16 {
        0xFFFF => Some("rIE".into()),
        a @ 0xFF31..=0xFF3F => Some(format!("rWAVE+{}", a & 15)),
        a => REGISTERS.iter().find(|r| r.0 == a).map(|r| r.1.into()),
    }
}
/// Where something with a name of its own is.
pub fn address(n: &str) -> Option<u16> {
    REGISTERS.iter().chain(&ALSO).find(|r| r.1.eq_ignore_ascii_case(n)).map(|r| r.0)
}
/// The registers; for looking through.
pub fn all() -> impl Iterator<Item = (String, u32)> {
    REGISTERS.iter().chain(&ALSO[..1]).map(|r| (r.1.to_string(), place::new(0, r.0)))
}

/// What the bits of some of them are called, for programs that don't bring hardware.inc along.
const BITS: [(&str, u16); 46] = [
    ("LCDCF_OFF", 0), ("LCDCF_ON", 0x80), ("LCDCF_WIN9800", 0), ("LCDCF_WIN9C00", 0x40), ("LCDCF_WINOFF", 0), ("LCDCF_WINON", 0x20), ("LCDCF_BG8800", 0), ("LCDCF_BG8000", 0x10), ("LCDCF_BG9800", 0), ("LCDCF_BG9C00", 8), ("LCDCF_OBJ8", 0), ("LCDCF_OBJ16", 4), ("LCDCF_OBJOFF", 0), ("LCDCF_OBJON", 2), ("LCDCF_BGOFF", 0), ("LCDCF_BGON", 1),
    ("STATF_LYC", 0x40), ("STATF_MODE10", 0x20), ("STATF_MODE01", 0x10), ("STATF_MODE00", 8), ("STATF_LYCF", 4), ("STATF_BUSY", 2),
    ("IEF_VBLANK", 1), ("IEF_STAT", 2), ("IEF_LCDC", 2), ("IEF_TIMER", 4), ("IEF_SERIAL", 8), ("IEF_HILO", 16),
    ("TACF_START", 4), ("TACF_STOP", 0), ("TACF_4KHZ", 0), ("TACF_16KHZ", 3), ("TACF_65KHZ", 2), ("TACF_262KHZ", 1), ("P1F_GET_DPAD", 0x20), ("P1F_GET_BTN", 0x10), ("P1F_GET_NONE", 0x30),
    ("OAMF_PRI", 0x80), ("OAMF_YFLIP", 0x40), ("OAMF_XFLIP", 0x20), ("OAMF_PAL0", 0), ("OAMF_PAL1", 0x10), ("OAMF_BANK1", 8), ("BCPSF_AUTOINC", 0x80), ("SCRN_X", 160), ("SCRN_Y", 144),
];
pub fn constant(n: &str) -> Option<u16> {
    BITS.iter().find(|b| b.0 == n).map(|b| b.1)
}
