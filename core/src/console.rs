//! The whole machine.

use crate::board::{Board, Model, HZ};
use crate::boot;
use crate::cart::{Cart, Colour};
use crate::cpu::{Cpu, Event};
use crate::printer::Printer;
use crate::state::{State, Sync};
use std::sync::Arc;

/// Why the machine stopped running.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    /// It ran as long as it was asked to.
    Done,
    /// A frame finished.
    Frame,
    /// The debugger stopped it.
    Debugger,
}

/// Which consoles there are to choose from: the first is whichever suits the cartridge.
pub const MODELS: [(&str, Option<Model>); 5] = [("auto", None), ("dmg", Some(Model::Dmg)), ("pocket", Some(Model::Pocket)), ("super", Some(Model::Super)), ("color", Some(Model::Color))];

/// How it's set up: what the user's chosen, rather than anything to do with the cartridge.
#[derive(Clone)]
pub struct Setup {
    pub model: Option<Model>,
    /// A console's own boot ROM, if there is one that suits: otherwise it's ours.
    pub boots: Vec<Arc<[u8]>>,
    /// Whether to see the console start, or go straight to the game.
    pub opening: bool,
    /// What time it is for cartridges with a clock: seconds since 1970. (It's always the same if it isn't said, so everything happens the same way twice.)
    pub time: i64,
    /// Which colours a game for the grey console has on a Color: or whichever its name comes to.
    pub scheme: Option<usize>,
    /// There's a printer on the end of the cable.
    pub printer: bool,
    pub border: bool,
}
impl Default for Setup {
    fn default() -> Setup {
        // (The 21st of April 1989, when there first was one.)
        Setup { model: None, boots: vec![], opening: false, time: 609_120_000, scheme: None, printer: false, border: true }
    }
}

pub struct Console {
    pub cpu: Cpu,
    pub board: Board,
    pub setup: Setup,
    /// The program's run into something that isn't an instruction, or where there's no memory.
    pub crashed: bool,
}

const MAGIC: &[u8; 8] = b"MACBOY\x01\x01";
/// The magic, the cartridge's number, and which console it is.
const HEAD: usize = 16;

impl Console {
    pub fn new(cart: Arc<Cart>, setup: Setup) -> Console {
        let mut c = Console { cpu: Cpu::default(), board: Self::board(&cart, &setup), setup, crashed: false };
        c.start();
        c
    }
    /// Which console a cartridge gets.
    pub fn suits(cart: &Cart, setup: &Setup) -> Model {
        setup.model.unwrap_or(if cart.colour == Colour::No { Model::Dmg } else { Model::Color })
    }
    fn board(cart: &Arc<Cart>, s: &Setup) -> Board {
        let model = Self::suits(cart, s);
        let rom = s.boots.iter().find(|b| boot::suits(b, model)).cloned().unwrap_or_else(|| boot::ours(model));
        let mut b = Board::new(cart.clone(), model, rom);
        b.printer = s.printer.then(|| Box::new(Printer::default()));
        b.border = s.border;
        b.compose();
        b
    }
    /// As it is when it's switched on: or if there's no opening to be seen, as that leaves it.
    fn start(&mut self) {
        if !self.setup.opening {
            boot::skip(&mut self.cpu, &mut self.board, self.setup.scheme);
        } else if boot::which(&self.board.boot).is_none() {
            boot::prepare(&mut self.board, self.setup.scheme);
        }
        self.board.compose();
    }
    /// Whether the boot ROM it's using is a console's own.
    pub fn own_boot(&self) -> bool {
        boot::which(&self.board.boot).is_some()
    }

    /// What time it is for the cartridge.
    pub fn time(&self) -> i64 {
        self.setup.time + (self.board.now / HZ) as i64
    }

