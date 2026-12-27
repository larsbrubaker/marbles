//! Gives the build a number made from the game's own source, `MARBLES_BUILD`: friends online must
//! run the very same game (`turns`), or their marbles drift apart.

use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if let (true, Ok(text)) = (
            path.extension().is_some_and(|e| e == "rs"),
            std::fs::read(&path),
        ) {
            out.push((path.to_string_lossy().replace('\\', "/"), text));
        }
    }
}

fn main() {
    let mut all = Vec::new();
    // The marbles roll by the physics library's sums as much as by this crate's.
    for dir in ["src", "../../box3d-rust/src"] {
        println!("cargo:rerun-if-changed={dir}");
        sources(Path::new(dir), &mut all);
    }
    all.sort();
    // FNV-1a. A checkout on Windows may have other line ends.
    let bytes = all
        .iter()
        .flat_map(|(name, text)| name.bytes().chain(text.iter().copied()));
    let hash = bytes.filter(|b| *b != b'\r').fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    println!("cargo:rustc-env=MARBLES_BUILD={hash}");
}
