//! The picture: a dot at a time, as the console makes it. Backgrounds come
//! through a fetcher and a queue of eight dots, and sprites stop the queue
//! while they're got, so what's changed half way along a line shows from
//! just where it would.

use crate::state::{State, Sync};
use crate::sync_fields;

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 144;
pub const LINES: u16 = 154;
/// Dots in a line.
pub const LINE: i32 = 456;

// LCDC's bits.
pub const BG_ON: u8 = 1;
pub const OBJ_ON: u8 = 2;
pub const TALL: u8 = 4;
pub const BG_MAP: u8 = 8;
pub const LOW_TILES: u8 = 0x10;
pub const WIN_ON: u8 = 0x20;
pub const WIN_MAP: u8 = 0x40;
pub const LCD_ON: u8 = 0x80;

/// A dot as it's kept until the picture's put together: a colour's fifteen bits; or for the grey console, this and which shade of which palette.
pub const GREY: u16 = 0x8000;

/// The picture, RGBA.
#[derive(Clone, Default)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Copy, Default)]
struct Dot {
    colour: u8,
    palette: u8,
    priority: u8,
    /// A background's that goes over sprites, or a sprite's that goes under the background.
    over: bool,
}
sync_fields!(Dot { colour, palette, priority, over });

#[derive(Clone, Default)]
struct Queue {
    dots: [Dot; 16],
    from: u8,
    count: u8,
}
sync_fields!(Queue { dots, from, count });
impl Queue {
    fn clear(&mut self) {
        (self.from, self.count) = (0, 0);
    }
    #[inline]
    fn pop(&mut self) -> Dot {
        let d = self.dots[self.from as usize & 15];
        self.from = (self.from + 1) & 15;
        self.count -= 1;
        d
    }
    #[inline]
    fn push(&mut self, d: Dot) {
        self.dots[(self.from + self.count) as usize & 15] = d;
        self.count += 1;
    }
}

/// A sprite there's to be on this line.
#[derive(Clone, Copy, Default)]
struct Found {
    x: u8,
    y: u8,
    index: u8,
}
sync_fields!(Found { x, y, index });

/// What it's going to do next, when it's waited long enough. (They're in the order they come.)
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[repr(u8)]
enum Next {
    #[default]
    Off,
    /// The first line after it's turned on, which hasn't time to look for sprites.
    First0,
    First,
    First2,
    First3,
    // An ordinary line.
    Line,
    Line1,
    Line2,
    Line3,
    Scan,
    Scan2,
    Ready,
    Ready2,
    Begin,
    // Drawing it.
    Draw,
    Window,
    Sprite,
    Sprite1,
    Sprite2,
    Sprite3,
    Sprite4,
    // After it.
    Done,
    Blank,
    Blank1,
    Blank2,
    Blank3,
    // Still drawing when its time was up.
    Over,
    Over1,
    // The lines there's nothing on.
    Lower,
    Lower1,
    Lower2,
    Lower3,
    // And the last of those.
    Last,
    Last1,
    Last2,
    Last3,
    Last4,
    Last5,
    Last6,
}
const ORDER: [Next; 39] = {
    use Next::*;
    [Off, First0, First, First2, First3, Line, Line1, Line2, Line3, Scan, Scan2, Ready, Ready2, Begin, Draw, Window, Sprite, Sprite1, Sprite2, Sprite3, Sprite4, Done, Blank, Blank1, Blank2, Blank3, Over, Over1, Lower, Lower1, Lower2, Lower3, Last, Last1, Last2, Last3, Last4, Last5, Last6]
};
impl Sync for Next {
    fn sync(&mut self, s: &mut State) {
        let mut n = *self as u8;
        n.sync(s);
        match ORDER.get(n as usize) {
            Some(x) => *self = *x,
            None => s.fail(),
        }
    }
}

/// Something written to the picture's registers, and when.
#[derive(Clone, Copy)]
pub struct Change {
    pub line: u16,
    pub dot: u16,
    pub register: u8,
    pub value: u8,
}

const NOWHERE: i16 = -1;

pub struct Ppu {
    pub cgb: bool,
    /// Whether the program's using what a Color has: if it's one for the grey console, it isn't.
    pub colour: bool,
    pub vram: Box<[u8; 0x4000]>,
    pub oam: [u8; 0xA0],
    pub bank: u8,
    pub lcdc: u8,
    pub stat: u8,
    pub scy: u8,
    pub scx: u8,
    pub ly: u8,
    pub lyc: u8,
    pub bgp: u8,
    pub obp: [u8; 2],
    pub wy: u8,
    pub wx: u8,
    /// Whether sprites are in order of where they are, as the grey console has them, and not of number.
    pub by_place: bool,
    /// The colours: backgrounds' eight palettes, then sprites'; and where the next byte goes in each.
    pub palettes: [[u8; 64]; 2],
    pub index: [u8; 2],

    next: Next,
    wait: i32,
    /// How far through the line it is.
    pub dot: u16,
    /// Which line it's on: LY isn't always.
    pub line: u16,
    pub frame_number: u64,
    pub frame_ready: bool,
    /// Dots since the last picture ended, for when there isn't one.
    since: i32,
    /// The first picture after it's turned on isn't seen.
    unseen: bool,
    /// Interrupts for the processor: 1 for the bottom of the picture, 2 for STAT.
    pub asks: u8,
    /// The end of a line that's been drawn: when DMA can have a turn.
    pub hblank: bool,
    pub double: bool,
    /// In a Super Game Boy, whose picture goes to a television and not a screen of its own.
    pub sgb: bool,
    /// The processor's stopped or waiting.
    pub halted: bool,
    /// STOP turns the older consoles' picture off, and holds it where it is.
    pub resting: bool,

