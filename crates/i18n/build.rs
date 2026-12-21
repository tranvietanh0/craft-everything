//! Joins each language's catalog folder (`catalogs/<code>/`) into one file per language, which
//! `src/lib.rs` embeds. `tests/it/catalog_join.rs` reads this file as a module.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    join_catalogs(&manifest.join("catalogs"), &out_dir.join("i18n"));
}

/// Joins each language's catalog files (`catalogs/<code>/*.tsv`, in name order) into
/// `<out>/<code>.tsv`, which `lib.rs` embeds. A PR adds its strings in a file of its own, so two
/// PRs that add strings don't touch the same lines (#1465).
pub fn join_catalogs(src: &Path, out: &Path) {
    println!("cargo::rerun-if-changed={}", src.display());
    let dirs = match entries(src) {
        Ok(paths) => paths.into_iter().filter(|p| p.is_dir()),
        Err(e) => return println!("cargo::error=reading {}: {e}", src.display()),
    };
    // Start from nothing, so a language whose folder was removed doesn't keep its old catalog.
    if let Err(e) = std::fs::remove_dir_all(out).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
        return println!("cargo::error=clearing {}: {e}", out.display());
    }
    if let Err(e) = std::fs::create_dir_all(out) {
        return println!("cargo::error=making {}: {e}", out.display());
    }
    for dir in dirs {
        let files = match entries(&dir) {
            Ok(paths) => paths.into_iter().filter(|p| p.extension().is_some_and(|x| x == "tsv")),
            Err(e) => {
                println!("cargo::error=reading {}: {e}", dir.display());
                continue;
            }
        };
        let files: Vec<PathBuf> = files.collect();
        for file in &files {
            // The folder's scan sees a new or changed file; a listed file that's gone sees a removal.
            println!("cargo::rerun-if-changed={}", file.display());
        }
        let joined = match join_files(&files) {
            Ok(joined) => joined,
            Err(problems) => {
                for p in problems {
                    println!("cargo::error={p}");
                }
                continue;
            }
        };
        let Some(code) = dir.file_name() else { continue };
        let target = out.join(code).with_extension("tsv");
        if let Err(e) = std::fs::write(&target, joined) {
            println!("cargo::error=writing {}: {e}", target.display());
        }
    }
}

/// One language's catalog files joined in the order given, or what's wrong: a file that can't be
/// read, or a key (the text before the first tab) that two lines carry, which would leave one
/// translation unused depending on which file sorts last.
pub fn join_files(files: &[PathBuf]) -> Result<String, Vec<String>> {
    let (mut joined, mut problems) = (String::new(), Vec::new());
    let mut seen: std::collections::HashMap<String, PathBuf> = std::collections::HashMap::new();
    for file in files {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("reading {}: {e}", file.display()));
                continue;
            }
        };
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            let Some((key, _)) = line.split_once('\t').filter(|(k, _)| !k.is_empty()) else { continue };
            if let Some(first) = seen.insert(key.to_string(), file.clone()) {
                problems.push(format!("{key:?} is in both {} and {}", first.display(), file.display()));
            }
        }
        joined.push_str(&text);
        if !text.ends_with('\n') {
            joined.push('\n');
        }
    }
    if problems.is_empty() { Ok(joined) } else { Err(problems) }
}

/// A folder's entries in name order; an entry that can't be read is an error, not a gap.
fn entries(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = std::fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}
