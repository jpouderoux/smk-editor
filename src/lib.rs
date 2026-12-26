//! Super Mario Kart track and battle arena editor: everything but the user interface.
#[cfg(windows)]
mod memory;
pub mod arena;
pub mod asm65;
mod arena_patch;
pub mod background;
pub mod battle;
pub mod borders;
pub mod circuit;
pub mod coast;
pub mod codec;
pub mod doc;
pub mod level;
pub mod menus;
pub mod rom;
pub mod route;
pub mod theme;
pub mod elements;
pub mod emulator;
pub mod extra;
pub mod gallery;
pub mod test_drive;
