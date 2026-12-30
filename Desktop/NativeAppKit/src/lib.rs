//! The subset of Qck NativeAppKit used by Bedboard.
#![allow(non_snake_case)]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod Identity;
pub mod Layout;
pub mod Storage;
pub mod Theme;
#[cfg(windows)]
pub mod Windows;
pub mod Work;

pub use Identity::AppIdentity;
pub use Layout::{Dpi, Metrics};
pub use Theme::{ButtonRole, Palette, ThemeMode};
