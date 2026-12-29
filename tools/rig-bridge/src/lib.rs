//! App-side verification server library for `rig-verify` semantic protocol 1.
//!
//! - [`core`]: Stack-agnostic protocol 1 transport, framing, authentication,
//!   standard types, and handler dispatch (always enabled, zero GUI dependencies).
//! - `desktop`: Optional `desktop` (`egui`) adapter (enabled via the `desktop` Cargo feature).

pub mod core;

#[cfg(feature = "desktop")]
pub mod desktop;
