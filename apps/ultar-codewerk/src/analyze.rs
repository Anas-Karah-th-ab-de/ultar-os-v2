//! A reverse engineering report of a Windows program, read without running it: its make-up
//! (machine, sections with their rights and entropy, entry point, signature), the libraries and
//! functions it imports and – for a library – exports, the printable strings in its bytes, and a
//! plain triage of what its imports let it do (touch other processes' memory, watch for a
//! debugger, encrypt, reach the network, keep itself started).
//!
//! It only describes. Nothing here unpacks, decrypts, patches or runs the program; a packed
//! file is reported as packed, not unpacked. What a file holds is data, never instructions.

use crate::pe::{Program, SecInfo};
use crate::strings::{self, Found, Kind};

/// Entropy at or above this is treated as packed or encrypted.
const HIGH_ENTROPY: f32 = 7.2;
/// Strings read for the overview / for the `strings` part.
const STRINGS_BRIEF: usize = 60;
const STRINGS_FULL: usize = 1200;

/// A triage group: a label and the import names that put a program in it.
const CAPS: &[(&str, &[&str])] = &[
    (
        "reaches into other processes' memory",
        &[
            "WriteProcessMemory",
            "ReadProcessMemory",
            "CreateRemoteThread",
            "OpenProcess",
            "VirtualAllocEx",
            "QueueUserAPC",
            "SetThreadContext",
            "NtUnmapViewOfSection",
        ],
    ),
    (
        "allocates executable memory at run time",
        &["VirtualAlloc", "VirtualProtect", "NtProtectVirtualMemory"],
    ),
    (
        "watches for a debugger or analysis",
        &[
            "IsDebuggerPresent",
            "CheckRemoteDebuggerPresent",
            "NtQueryInformationProcess",
            "OutputDebugString",
        ],
    ),
    (
        "encrypts or hashes data",
        &[
            "CryptEncrypt",
            "CryptDecrypt",
            "CryptHashData",
            "BCryptEncrypt",
        ],
    ),
    (
        "reaches the network",
        &[
            "socket",
            "connect",
            "send",
            "recv",
            "InternetOpen",
            "HttpSendRequest",
            "WinHttpConnect",
            "URLDownloadToFile",
        ],
    ),
    (
        "can keep itself started (registry, services, tasks)",
        &[
            "RegSetValue",
            "CreateService",
            "StartService",
            "RegCreateKey",
        ],
    ),
    (
        "changes its own rights",
        &[
            "AdjustTokenPrivileges",
            "OpenProcessToken",
            "LookupPrivilegeValue",
        ],
    ),
    (
        "starts other programs",
        &["CreateProcess", "ShellExecute", "WinExec"],
    ),
];

/// The triage groups the program falls in, with the import that put it there.
fn caps(p: &Program) -> Vec<String> {
    let funcs: Vec<&str> = p
        .imports
        .iter()
        .flat_map(|i| i.functions.iter().map(String::as_str))
        .collect();
    CAPS.iter()
        .filter_map(|(label, marks)| {
            let hit: Vec<&str> = marks
                .iter()
                .copied()
                .filter(|m| funcs.iter().any(|f| f.starts_with(m)))
                .collect();
            (!hit.is_empty()).then(|| format!("{label} ({})", hit.join(", ")))
        })
        .collect()
}

fn section_line(s: &SecInfo) -> String {
    let flag = if s.entropy >= HIGH_ENTROPY {
        "  <- high entropy (packed/encrypted)"
    } else {
        ""
    };
    format!(
        "  {:<10} {} vsize {:>8} raw {:>8} entropy {:.2}{flag}",
        s.name, s.perms, s.vsize, s.raw_size, s.entropy
    )
}

