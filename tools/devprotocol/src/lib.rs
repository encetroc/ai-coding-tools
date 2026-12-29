//! Reusable Rust implementation of `devcheck` semantic protocol 1.
//!
//! - [`p_core`]: Stack-agnostic protocol 1 transport, framing, authentication,
//!   standard types, and handler dispatch (always enabled, zero GUI dependencies).
//! - `p_egui`: Optional `egui` adapter (enabled via the `p-egui` Cargo feature).

pub mod p_core;

#[cfg(feature = "p-egui")]
pub mod p_egui;