    // What STAT goes by.
    compare: i16,
    mode: i8,
    matched: bool,
    signal: bool,
    // What the processor can't get at.
    pub no_oam_read: bool,
    pub no_oam_write: bool,
    pub no_vram_read: bool,
    pub no_vram_write: bool,
    pub no_palettes: bool,
    /// The row of sprite memory it's on, or 255.
    pub row: u8,
    /// Sprite memory's being filled, so it finds nothing new in it; and how far that's got.
    pub busy: bool,
    pub filled: u8,
    /// Video memory's being filled: what it goes for just then it gets nothing from, and that's where what was to be written goes instead.
    pub filling: bool,
    pub clash: u16,
    // When WY's to be looked at: a program changing it isn't seen until so far through a cycle.
    clock: u8,
    wy_wait: u8,
    wy_just: bool,

    // Drawing.
    scan: u8,
    found: [Found; 10],
    count: u8,
    total: u8,
    seen: [u8; 2],
    late: bool,
    scrolled: bool,
    no_insert: bool,
    /// What the fetcher last asked for.
    asked: u16,
    low: bool,
    /// Going back to the higher tiles as it's getting one gives it something else.
    pub tile_glitch: bool,
    odd: u8,
    wx_glitch: bool,
    sprite: [u8; 2],
    bg: Queue,
    obj: Queue,
    /// Where it is along the line: it starts off the left of it.
    pub x: i16,
    out: u8,
    step: u8,
    tile_at: u16,
    tile: u8,
    attributes: u8,
    data: [u8; 2],
    fetch_x: u8,
    fetch_y: u8,
    window: bool,
    window_reached: bool,
    window_line: u8,
    window_x: u8,
    pub window_fresh: bool,
    wx_new: bool,
    insert: bool,
    wx166: bool,
    pub fetching: bool,
    abort: bool,
    object_at: u16,
    object: [u8; 2],

    raw: Vec<u16>,
    /// The last whole picture's.
    pub shown: Vec<u16>,
    /// 1 the background, 2 the window, 4 sprites: not drawn, but everything else happens as it would.
    pub hidden: u8,
    pub log: bool,
    logging: Vec<Change>,
    pub changes: Vec<Change>,
}

impl Ppu {
    pub fn new(cgb: bool) -> Ppu {
        Ppu {
            cgb, colour: cgb, vram: Box::new([0; 0x4000]), oam: [0; 0xA0], bank: 0, lcdc: 0, stat: 0, scy: 0, scx: 0, ly: 0, lyc: 0, bgp: 0, obp: [0; 2], wy: 0, wx: 0, by_place: !cgb, palettes: [[0; 64]; 2], index: [0; 2],
            next: Next::Off, wait: 0, dot: 0, line: 0, frame_number: 0, frame_ready: false, since: 0, unseen: false, asks: 0, hblank: false, double: false, sgb: false, halted: false, resting: false, compare: 0, mode: -1, matched: false, signal: false,
            no_oam_read: false, no_oam_write: false, no_vram_read: false, no_vram_write: false, no_palettes: false, row: 255, busy: false, filled: 0, filling: false, clash: 0xFFFF, clock: 0, wy_wait: 0, wy_just: false,
            scan: 0, found: Default::default(), count: 0, total: 0, seen: [0; 2], late: false, scrolled: false, no_insert: false, asked: 0, low: false, tile_glitch: false, odd: 0, wx_glitch: false, sprite: [0; 2], bg: Queue::default(), obj: Queue::default(), x: -16, out: 0, step: 0, tile_at: 0, tile: 0, attributes: 0, data: [0; 2], fetch_x: 0, fetch_y: 0, window: false, window_reached: false, window_line: 0, window_x: 0,
            window_fresh: false, wx_new: false, insert: false, wx166: false, fetching: false, abort: false, object_at: 0, object: [0; 2],
            raw: vec![blank(cgb); WIDTH * HEIGHT], shown: vec![blank(cgb); WIDTH * HEIGHT], hidden: 0, log: false, logging: vec![], changes: vec![],
        }
    }
    pub fn on(&self) -> bool {
        self.lcdc & LCD_ON != 0
    }
    pub fn vblank(&self) -> bool {
        self.line >= HEIGHT as u16
    }

    // MARK: Time

    /// Goes on so many dots all at once, if nothing's going to happen in them.
    #[inline]
    pub fn skip(&mut self, n: i32) -> bool {
        if self.wait < n || self.late || self.wy_wait > 0 || self.asks != 0 || self.hblank || self.next == Next::Off || self.resting || self.dot as i32 + n >= LINE {
            return false;
        }
        self.since += n;
        self.wait -= n;
        self.dot += n as u16;
        self.clock = self.clock.wrapping_add(2 * n as u8);
        true
    }
    #[inline]
    pub fn tick(&mut self) {
        self.since += 1;
        if self.next == Next::Off || self.resting {
            if self.since >= LINE * LINES as i32 {
                self.picture();
            }
            return;
        }
        if self.late {
            self.lag();
        }
        if self.dot as i32 >= LINE && matches!(self.next, Next::Draw | Next::Window | Next::Sprite | Next::Sprite1 | Next::Sprite2 | Next::Sprite3 | Next::Sprite4 | Next::Done | Next::Blank | Next::Blank1) {
            self.overrun();
        }
        while self.wait <= 0 {
            self.go();
        }
        self.wait -= 1;
        self.dot += 1;
        self.clock = self.clock.wrapping_add(2);
        if self.wy_wait > 0 {
            self.wy_wait -= 1;
            if self.wy_wait == 0 {
                self.check_wy();
                self.wy_just = self.next == Next::Draw && self.cgb && !self.double;
            }
        }
    }
    #[cold]
    fn lag(&mut self) {
        self.late = false;
        if self.line < HEIGHT as u16 {
            self.mode = 0;
            self.update();
            self.mode = 3;
        }
    }

