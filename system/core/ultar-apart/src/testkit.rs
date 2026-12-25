//! For tests: a program in place of an app's helper that breaks as a hostile file breaks one.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// What a start of the program does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// It dies with its first question.
    Dies,
    /// It never answers.
    Hangs,
    /// It is the real helper.
    Works,
}

/// A program that counts its starts; what the first ones do is written down, all later ones are
/// the real helper.
#[derive(Debug)]
pub struct StandIn(PathBuf);

impl StandIn {
    /// Writes the program into `folder`, in place of the program `real`.
    pub fn new(folder: &Path, real: &str, starts: &[Start]) -> io::Result<StandIn> {
        let mut cases = String::new();
        for (before, start) in starts.iter().enumerate() {
            let does = match start {
                Start::Dies => "head -c 4 >/dev/null; kill -SEGV $$",
                Start::Hangs => "exec sleep 600",
                Start::Works => continue,
            };
            cases += &format!("{}) {does} ;;\n", before + 1);
        }
        let script = format!(
            "#!/bin/sh\necho $$ >>\"$0.starts\"\ncase $(wc -l <\"$0.starts\") in\n{cases}esac\n\
             exec \"{real}\" \"$@\"\n"
        );
        std::fs::create_dir_all(folder)?;
        let program = folder.join("helper");
        std::fs::write(&program, script)?;
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o700))?;
        Ok(StandIn(program))
    }

    /// The program ([`crate::Origin::set`]).
    pub fn program(&self) -> PathBuf {
        self.0.clone()
    }

    /// The process of each start, the first one first.
    pub fn started(&self) -> Vec<u32> {
        let lines = std::fs::read_to_string(self.0.with_extension("starts"));
        let lines = lines.unwrap_or_default();
        lines.lines().filter_map(|id| id.parse().ok()).collect()
    }
}
