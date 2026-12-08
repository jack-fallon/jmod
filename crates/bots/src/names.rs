//! Bot names: read from `iw4l-artifacts/profile/bot_names.txt` (one name a
//! line, `#` starts a comment), shuffled, and dealt out without repeats
//! until the list runs out. The file is made with placeholder names the
//! first time a bot joins; edit it freely, it is read again on each new deal.

use std::path::PathBuf;

const PLACEHOLDERS: &[&str] = &[
    "Hawkins", "Volkov", "Reyes", "Kowalski", "Okafor", "Lindqvist", "Tanaka", "Moreau", "Brennan",
    "Duarte", "Novak", "Achterberg", "Sullivan", "Petrov", "Haddad", "Fischer", "Castillo", "Mbeki",
    "O'Rourke", "Laurent", "Ivanova", "Kaminski", "Sato", "Delgado", "Whitlock", "Bianchi", "Varga",
    "Nakamura", "Abernathy", "Quinn", "Rasmussen", "Ferreira", "Gallagher", "Szabo", "Kruger",
    "Moretti", "Halvorsen", "Abara", "Vance", "Ortega",
];

/// The names file, under the working directory's artifacts like the rest
/// of the player's profile.
pub fn names_path() -> PathBuf {
    PathBuf::from("iw4l-artifacts").join("profile").join("bot_names.txt")
}

fn read_names() -> Vec<String> {
    let path = names_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            let text = format!(
                "# Bot names, one a line. Shuffled each match; lines starting with # are skipped.\n# Names longer than 15 characters are cut short.\n{}\n",
                PLACEHOLDERS.join("\n")
            );
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match std::fs::write(&path, &text) {
                Ok(()) => diag::info!(Sim, "bots: wrote placeholder names to {}", path.display()),
                Err(error) => diag::warn!(Sim, "bots: cannot write {}: {error}", path.display()),
            }
            text
        }
    };
    let mut names: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|name| truncate(&name, entity_iw4::CLIENT_STATE_NAME_LEN - 1))
        .filter(|name| !name.is_empty())
        .collect();
    // Drop repeats anywhere in the file (after truncation, so two names
    // cut to the same 15 bytes count as one), keeping the first.
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    if names.is_empty() {
        names = PLACEHOLDERS.iter().map(|name| (*name).to_owned()).collect();
    }
    names
}

fn truncate(name: &str, bytes: usize) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if out.len() + c.len_utf8() > bytes {
            break;
        }
        out.push(c);
    }
    out
}

/// A shuffled deck of names, dealt one at a time.
#[derive(Default)]
pub struct NameDeck {
    deck: Vec<String>,
    rng: u64,
}

impl NameDeck {
    /// The next name, reshuffling the file's list when the deck is empty.
    pub fn deal(&mut self) -> String {
        if self.deck.is_empty() {
            if self.rng == 0 {
                self.rng = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
                    | 1;
            }
            self.deck = read_names();
            for i in (1..self.deck.len()).rev() {
                let j = (self.next() % (i as u64 + 1)) as usize;
                self.deck.swap(i, j);
            }
        }
        let name = self.deck.pop().unwrap_or_else(|| "Bot".to_owned());
        sim::rules::mark_bot_name(entity_iw4::pack_client_state_name(&name));
        name
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}