    /// A picture's finished.
    fn picture(&mut self) {
        self.since = 0;
        if self.unseen || self.resting || !self.on() {
            self.shown.fill(blank(self.cgb));
        } else {
            self.shown.copy_from_slice(&self.raw);
        }
        self.unseen = false;
        self.frame_number += 1;
        self.frame_ready = true;
        self.changes = std::mem::take(&mut self.logging);
    }

    fn set_mode(&mut self, m: u8) {
        self.stat = self.stat & !3 | m;
    }

    /// Whether anything STAT's been told to look out for has just begun.
    pub fn update(&mut self) {
        if !self.on() {
            return;
        }
        if self.busy && self.stat & 3 == 2 {
            self.stat &= !3;
        }
        let was = self.signal;
        if self.compare != NOWHERE {
            self.matched = self.compare == self.lyc as i16;
        }
        self.stat = self.stat & !4 | if self.compare != NOWHERE && self.matched { 4 } else { 0 };
        let s = self.stat;
        self.signal = match self.mode { 0 => s & 8 != 0, 1 => s & 0x10 != 0, 2 => s & 0x20 != 0, _ => false } || s & 0x40 != 0 && self.matched;
        if self.signal && !was {
            self.asks |= 2;
        }
    }

    fn after(&mut self, dots: i32, next: Next) {
        self.wait += dots;
        self.next = next;
    }

