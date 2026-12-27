//! Which game this build runs as. One binary carries three editions: jmod,
//! the default; Future Warfare (`JMOD_EDITION=fw`), which plays NX1's maps
//! and weapons with its own menus, map lists and rules; and CoD Online
//! (`JMOD_EDITION=codol`), which plays CoD Online's maps on MW2's rules and
//! menus.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    Jmod,
    FutureWarfare,
    CodOnline,
}

/// This process's edition. Read once from `JMOD_EDITION`: `fw`, `codol`,
/// anything else is jmod.
pub fn edition() -> Edition {
    static EDITION: OnceLock<Edition> = OnceLock::new();
    *EDITION.get_or_init(|| match std::env::var("JMOD_EDITION") {
        Ok(name) if name.eq_ignore_ascii_case("fw") => Edition::FutureWarfare,
        Ok(name) if name.eq_ignore_ascii_case("codol") => Edition::CodOnline,
        _ => Edition::Jmod,
    })
}

/// Whether this process runs as Future Warfare.
pub fn is_future_warfare() -> bool {
    edition() == Edition::FutureWarfare
}

/// Whether this process runs as CoD Online.
pub fn is_cod_online() -> bool {
    edition() == Edition::CodOnline
}

/// Whether CoD Online's guns and grenades load: in its own edition, and in
/// jmod beside the other games' when CoD Online is installed
/// (`JMOD_CODOL_GUNS=0` leaves them out of jmod).
pub fn loads_codol_guns() -> bool {
    match edition() {
        Edition::CodOnline => true,
        Edition::FutureWarfare => false,
        Edition::Jmod => !std::env::var("JMOD_CODOL_GUNS").is_ok_and(|value| value == "0"),
    }
}

/// Whether NX1's guns load: in Future Warfare, and in jmod beside the other
/// games' when NX1's files are set up (`JMOD_NX1_GUNS=0` leaves them out).
pub fn loads_nx1_guns() -> bool {
    match edition() {
        Edition::FutureWarfare => true,
        Edition::CodOnline => false,
        Edition::Jmod => !std::env::var("JMOD_NX1_GUNS").is_ok_and(|value| value == "0"),
    }
}

/// Whether this edition's menus list `map` (a `game:stem` key). Future
/// Warfare lists NX1's maps only and CoD Online its own; jmod lists all.
pub fn lists_map(map: &str) -> bool {
    match edition() {
        Edition::FutureWarfare => map.starts_with("nx1:"),
        Edition::CodOnline => map.starts_with("codol:"),
        Edition::Jmod => true,
    }
}

/// The window title's first word.
pub fn title() -> &'static str {
    match edition() {
        Edition::Jmod => "jmod",
        Edition::FutureWarfare => "Future Warfare",
        Edition::CodOnline => "CoD Online",
    }
}
