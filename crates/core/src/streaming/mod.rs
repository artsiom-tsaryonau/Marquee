//! Native streaming control adapters. These do not open the library, start a
//! backend, launch a game, or implement a video receiver implicitly.
pub mod controls;
pub mod receiver;
pub mod runtime;
mod stage;
pub mod viewer;
pub mod wolf;

pub mod headless;