    fn go(&mut self) {
        use Next::*;
        match self.next {
            Off => self.wait = 1,
            First0 => {
                self.dot = 0;
                self.update();
                self.after(76, First);
            }
            First => {
                self.no_oam_write = true;
                self.update();
                self.after(2, First2);
            }
            First2 => {
                (self.count, self.total) = (0, 0);
                // (It's shorter than the rest, by what it leaves out.)
                self.dot += 8;
                self.set_mode(3);
                self.mode = 3;
                self.no_oam_read = true;
                (self.no_vram_read, self.no_vram_write) = (self.double || !self.cgb, self.double || !self.cgb);
                self.after(2, First3);
            }
            First3 => {
                self.no_palettes = self.cgb;
                self.after(3, Begin);
            }

            Line => {
                self.dot = 0;
                self.check_wy();
                self.no_oam_write = self.cgb && !self.double;
                self.row = 0;
                self.after(2, Line1);
            }
            Line1 => {
                self.no_oam_write = self.cgb;
                self.after(1, Line2);
            }
            Line2 => {
                self.ly = self.line as u8;
                self.no_oam_read = true;
                self.compare = if self.line != 0 { NOWHERE } else { 0 };
                // (It asks for its interrupt a dot before STAT says it's looking for sprites, but not on the first line.)
                if self.line != 0 {
                    self.mode = 2;
                    self.set_mode(0);
                } else if !self.cgb {
                    self.set_mode(0);
                }
                self.update();
                self.after(1, Line3);
            }
            Line3 => {
                self.set_mode(2);
                self.mode = 2;
                self.no_oam_write = true;
                self.compare = self.line as i16;
                self.check_wy();
                self.update();
                self.mode = -1;
                self.update();
                (self.count, self.total, self.scan) = (0, 0, 0);
                self.next = Scan;
            }
            Scan => {
                if self.cgb {
                    self.look(self.scan);
                }
                self.after(2, Scan2);
            }
            Scan2 => {
                if !self.cgb {
                    self.look(self.scan);
                    self.row = (self.scan & !1) * 4 + 8;
                }
                if self.scan == 37 {
                    self.no_vram_read = !self.cgb;
                    self.no_vram_write = false;
                    self.no_oam_write = self.cgb;
                }
                self.scan += 1;
                self.next = if self.scan == 40 { Ready } else { Scan };
            }
            Ready => {
                self.total = self.count;
                self.row = 255;
                (self.no_oam_read, self.no_oam_write, self.no_vram_read, self.no_vram_write) = (true, true, true, true);
                self.set_mode(3);
                self.mode = 3;
                self.update();
                self.after(3, Ready2);
            }
            Ready2 => {
                self.no_palettes = self.cgb;
                self.after(2, Begin);
            }
            Begin => self.begin(),

            Draw => self.draw(),
            Window => {
                self.open_window();
                self.objects();
            }
            Sprite => self.sprite(),
            Sprite1 => {
                if self.given_up() { return }
                self.fetch();
                let at = self.found[self.count as usize - 1].index as usize * 4;
                self.sprite = [self.oam_at(at + 2), self.oam_at(at + 3)];
                self.after(2, Sprite2);
            }
            Sprite2 => {
                if self.given_up() { return }
                self.object[0] = self.see(self.object_line());
                self.after(2, Sprite3);
            }
            Sprite3 => {
                if self.given_up() { return }
                self.fetching = false;
                self.object[1] = self.see(self.object_line() | 1);
                self.odd = self.object[1];
                self.after(1, Sprite4);
            }
            Sprite4 => {
                self.overlay();
                self.count -= 1;
                self.next = Sprite;
            }

            Done => {
                self.set_mode(0);
                self.mode = 0;
                (self.no_oam_read, self.no_oam_write, self.no_vram_read, self.no_vram_write) = (false, false, false, false);
                self.update();
                self.after(2, Blank);
            }
            Blank => {
                self.no_palettes = self.cgb && !self.double;
                self.hblank = true;
                self.after(2, Blank1);
            }
            Blank1 => {
                self.no_palettes = false;
                let left = LINE - self.dot as i32;
                if left < 2 { self.after(left, Over) } else { self.after(left - 2, Blank2) }
            }
            Blank2 => self.after(2, Blank3),
            Blank3 => {
                self.line += 1;
                self.next = if self.line == HEIGHT as u16 { Lower } else { Line };
            }

            Over => self.overrun(),
            Over1 => {
                self.ly = self.line as u8;
                self.late = (156..=160).contains(&self.x);
                self.update();
                self.x = -15;
                self.begin();
            }

            Lower => {
                self.dot = 0;
                self.compare = NOWHERE;
                self.update();
                self.after(2, Lower1);
            }
            Lower1 => {
                self.ly = self.line as u8;
                // (The start of the bottom counts as looking for sprites, too.)
                if self.line == HEIGHT as u16 && !self.signal && self.stat & 0x20 != 0 {
                    self.asks |= 2;
                }
                self.after(2, Lower2);
            }
            Lower2 => {
                if std::mem::take(&mut self.late) {
                    self.mode = 0;
                }
                self.compare = self.line as i16;
                self.update();
                self.after(1, Lower3);
            }
            Lower3 => {
                if self.line == HEIGHT as u16 {
                    self.set_mode(1);
                    self.asks |= 1;
                    if !self.signal && self.stat & 0x20 != 0 {
                        self.asks |= 2;
                    }
                    self.mode = 1;
                    self.update();
                    self.picture();
                }
                self.after(LINE - 5, if self.line == LINES - 2 { Last } else { Lower });
                self.line += 1;
            }

            // LY's 0 for nearly all of the last line.
            Last => {
                self.dot = 0;
                self.compare = NOWHERE;
                self.update();
                self.after(2, Last1);
            }
            Last1 => {
                self.ly = 153;
                self.after(if self.cgb { 2 } else { 4 }, Last2);
            }
            Last2 => {
                if !self.cgb {
                    self.ly = 0;
                }
                self.compare = 153;
                self.update();
                self.after(if self.cgb { 4 } else { 2 }, Last3);
            }
            Last3 => {
                self.ly = 0;
                self.compare = if self.cgb { 153 } else { NOWHERE };
                self.update();
                self.after(4, Last4);
            }
            Last4 => {
                self.compare = 0;
                self.update();
                self.after(12, Last5);
            }
            Last5 => self.after(LINE - 24, Last6),
            Last6 => {
                self.window_reached = false;
                self.line = 0;
                self.next = Line;
            }
        }
    }

    /// It was still drawing when the next line was due, which goes on from there without looking for its sprites.
    #[cold]
    fn overrun(&mut self) {
        if self.next == Next::Done {
            self.set_mode(0);
            self.mode = 0;
            self.update();
        }
        if self.line < HEIGHT as u16 {
            let at = self.line as usize * WIDTH;
            self.raw[at + (self.out as usize).min(WIDTH)..at + WIDTH].fill(blank(self.cgb));
        }
        self.count = self.total;
        self.line += 1;
        self.check_wy();
        (self.wait, self.dot) = (0, 0);
        (self.fetching, self.abort) = (false, false);
        if self.line != HEIGHT as u16 {
            self.after(2, Next::Over1);
        } else {
            self.late = (156..=160).contains(&self.x);
            (self.x, self.scrolled) = (-16, false);
            self.next = Next::Lower;
        }
    }

    /// The window starts on the first line it's told to that's the one that's being drawn.
    fn check_wy(&mut self) {
        let line = if (!self.cgb || self.double) && self.compare != NOWHERE { self.compare as u16 } else { self.line };
        if self.on() && self.lcdc & WIN_ON != 0 && self.wy as u16 == line {
            self.window_reached = true;
        }
    }
    /// WY's changed, or the window's been turned on or off.
    fn wy_soon(&mut self) {
        if !self.window_reached {
            let by = if self.double { 6 } else if self.cgb { 0 } else { 2 };
            self.wy_wait = (8 - (self.clock.wrapping_add(by) & 7)) / 2;
        }
    }

    /// Sprite memory as it finds it: if it's being filled, what it finds is whatever's going in.
    fn oam_at(&self, at: usize) -> u8 {
        if self.busy && self.filled > 0 && self.filled < 0xA0 {
            return self.oam[self.filled as usize & !1 | at & 1];
        }
        self.oam[at]
    }
    #[inline]
    fn see(&mut self, at: u16) -> u8 {
        if self.filling {
            self.clash = at;
            return 0;
        }
        self.vram[at as usize]
    }