    /// Off and on again. What's saved on the cartridge stays, and so do the buttons.
    pub fn power_cycle(&mut self) {
        let time = self.time();
        let mut b = Self::board(&self.board.cart, &self.setup);
        let was = &mut self.board;
        b.mapper.carry(&mut was.mapper, was.now);
        b.buttons = was.buttons;
        b.apu.muted = was.apu.muted;
        b.ppu.hidden = was.ppu.hidden;
        b.ppu.log = was.ppu.log;
        b.shades = was.shades;
        b.border = was.border;
        b.ppu.frame_number = was.ppu.frame_number;
        if let (Some(a), Some(b)) = (&mut b.printer, &mut was.printer) {
            a.paper = std::mem::take(&mut b.paper);
        }
        self.board = b;
        self.setup.time = time;
        self.cpu = Cpu::default();
        self.crashed = false;
        self.start();
    }

    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / HZ as f64
    }
    /// Where the next instruction is, with its bank.
    pub fn pc(&self) -> u32 {
        self.board.place(self.cpu.pc)
    }

    // MARK: Running

    /// One instruction, or an interrupt; or if it's waiting, a cycle of that.
    #[inline]
    pub fn step(&mut self) {
        self.cpu.step(&mut self.board);
        if self.cpu.event != Event::None {
            self.event();
        }
        // (What there is where there's nothing is an instruction to go to $38: and if there's nothing there either, it never leaves.)
        if self.cpu.pc == 0x38 && !self.crashed && self.board.peek8(self.pc()) == 0xFF {
            self.crashed = true;
        }
    }
    #[cold]
    fn event(&mut self) {
        match self.cpu.event {
            Event::Locked => self.crashed = true,
            Event::Message => self.message(),
            _ => {}
        }
    }
    /// `ld d, d`, then a jump over $6464, 0 and some words, is something said to a debugger.
    fn message(&mut self) {
        let b = &self.board;
        let at = |i: u16| b.peek8(b.place(self.cpu.pc.wrapping_add(i)));
        if at(0) != 0x18 || [at(2), at(3), at(4), at(5)] != [0x64, 0x64, 0, 0] {
            return;
        }
        let text: String = (6..at(1) as u16 + 2).map(at).take_while(|c| *c != 0).map(char::from).collect();
        self.board.messages.push(text);
    }

    /// Runs until `target`, in clocks since it was switched on, or until a frame finishes.
    pub fn run(&mut self, target: u64) -> Stop {
        while self.board.now < target {
            self.step();
            if self.board.frame_ready {
                self.frame_done();
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    /// Takes note of the end of a frame, and puts the picture together.
    pub fn frame_done(&mut self) {
        self.board.frame_ready = false;
        self.board.compose();
    }

    /// Brings the sound up to now, so it's all there to be taken.
    pub fn settle(&mut self) {
        let now = self.board.now;
        self.board.apu.run_to(now);
    }
    pub fn take_audio(&mut self, into: &mut Vec<i16>) {
        into.append(&mut self.board.apu.output);
    }

    // MARK: Save states

    fn sync(&mut self, s: &mut State) {
        self.board.sync(s);
        self.cpu.sync(s);
        self.crashed.sync(s);
    }
    /// Which console it is, and whether there's anything on the cable.
    fn kind(&self) -> u32 {
        self.board.model as u32 | (self.board.printer.is_some() as u32) << 8
    }

    /// Everything but the ROMs.
    pub fn save_state(&mut self) -> Vec<u8> {
        self.settle();
        let mut s = State::saver();
        s.bytes(&mut MAGIC.clone());
        let (mut id, mut kind) = (self.board.cart.id, self.kind());
        id.sync(&mut s);
        kind.sync(&mut s);
        self.sync(&mut s);
        s.finish()
    }

    /// Goes back to a saved state. If it can't, the machine's as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut magic = [0u8; 8];
        let (mut id, mut kind) = (0u32, 0u32);
        let mut s = State::loader(data);
        s.bytes(&mut magic);
        id.sync(&mut s);
        kind.sync(&mut s);
        if &magic != MAGIC {
            return Err(if magic[..6] == MAGIC[..6] { "This state is from a different version of MacBoy.".into() } else { "This isn’t a MacBoy state.".into() });
        }
        if id != self.board.cart.id {
            return Err("This state was saved with a different cartridge.".into());
        }
        if kind & 0xFF != self.kind() & 0xFF {
            return Err(match MODELS.iter().filter_map(|m| m.1).find(|m| *m as u32 == kind & 0xFF) {
                Some(m) => format!("This state was saved on a {}, and this is a {}.", m.name(), self.board.model.name()),
                None => "This state is damaged.".into(),
            });
        }
        let before = self.save_state();
        self.sync(&mut s);
        if !s.complete() {
            let mut b = State::loader(&before[HEAD..]);
            self.sync(&mut b);
            return Err("This state is damaged.".into());
        }
        Ok(())
    }
}

/// Buttons' names as bits: `2:a` is the second player's.
pub fn buttons(names: &[&str]) -> Result<u16, String> {
    names.iter().try_fold(0, |v, n| {
        let (second, name) = match n.strip_prefix("2:") { Some(r) => (8, r), None => (0, *n) };
        crate::board::BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(name)).map(|i| v | 1 << (i + second)).ok_or(format!("“{n}” isn’t a button. They’re: {}.", crate::board::BUTTONS.join(", ")))
    })
}
