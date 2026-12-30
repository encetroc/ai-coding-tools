//! Semantic `desktop` stack backend (nested `niri` and headless `labwc`).

use anyhow::Result;
use serde_json::Value as V;
use std::path::Path;
use std::process::Command;

pub mod wayland;

pub trait Display {
    fn bind(&self, c: &mut Command);
    fn check(&mut self) -> Result<()>;
    fn verify(&mut self) -> Result<()>;
    fn visible(&self) -> Result<bool>;
    fn click(&mut self, node: &V) -> Result<()>;
    fn key(&mut self, spec: &str) -> Result<()>;
    fn capture(&mut self, path: &Path) -> Result<()>;
}