    /// Whether a sprite's on this line, and one of the first ten.
    fn look(&mut self, i: u8) {
        let at = i as usize * 4;
        if !self.busy || self.halted {
            self.seen = [self.oam_at(at), self.oam_at(at + 1)];
        }
        if self.count == 10 || self.busy && self.halted && !self.cgb {
            return;
        }
        let [y, x] = self.seen;
        let height = if self.lcdc & TALL != 0 { 16 } else { 8 };
        let row = self.line as i16 + 16 - y as i16;
        if (0..height).contains(&row) {
            // Kept from the right to the left, so that the next is always the last; and the first of those at the same place comes first.
            let mut n = self.count as usize;
            while n > 0 && self.found[n - 1].x <= x {
                self.found[n] = self.found[n - 1];
                n -= 1;
            }
            self.found[n] = Found { x, y, index: i };
            self.count += 1;
        }
    }

    // MARK: Drawing a line

    fn begin(&mut self) {
        (self.no_vram_read, self.no_vram_write) = (true, true);
        self.no_insert = false;
        self.bg.clear();
        self.obj.clear();
        // (Rubbish, which is what's thrown away.)
        (0..8).for_each(|_| self.bg.push(Dot::default()));
        (self.out, self.step) = (0, 0);
        (self.fetching, self.abort) = (false, false);
        self.next = Next::Draw;
    }

    /// Where it is, and so many on, as it compares that: in eight bits.
    #[inline]
    fn past(&self, n: i16) -> u8 {
        (self.x + n) as u8
    }

    fn draw(&mut self) {
        if std::mem::take(&mut self.wx166) {
            self.mode = 0;
            self.update();
        }
        let just = std::mem::take(&mut self.wy_just);
        if !just && !self.window && self.window_reached && self.lcdc & WIN_ON != 0 {
            let (x, wx) = (self.x, self.wx);
            let mut start = false;
            if wx == 0 {
                start = x == -7 || x == -16 && self.scx & 7 != 0 || (-15..=-8).contains(&x);
            } else if wx < 166 + self.cgb as u8 {
                if wx == self.past(7) {
                    start = true;
                } else if !self.cgb && wx == self.past(6) && !self.wx_new {
                    start = true;
                    // (What's drawn falls a dot behind where it should be.)
                    if !self.sgb {
                        self.out = self.out.saturating_sub(1);
                    }
                }
            }
            if start {
                self.window_line = self.window_line.wrapping_add(1);
                self.window_x = 0;
                self.bg.clear();
                if wx == 0 && self.scx & 7 != 0 && !self.cgb {
                    return self.after(1, Next::Window);
                }
                self.wx166 = wx == 166;
                self.open_window();
            } else if !self.cgb && wx == 166 && wx == self.past(7) {
                self.window_line = self.window_line.wrapping_add(1);
            }
        }
        self.objects();
    }
    fn open_window(&mut self) {
        (self.window, self.window_fresh) = (true, true);
        self.step = 0;
    }

    fn match_x(&self) -> u8 {
        if self.x < -8 { 0 } else { (self.x + 8) as u8 }
    }

    /// Sees which sprites have been passed, and starts on any that are here.
    fn objects(&mut self) {
        // (Where the window would have started again, it leaves something behind.)
        if self.wx == self.past(7) && (!self.cgb || self.wx == 0) && self.window && !self.window_fresh && self.step == 0 && self.bg.count == 8 {
            self.insert = true;
        }
        let here = self.match_x();
        while self.count > 0 && self.found[self.count as usize - 1].x < here {
            self.count -= 1;
        }
        self.fetching = true;
        self.sprite();
    }

    /// Whether there's a sprite to get before anything else can happen. (A Color gets them even if they're turned off.)
    fn wanted(&self) -> Option<u8> {
        if self.count > 0 && (self.lcdc & OBJ_ON != 0 || self.cgb) { Some(self.found[self.count as usize - 1].x) } else { None }
    }

    /// Gets any sprites that start here, and then goes on a dot.
    fn sprite(&mut self) {
        if self.given_up() {
            return;
        }
        if self.wanted() == Some(self.match_x()) {
            let ready = self.step >= 5 && self.bg.count > 0;
            self.fetch();
            return self.after(1, if ready { Next::Sprite1 } else { Next::Sprite });
        }
        self.along();
    }
    /// Sprites turned off while one was being got.
    fn given_up(&mut self) -> bool {
        if self.abort {
            self.along();
            return true;
        }
        false
    }

    fn along(&mut self) {
        (self.fetching, self.abort) = (false, false);
        self.pixel();
        self.fetch();
        if self.x == WIDTH as i16 {
            return self.finish();
        }
        self.after(1, Next::Draw);
    }

    /// The last of a line's been drawn.
    fn finish(&mut self) {
        (self.x, self.scrolled) = (-16, false);
        if matches!(self.step, 4 | 5) {
            self.data[1] = self.data[0];
        }
        if self.line < HEIGHT as u16 {
            let at = self.line as usize * WIDTH;
            for i in self.out as usize..WIDTH {
                self.raw[at + i] = if i == 0 { blank(self.cgb) } else { self.raw[at + i - 1] };
            }
        }
        if self.line == HEIGHT as u16 - 1 {
            self.window_line = 255;
        }
        // (With the window just off the right, it starts all the same, and so the next line's nothing but window.)
        self.window = !self.cgb && self.window_reached && self.lcdc & WIN_ON != 0 && self.wx == 166;
        if self.window {
            self.window_x = 1;
            self.window_line = self.window_line.wrapping_add(1);
        }
        if !self.double {
            self.set_mode(0);
            self.mode = 0;
            (self.no_oam_read, self.no_oam_write, self.no_vram_read, self.no_vram_write) = (self.cgb, false, false, false);
        }
        self.after(1, Next::Done);
    }