fn notable(found: &[Found]) -> Vec<String> {
    const MARKS: &[&str] = &[
        "http://",
        "https://",
        "ftp://",
        "HKEY",
        "\\\\",
        ":\\",
        "SELECT ",
        "INSERT ",
        "UPDATE ",
        ".dll",
        ".exe",
        "%s",
        "%d",
        "/c ",
        "cmd",
        "powershell",
        "schtasks",
    ];
    let mut out = Vec::new();
    for f in found {
        if MARKS.iter().any(|m| f.text.contains(m)) && !out.contains(&f.text) {
            out.push(f.text.clone());
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

fn kind_mark(k: Kind) -> &'static str {
    match k {
        Kind::Ascii => "a",
        Kind::Utf16 => "w",
    }
}

/// The report for `part`: "" or "overview", "sections", "imports", "exports", "strings".
pub fn report(p: &Program, bytes: &[u8], part: &str) -> String {
    match part.trim() {
        "sections" => {
            let mut t = String::from("sections (name, rights, size in memory / on disk, entropy):");
            for s in &p.re.secs {
                t.push('\n');
                t.push_str(&section_line(s));
            }
            t
        }
        "imports" => {
            let mut t = format!("{} imported libraries:", p.imports.len());
            for imp in &p.imports {
                t.push_str(&format!(
                    "\n{} ({}): {}",
                    imp.library,
                    imp.functions.len(),
                    imp.functions.join(", ")
                ));
            }
            t
        }
        "exports" => {
            if p.re.exports.is_empty() {
                return "no exports (not a library, or it offers none by name)".to_owned();
            }
            let more = if p.re.exports_more > 0 {
                format!(" (+{} more)", p.re.exports_more)
            } else {
                String::new()
            };
            format!(
                "exported as {} – {} functions{more}:\n{}",
                if p.re.export_name.is_empty() {
                    "?".to_owned()
                } else {
                    p.re.export_name.clone()
                },
                p.re.exports.len(),
                p.re.exports.join(", ")
            )
        }
        "strings" => {
            let found = strings::scan(bytes, STRINGS_FULL);
            let mut t = format!("{} strings (a = one byte, w = UTF-16):", found.len());
            for f in &found {
                t.push_str(&format!("\n[{}] {}", kind_mark(f.kind), f.text));
            }
            t
        }
        _ => overview(p, bytes),
    }
}

fn overview(p: &Program, bytes: &[u8]) -> String {
    let mut t = format!(
        "{} {} program, {}{}",
        p.machine,
        p.subsystem,
        if p.dotnet { ".NET" } else { "native" },
        if p.re.signed {
            ", carries a signature"
        } else {
            ""
        }
    );
    if let Some((_, v)) = p.version.iter().find(|(k, _)| k == "ProductName") {
        t.push_str(&format!(", product {v}"));
    }
    if p.re.entry != 0 {
        t.push_str(&format!(", entry at image+0x{:x}", p.re.entry));
    }
    if !p.packed.is_empty() {
        t.push_str(&format!(
            "\npacked or protected ({}): the code cannot be read as it stands; sections, strings and \
             imports below are of the packed file",
            p.packed.join(", ")
        ));
    }
    t.push_str(&format!("\nsections ({}):", p.re.secs.len()));
    for s in &p.re.secs {
        t.push('\n');
        t.push_str(&section_line(s));
    }
    let libs: Vec<&str> = p.imports.iter().map(|i| i.library.as_str()).collect();
    t.push_str(&format!(
        "\nimports {} libraries: {}",
        libs.len(),
        libs.join(", ")
    ));
    let caps = caps(p);
    if !caps.is_empty() {
        t.push_str("\nwhat its imports allow (triage):");
        for c in &caps {
            t.push_str(&format!("\n  - {c}"));
        }
    }
    tail(p, bytes, &mut t);
    t
}

/// The exports and a first look at the strings, appended to the overview.
fn tail(p: &Program, bytes: &[u8], t: &mut String) {
    if !p.re.exports.is_empty() {
        let shown: Vec<&str> = p.re.exports.iter().take(24).map(String::as_str).collect();
        let more = p.re.exports.len().saturating_sub(shown.len()) as u32 + p.re.exports_more;
        t.push_str(&format!(
            "\nexports {} functions{}: {}",
            p.re.exports.len() + p.re.exports_more as usize,
            if more > 0 {
                format!(" (showing {})", shown.len())
            } else {
                String::new()
            },
            shown.join(", ")
        ));
    }
    let found = strings::scan(bytes, STRINGS_BRIEF);
    let note = notable(&found);
    t.push_str(&format!("\nstrings: {} in the first look", found.len()));
    if !note.is_empty() {
        t.push_str(&format!("; telling ones: {}", note.join(" | ")));
    }
    t.push_str("\nmore with win_analyze part=imports | exports | sections | strings");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::{Analysis, Import, Program, SecInfo};

    fn prog() -> Program {
        Program {
            machine: "x64".into(),
            subsystem: "gui".into(),
            sections: vec![".text".into(), ".packed".into()],
            re: Analysis {
                secs: vec![
                    SecInfo {
                        name: ".text".into(),
                        vsize: 4096,
                        raw_size: 4096,
                        perms: "r-x".into(),
                        entropy: 6.1,
                    },
                    SecInfo {
                        name: ".packed".into(),
                        vsize: 9000,
                        raw_size: 9000,
                        perms: "rwx".into(),
                        entropy: 7.9,
                    },
                ],
                ..Analysis::default()
            },
            imports: vec![Import {
                library: "KERNEL32.dll".into(),
                functions: vec![
                    "VirtualAlloc".into(),
                    "WriteProcessMemory".into(),
                    "IsDebuggerPresent".into(),
                ],
            }],
            ..Program::default()
        }
    }

    #[test]
    fn triage_names_the_capabilities() {
        let c = caps(&prog());
        assert!(c.iter().any(|s| s.contains("other processes' memory")));
        assert!(c.iter().any(|s| s.contains("watches for a debugger")));
        assert!(c.iter().any(|s| s.contains("executable memory")));
    }

    #[test]
    fn overview_flags_high_entropy_and_lists_sections() {
        let o = report(&prog(), b"", "");
        assert!(o.contains(".packed") && o.contains("high entropy"));
        assert!(o.contains("imports 1 libraries"));
    }

    #[test]
    fn strings_part_reads_the_bytes() {
        let t = report(&prog(), b"\x00https://example.com/get\x00", "strings");
        assert!(t.contains("https://example.com/get"));
    }

    #[test]
    fn notable_picks_urls_and_paths() {
        let found = strings::scan(
            b"\x00https://x.y/z\x00C:\\\\Windows\x00plain text here\x00",
            50,
        );
        let n = notable(&found);
        assert!(n.iter().any(|s| s.contains("https://x.y/z")));
    }
}
