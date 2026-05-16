//! Guardrail for Marbles' platform-shell split.
//!
//! Native and WASM crates may wire windows, canvases, render surfaces, input,
//! and the WebRTC transport, but visible game/UI behavior belongs in
//! `marbles-core`.

use std::fs;
use std::path::Path;

const SHELL_CRATES: &[&str] = &["marbles-native/src", "marbles-wasm/src"];

const FORBIDDEN_SNIPPETS: &[&str] = &[
    "marbles_core::game::",
    "marbles_core::render::",
    "marbles_core::ui::marbles_widget",
    "MarblesWidget::",
];

#[test]
fn platform_shells_do_not_construct_game_or_ui_content() {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("marbles-core crate should live under the workspace root");

    let mut violations = Vec::new();
    for shell in SHELL_CRATES {
        visit_rs_files(&workspace_root.join(shell), &mut |path| {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
            for forbidden in FORBIDDEN_SNIPPETS {
                if text.contains(forbidden) {
                    violations.push((path.to_path_buf(), *forbidden));
                }
            }
        });
    }

    if !violations.is_empty() {
        violations.sort();
        let details = violations
            .into_iter()
            .map(|(path, forbidden)| {
                let rel = path.strip_prefix(workspace_root).unwrap_or(&path);
                format!("{} contains `{forbidden}`", rel.display())
            })
            .collect::<Vec<_>>()
            .join("\n");
        panic!(
            "platform shells must not construct game/UI content directly; use shared marbles-core builders instead:\n{details}"
        );
    }
}

fn visit_rs_files(dir: &Path, on_file: &mut impl FnMut(&Path)) {
    if !dir.exists() {
        return;
    }
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read directory {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| {
            panic!("failed to read directory entry in {}: {err}", dir.display());
        });
        let path = entry.path();
        let file_type = entry
            .file_type()
            .unwrap_or_else(|err| panic!("failed to read file type for {}: {err}", path.display()));
        if file_type.is_dir() {
            visit_rs_files(&path, on_file);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            on_file(&path);
        }
    }
}