    fn pixel(&mut self) {
        // (Nothing moves while there's a sprite off the left still to come.)
        if self.wanted() == Some(0) {
            return;
        }
        let back = if std::mem::take(&mut self.insert) {
            Dot::default()
        } else {
            if self.bg.count == 0 {
                return;
            }
            self.bg.pop()
        };
        let mut over = back.over;
        let mut front = None;
        if self.obj.count > 0 {
            let d = self.obj.pop();
            if d.colour != 0 && self.lcdc & OBJ_ON != 0 && self.hidden & 4 == 0 {
                front = Some(d);
                over |= d.over;
            }
        }
        if self.x < -8 {
            // The first few dots are thrown away, to scroll by less than a tile.
            if self.x & 7 == (self.scx & 7) as i16 || self.window_fresh && self.x & 7 == 6 && self.scx & 7 == 7 {
                self.x = -8;
            } else if self.x == -9 {
                self.x = -16;
                return;
            } else {
                self.scrolled = true;
            }
        }
        self.window_fresh = false;
        if self.x < 0 {
            self.x += 1;
            return;
        }
        let mut colour = back.colour;
        if self.hidden & if self.window { 2 } else { 1 } != 0 {
            colour = 0;
        }
        if self.lcdc & BG_ON == 0 {
            if self.colour { over = false } else { colour = 0 }
        }
        if colour != 0 && over {
            front = None;
        }
        let v = match (front, self.cgb) {
            (None, false) => GREY | (self.bgp >> (colour * 2) & 3) as u16,
            (Some(d), false) => GREY | (self.obp[d.palette as usize & 1] >> (d.colour * 2) & 3) as u16,
            (None, true) if self.colour => self.colour_at(0, back.palette, colour),
            (Some(d), true) if self.colour => self.colour_at(1, d.palette, d.colour),
            // One for the grey console on a Color: its shades say which of a palette's four.
            (None, true) => self.colour_at(0, 0, self.bgp >> (colour * 2) & 3),
            (Some(d), true) => self.colour_at(1, d.palette & 1, self.obp[d.palette as usize & 1] >> (d.colour * 2) & 3),
        };
        if self.out < WIDTH as u8 && self.line < HEIGHT as u16 {
            self.raw[self.line as usize * WIDTH + self.out as usize] = v;
        }
        self.x += 1;
        self.out = self.out.saturating_add(1);
    }
    pub fn colour_at(&self, which: usize, palette: u8, colour: u8) -> u16 {
        let i = (palette as usize & 7) * 8 + (colour as usize & 3) * 2;
        u16::from_le_bytes([self.palettes[which][i], self.palettes[which][i + 1]]) & 0x7FFF
    }

    fn row_y(&self) -> u8 {
        if self.window { self.window_line } else { (self.line as u8).wrapping_add(self.scy) }
    }

    /// The background's fetcher: two dots each for which tile, its low bits and its high (where it is, then what's there), and then as long as it takes to have room for them.
    fn fetch(&mut self) {
        match self.step {
            0 => {
                self.wx_moved();
                if self.lcdc & WIN_ON == 0 {
                    self.window = false;
                }
                let map = if self.lcdc & if self.window { WIN_MAP } else { BG_MAP } != 0 { 0x1C00 } else { 0x1800 };
                let y = self.row_y();
                let x = if self.window {
                    self.window_x
                } else if self.x < -8 {
                    self.scx >> 3
                } else {
                    self.scx.wrapping_add(self.past(8)).wrapping_sub((self.cgb && !self.fetching) as u8) >> 3
                };
                self.fetch_y = y;
                self.tile_at = map + (y as u16 / 8) * 32 + (x as u16 & 31);
                self.step = 1;
            }
            1 => {
                if !self.wx_glitch {
                    self.tile = self.see(self.tile_at);
                    self.attributes = if self.colour { self.see(self.tile_at | 0x2000) } else { 0 };
                }
                self.step = 2;
            }
            2 | 4 => {
                self.wx_moved();
                let y = if self.cgb { self.fetch_y } else { self.row_y() };
                self.low = self.lcdc & LOW_TILES != 0;
                let at = if self.low { self.tile as u16 * 16 } else { 0x1000u16.wrapping_add((self.tile as i8 as i16 * 16) as u16) };
                self.asked = at + (if self.attributes & 0x40 != 0 { !y } else { y } as u16 & 7) * 2 + (self.step == 4) as u16 + if self.attributes & 8 != 0 { 0x2000 } else { 0 };
                self.step += 1;
            }
            3 | 5 => {
                let n = (self.step == 5) as usize;
                if self.wx_glitch {
                    self.data[n] = self.data[1 - n];
                } else {
                    let low = self.low;
                    let mut v = self.see(self.asked);
                    let real = v;
                    if self.tile_glitch {
                        if !low {
                            v = self.odd;
                        } else if self.tile & 0x80 == 0 {
                            v = self.tile;
                        }
                    }
                    self.data[n] = v;
                    if n == 1 && !self.tile_glitch || low && self.tile_glitch {
                        self.odd = real;
                    }
                }
                self.step += 1;
                if n == 1 {
                    if self.window {
                        self.window_x = (self.window_x + 1) & 31;
                    }
                    self.fill();
                }
            }
            _ => self.fill(),
        }
    }
    /// Puts eight more dots in the queue, once there's room.
    fn fill(&mut self) {
        if self.bg.count > 0 {
            return;
        }
        // (A window that's been turned off part way along leaves a dot where it would have been.)
        if self.window_reached && self.lcdc & WIN_ON == 0 && !self.cgb && !self.no_insert {
            let at = self.past(7);
            if self.wx == if at > 167 { 0 } else { at } {
                self.bg.from = self.bg.from.wrapping_sub(1) & 15;
                self.bg.count = 0;
                self.bg.push(Dot::default());
                return;
            }
        }
        let a = self.attributes;
        for i in 0..8 {
            let bit = if a & 0x20 != 0 { i } else { 7 - i };
            self.bg.push(Dot { colour: self.data[0] >> bit & 1 | (self.data[1] >> bit & 1) << 1, palette: a & 7, priority: 0, over: a & 0x80 != 0 });
        }
        self.step = 0;
    }
    /// On a Color, a fetch where the window's to start gets the last thing again.
    fn wx_moved(&mut self) {
        self.wx_glitch = self.cgb && self.lcdc & WIN_ON != 0 && self.window_reached && if self.wx == 0 {
            self.x <= -8 || self.x == -7 && self.scrolled
        } else {
            self.past(7 + self.window_fresh as i16) == self.wx
        };
    }

