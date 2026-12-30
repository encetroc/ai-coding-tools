//! Standalone Linux verification client (`rig-verify`).
//!
//! Organized into:
//! - [`core`]: Session lifecycle, protocol 1 client, assertions, evidence/report generation, visual diff.
//! - [`desktop`]: Semantic `desktop` stack display backends (nested `niri` and headless `labwc`).
//! - [`doctor`]: Shared host & display capability diagnostics used by `rig doctor` and `rig-verify doctor`.

pub mod core;
pub mod desktop;
pub mod doctor;
