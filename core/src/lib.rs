//! A Game Boy and a Game Boy Color, and a debugger for them. It has no clock,
//! threads or windows of its own, and does the same thing every time.
#![allow(clippy::precedence)]
pub mod apu;
pub mod asm;
pub mod board;
pub mod boot;
pub mod camera;
pub mod cart;
pub mod console;
pub mod cpu;
pub mod debug;
pub mod disasm;
pub mod expr;
pub mod inspect;
pub mod isa;
pub mod mapper;
pub mod names;
pub mod place;
pub mod png;
pub mod ppu;
pub mod printer;
pub mod rewind;
pub mod session;
pub mod sgb;
pub mod state;
pub mod symbols;
pub use console::{Console, Setup, Stop};