    /// Where the row of the sprite that's being got is.
    fn object_line(&self) -> u16 {
        let f = self.found[self.count as usize - 1];
        let [tile, a] = self.sprite;
        let tall = self.lcdc & TALL != 0;
        let mut y = (self.line as u8).wrapping_sub(f.y) & if tall { 15 } else { 7 };
        if a & 0x40 != 0 {
            y ^= if tall { 15 } else { 7 };
        }
        (if tall { tile & 0xFE } else { tile }) as u16 * 16 + y as u16 * 2 + if a & 8 != 0 && self.colour { 0x2000 } else { 0 }
    }
    /// Puts a sprite's dots in with those that are there.
    fn overlay(&mut self) {
        let f = self.found[self.count as usize - 1];
        let a = self.sprite[1];
        while self.obj.count < 8 {
            self.obj.push(Dot::default());
        }
        // (By place, those that come later are further right or have higher numbers, so never go over.)
        let priority = if self.by_place { 0 } else { f.index };
        for i in 0..8u8 {
            let bit = if a & 0x20 != 0 { i } else { 7 - i };
            let colour = self.object[0] >> bit & 1 | (self.object[1] >> bit & 1) << 1;
            let to = &mut self.obj.dots[(self.obj.from + i) as usize & 15];
            if colour != 0 && (to.colour == 0 || to.priority > priority) {
                *to = Dot { colour, palette: if self.colour { a & 7 } else { a >> 4 & 1 }, priority, over: a & 0x80 != 0 };
            }
        }
    }

    // MARK: Registers

    pub fn read(&self, r: u8) -> u8 {
        match r {
            0x40 => self.lcdc,
            0x41 => self.stat | 0x80,
            0x42 => self.scy,
            0x43 => self.scx,
            0x44 => self.ly,
            0x45 => self.lyc,
            0x47 => self.bgp,
            0x48 | 0x49 => self.obp[(r & 1) as usize],
            0x4A => self.wy,
            0x4B => self.wx,
            0x4F if self.cgb => self.bank | 0xFE,
            0x68 | 0x6A if self.cgb => self.index[(r >> 1 & 1) as usize] | 0x40,
            0x69 | 0x6B if self.cgb => {
                let n = (r >> 1 & 1) as usize;
                if self.no_palettes || !self.colour { 0xFF } else { self.palettes[n][self.index[n] as usize & 63] }
            }
            0x6C if self.cgb => self.by_place as u8 | 0xFE,
            _ => 0xFF,
        }
    }
    pub fn write(&mut self, r: u8, v: u8) {
        if self.log && self.logging.len() < 20_000 {
            self.logging.push(Change { line: self.line, dot: self.dot, register: r, value: v });
        }
        match r {
            0x40 => {
                let was = std::mem::replace(&mut self.lcdc, v);
                if (was ^ v) & LCD_ON != 0 {
                    if v & LCD_ON != 0 { self.start() } else { self.stop() }
                }
                if !self.cgb && self.fetching && was & !v & OBJ_ON != 0 {
                    self.abort = true;
                }
                self.wy_soon();
            }
            0x41 => {
                self.stat = self.stat & 7 | v & 0x78;
                self.update();
            }
            0x42 => self.scy = v,
            0x43 => self.scx = v,
            0x45 => {
                // (A Color that's just changing LY sees the new one with whichever of the two it's at.)
                if self.cgb && self.next == Next::Last5 {
                    self.compare = 153;
                    self.update();
                    self.compare = 0;
                }
                self.lyc = v;
                if self.cgb && matches!(self.next, Next::Line1 | Next::Lower1 | Next::Last3 | Next::Last4) {
                    return;
                }
                if self.cgb && self.next == Next::Last2 {
                    self.compare = 153;
                    self.update();
                    self.compare = NOWHERE;
                } else {
                    self.update();
                }
            }
            0x47 => self.bgp = v,
            0x48 | 0x49 => self.obp[(r & 1) as usize] = v,
            0x4A => {
                self.wy = v;
                self.wy_soon();
            }
            0x4B => {
                self.wx = v;
                self.wx_moved();
            }
            0x4F if self.colour => self.bank = v & 1,
            0x68 | 0x6A if self.colour => self.index[(r >> 1 & 1) as usize] = v & 0xBF,
            0x69 | 0x6B if self.colour => {
                let n = (r >> 1 & 1) as usize;
                let i = &mut self.index[n];
                if !self.no_palettes {
                    self.palettes[n][*i as usize & 63] = v;
                }
                if *i & 0x80 != 0 {
                    *i = 0x80 | (*i + 1) & 63;
                }
            }
            0x6C if self.colour => self.by_place = v & 1 != 0,
            _ => {}
        }
    }
    /// The window's been turned off as it was starting.
    pub fn no_window_dot(&mut self) {
        self.no_insert = true;
    }
    /// STAT, written as its line's starting, which is an edge it treats differently.
    pub fn at_edge(&self) -> bool {
        self.next == Next::Line3
    }
    /// Sprite memory's done being filled.
    pub fn freed(&mut self) {
        self.busy = false;
        if self.next == Next::Scan2 {
            self.set_mode(2);
            self.update();
        }
    }
    /// WX has just been changed, or that's worn off.
    pub fn wx_moving(&mut self, on: bool) {
        self.wx_new = on;
    }

