//! Compile-fail cases whose rejection comes from rustc itself (type
//! errors, borrowck, name resolution) rather than from the macro's own
//! diagnostics. rustc's rendered text for these changes between
//! releases (help notes, implementor lists, gutter alignment), so
//! instead of trybuild's exact `.stderr` match this checks only the set
//! of error codes, which is stable.
//!
//! Each case in `tests/compile_fail_codes/` declares its expected codes
//! on a line `// error-codes: E0277, E0433`. All cases are built as bins
//! of one generated crate with `cargo check --keep-going
//! --message-format=json`, and each bin's set of error codes must equal
//! its declared set. An error without a code counts as `<none>`, so a
//! case that the macro itself rejects fails loudly.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const NO_CODE: &str = "<none>";

struct Case {
    name: String,
    path: PathBuf,
    expected: BTreeSet<String>,
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `CARGO_TARGET_DIR` when set, otherwise the workspace-relative
/// `target/`.
fn target_dir() -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => manifest_dir().join("../target"),
    }
}

fn load_cases(dir: &Path) -> Vec<Case> {
    let mut cases: Vec<Case> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .map(|path| {
            let src = std::fs::read_to_string(&path).unwrap();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let line = src
                .lines()
                .find_map(|l| l.trim().strip_prefix("// error-codes:"))
                .unwrap_or_else(|| panic!("{name}: missing `// error-codes:` line"));
            let expected: BTreeSet<String> = line
                .split(',')
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty())
                .collect();
            assert!(!expected.is_empty(), "{name}: no error codes declared");
            Case {
                name,
                path,
                expected,
            }
        })
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    cases
}

fn write_project(project: &Path, cases: &[Case]) {
    std::fs::create_dir_all(project).unwrap();
    let diapause = manifest_dir();
    let mut toml = format!(
        "[package]\n\
         name = \"diapause-compile-fail-codes\"\n\
         version = \"0.0.0\"\n\
         edition = \"2024\"\n\
         publish = false\n\
         \n\
         [dependencies]\n\
         diapause = {{ path = {:?} }}\n\
         \n\
         # Keeps the generated crate out of the enclosing workspace.\n\
         [workspace]\n",
        diapause.display().to_string()
    );
    for case in cases {
        write!(
            toml,
            "\n[[bin]]\nname = {:?}\npath = {:?}\n",
            case.name,
            case.path.display().to_string()
        )
        .unwrap();
    }
    std::fs::write(project.join("Cargo.toml"), toml).unwrap();
    // Same dependency versions as the workspace, and no registry lookup.
    std::fs::copy(diapause.join("../Cargo.lock"), project.join("Cargo.lock")).unwrap();
}

/// Error codes per bin, plus the rendered diagnostics for failure
/// reports.
fn check(project: &Path) -> BTreeMap<String, (BTreeSet<String>, String)> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["check", "--bins", "--keep-going", "--message-format=json"])
        .arg("--manifest-path")
        .arg(project.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", project.join("target"))
        .output()
        .unwrap();
    let mut by_bin: BTreeMap<String, (BTreeSet<String>, String)> = BTreeMap::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if msg["reason"] != "compiler-message" || msg["message"]["level"] != "error" {
            continue;
        }
        let bin = msg["target"]["name"].as_str().unwrap().to_owned();
        let code = msg["message"]["code"]["code"].as_str().unwrap_or(NO_CODE);
        let entry = by_bin.entry(bin).or_default();
        entry.0.insert(code.to_owned());
        entry
            .1
            .push_str(msg["message"]["rendered"].as_str().unwrap_or_default());
    }
    if by_bin.is_empty() && !output.status.success() {
        panic!(
            "cargo check failed without compiler errors:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    by_bin
}

#[test]
fn compile_fail_codes() {
    let cases = load_cases(&manifest_dir().join("tests/compile_fail_codes"));
    let project = target_dir().join("tests/diapause-compile-fail-codes");
    write_project(&project, &cases);
    let actual = check(&project);

    let mut failures = String::new();
    for case in &cases {
        let (codes, rendered) = actual.get(&case.name).cloned().unwrap_or_default();
        if codes != case.expected {
            writeln!(
                failures,
                "{}: expected {:?}, got {:?}\n{rendered}",
                case.name, case.expected, codes
            )
            .unwrap();
        }
    }
    assert!(failures.is_empty(), "\n{failures}");
}
