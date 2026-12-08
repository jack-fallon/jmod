//! Scan Git-tracked files for private artifacts and source references that
//! should be reviewed before publication. Commit history and release bundles
//! have separate checks.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::shell::Res;

fn leak(rel: &str) -> Option<&'static str> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    let ext = ext.as_deref().unwrap_or("");
    if rel == "context" || rel.starts_with("context/") {
        return Some("working memory under context/");
    }
    // `.env` is machine-local: games root, deploy host, the release CA path.
    // `.env.example` is the template and is meant to be here.
    if name == ".env" || (name.starts_with(".env.") && name != ".env.example") {
        return Some("machine-local .env");
    }
    // A private key, or the cert material that sits next to one. The public CA
    // pem a player trusts is generated at release time, never committed.
    if matches!(
        ext,
        "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "ppk"
    ) || matches!(name, "id_rsa" | "id_ecdsa" | "id_ed25519")
    {
        return Some("key or certificate material");
    }
    // A piece of somebody's game install. IW4L reads these; it never ships one.
    if matches!(
        ext,
        "ff" | "iwd"
            | "iwi"
            | "d3dbsp"
            | "bik"
            | "iwuv"
            | "pak"
            | "gsc"
            | "csc"
            | "xpak"
            | "ipak"
            | "sabs"
            | "sabl"
            | "xex"
    ) {
        return Some("original game data");
    }
    // A retail image, or anything else prebuilt. Nothing here is distributed as
    // a binary; the release archive is built from source by `make launcher`.
    if matches!(ext, "exe" | "dll" | "so" | "dylib" | "pdb" | "msi") {
        return Some("executable or library image");
    }
    None
}

/// The text form of a private key, wherever it is pasted. Extension rules miss
/// a key inside a `.md` walkthrough or a `.json` fixture; this does not.
const KEY_BLOCK: &str = "-----BEGIN";
const KEY_WORDS: &[&str] = &["PRIVATE KEY-----", "OPENSSH PRIVATE KEY"];

fn pasted_key(text: &str) -> bool {
    text.match_indices(KEY_BLOCK).any(|(at, _)| {
        let line_end = text[at..].find('\n').map_or(text.len(), |end| at + end);
        KEY_WORDS
            .iter()
            .any(|word| text[at..line_end].contains(word))
    })
}

struct Finding {
    path: PathBuf,
    line: usize,
    what: String,
    text: String,
}

fn tracked(root: &Path) -> Res<Vec<PathBuf>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|error| format!("git ls-files: {error}"))?;
    if !out.status.success() {
        return Err("git ls-files failed".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect())
}

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

/// A script file pinned by content hash and line range. Nothing here reads one,
/// and a `ScriptGap` id, which names a hole in our own runtime, is not this
/// shape.
fn gsc_citation(lower: &str) -> bool {
    let Some(at) = lower.find(".gsc@sha256:") else {
        return lower.find(".gsc#l").is_some_and(|at| {
            lower[at + ".gsc#l".len()..]
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_digit)
        });
    };
    lower[at + ".gsc@sha256:".len()..]
        .bytes()
        .take_while(|b| is_hex(*b))
        .count()
        >= 16
}

fn source_reference(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
            continue;
        }
        for tag in [
            b"dat_".as_slice(),
            b"fun_",
            b"lab_",
            b"ptr_",
            b"sub_",
            b"loc_",
            b"unk_",
        ] {
            if bytes[i..].starts_with(tag) {
                let rest = &bytes[i + tag.len()..];
                let n = rest.iter().take_while(|b| is_hex(**b)).count();
                // A suffix after the digits does not redeem the name:
                // `fun_00436990_sift` is still a decompiler symbol.
                if (6..=8).contains(&n) && !rest.get(n).is_some_and(|b| is_hex(*b)) {
                    let tag = std::str::from_utf8(tag).expect("ascii tag");
                    return Some(format!("decompiler symbol {tag}"));
                }
            }
        }
    }
    if gsc_citation(&lower) {
        return Some("script citation (path, hash and line range)".to_string());
    }
    None
}

/// Git's own rule: a NUL in the head of the file means binary. Such a file has
/// no lines to scan. The path rules also apply to binaries.
fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

pub fn run_cli(root: &Path) -> Res<()> {
    let mut leaks = Vec::new();
    let mut references = Vec::new();
    let mut scanned = 0usize;
    for path in tracked(root)? {
        let rel = path.to_string_lossy().replace('\\', "/");
        if let Some(what) = leak(&rel) {
            leaks.push(Finding {
                path: path.clone(),
                line: 0,
                what: what.to_string(),
                text: "(path)".to_string(),
            });
            continue;
        }
        // Anything unreadable is a hole, not a pass: say so instead of skipping.
        let bytes = std::fs::read(root.join(&path))
            .map_err(|error| format!("{}: unreadable, so unscanned: {error}", path.display()))?;
        if looks_binary(&bytes) {
            continue;
        }
        // Not every text file is valid UTF-8; what is in one still counts.
        let text = String::from_utf8_lossy(&bytes);
        // The checker contains the signatures it scans for.
        if rel == "xtask/src/publish_check.rs" {
            continue;
        }
        if pasted_key(&text) {
            leaks.push(Finding {
                path: path.clone(),
                line: text[..text.find(KEY_BLOCK).unwrap_or(0)].lines().count() + 1,
                what: "pasted private key".to_string(),
                text: "(redacted)".to_string(),
            });
            continue;
        }
        scanned += 1;
        for (n, line) in text.lines().enumerate() {
            if let Some(what) = source_reference(line) {
                references.push(Finding {
                    path: path.clone(),
                    line: n + 1,
                    what,
                    text: line.trim().chars().take(120).collect(),
                });
            }
        }
    }
    for finding in leaks.iter().chain(&references) {
        println!(
            "{}:{}: {} — {}",
            finding.path.display(),
            finding.line,
            finding.what,
            finding.text
        );
    }
    if !leaks.is_empty() {
        return Err(format!(
            "{} tracked file(s) contain material that should stay private",
            leaks.len()
        ));
    }
    if !references.is_empty() {
        return Err(format!(
            "{} decompiler names or pinned script references need review",
            references.len()
        ));
    }
    println!(
        "publish-check: scanned {scanned} tracked text files. No blocked paths or patterns found."
    );
    Ok(())
}