    fn start(&mut self) {
        (self.ly, self.line, self.dot) = (0, 0, 0);
        self.window_line = 255;
        (self.window, self.window_reached, self.wx166, self.scrolled, self.late) = (false, false, false, false, false);
        (self.wy_wait, self.wy_just, self.clock) = (0, false, 0);
        self.x = -16;
        self.mode = -1;
        self.set_mode(0);
        self.compare = 0;
        (self.no_oam_read, self.no_oam_write, self.no_vram_read, self.no_vram_write, self.no_palettes) = (false, false, false, false, false);
        self.row = 255;
        // (So that pictures are never more than their usual time apart.)
        if self.since > 10 * LINE {
            self.unseen = true;
            self.picture();
        }
        self.unseen = true;
        self.wait = if self.cgb { 0 } else { 1 };
        self.next = Next::First0;
    }
    fn stop(&mut self) {
        self.next = Next::Off;
        self.ly = 0;
        self.line = 0;
        self.dot = 0;
        self.set_mode(0);
        self.mode = -1;
        (self.no_oam_read, self.no_oam_write, self.no_vram_read, self.no_vram_write, self.no_palettes) = (false, false, false, false, false);
        self.row = 255;
        (self.fetching, self.window_reached, self.late, self.compare) = (false, false, false, 0);
        self.hblank = true;
    }

    /// Straight to a place in the lines below the picture, once what happens at the start of one has, for a machine that starts part way through it.
    pub fn jump(&mut self, line: u16, dot: u16) {
        self.start();
        let last = line == LINES - 1;
        (self.line, self.dot) = (if last { line } else { line + 1 }, dot);
        self.ly = if last { 0 } else { line as u8 };
        self.compare = self.ly as i16;
        self.mode = 1;
        self.set_mode(1);
        self.matched = self.lyc as i16 == self.compare;
        self.stat = self.stat & !4 | if self.matched { 4 } else { 0 };
        self.wait = LINE - dot as i32;
        self.next = if last { Next::Last6 } else { Next::Lower };
        self.unseen = false;
        self.since = (line - HEIGHT as u16) as i32 * LINE + dot as i32;
        self.clock = if self.cgb { 0 } else { 2 };
    }

    pub fn vram_at(&self, a: u16) -> usize {
        a as usize & 0x1FFF | (self.bank as usize) << 13
    }
}

pub fn blank(cgb: bool) -> u16 {
    if cgb { 0x7FFF } else { GREY }
}

impl Sync for Ppu {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.vram[..]);
        s.bytes(&mut self.oam);
        macro_rules! all { ($($f:ident)*) => { $(self.$f.sync(s);)* } }
        all!(colour bank lcdc stat scy scx ly lyc bgp obp wy wx by_place palettes index next wait dot line frame_number frame_ready since unseen asks hblank double sgb halted resting compare mode matched signal);
        all!(no_oam_read no_oam_write no_vram_read no_vram_write no_palettes row busy filled filling clash clock wy_wait wy_just scan found count total seen late scrolled no_insert asked low tile_glitch odd wx_glitch sprite bg obj x out step tile_at tile attributes data fetch_x fetch_y window window_reached window_line window_x window_fresh wx_new insert wx166 fetching abort object_at object);
        if self.count > 10 || self.total > 10 || self.found.iter().any(|f| f.index > 39) {
            s.fail();
            (self.count, self.total) = (0, 0);
            self.found = Default::default();
        }
        // (What's been drawn so far of this one, and the last.)
        for p in [&mut self.raw, &mut self.shown] {
            if s.loading() {
                let mut b = vec![0; p.len() * 2];
                s.bytes(&mut b);
                p.iter_mut().zip(b.chunks_exact(2)).for_each(|(p, b)| *p = u16::from_le_bytes([b[0], b[1]]));
            } else {
                let mut b: Vec<u8> = p.iter().flat_map(|p| p.to_le_bytes()).collect();
                s.bytes(&mut b);
            }
        }
        if s.loading() {
            self.logging.clear();
        }
    }
}
