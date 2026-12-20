//! Copies raw-core's Transit tokens without their tests, which reach into
//! other raw-core modules, so this crate reads the single source without
//! depending on all of raw-core.

use std::env;
use std::fs;
use std::path::PathBuf;

const TOKENS: &str = "../raw-core/src/transit_tokens.rs";

fn main() {
    println!("cargo:rerun-if-changed={TOKENS}");
    let source = fs::read_to_string(TOKENS).expect("raw-core's transit_tokens.rs is readable");
    let items = source
        .find("#[cfg(test)]")
        .map_or(source.as_str(), |tests| &source[..tests]);
    let tokens: String = items
        .lines()
        .filter(|line| !line.starts_with("//!"))
        .map(|line| format!("{line}\n"))
        .collect();
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("transit_tokens.rs"), tokens.trim_start()).expect("OUT_DIR is writable");
}
