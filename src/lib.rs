//! PureFrame: closes everything a game doesn't need, brings it all back when it closes.

// Windows handles look like pointers to Rust, but nothing here ever reads what they point to.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

#[cfg(windows)]
pub mod app;
pub mod core;
#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod win;
