//! Which game this build runs as. One binary carries two editions: jmod, the
//! default, and Future Warfare (`JMOD_EDITION=fw`), which plays NX1's maps
//! and weapons with its own menus, map lists and rules.

use std::sync::OnceLock;

/// Whether this process runs as Future Warfare. Read once from
/// `JMOD_EDITION`; anything but `fw` is jmod.
pub fn is_future_warfare() -> bool {
    static FUTURE_WARFARE: OnceLock<bool> = OnceLock::new();
    *FUTURE_WARFARE.get_or_init(|| {
        std::env::var("JMOD_EDITION").is_ok_and(|edition| edition.eq_ignore_ascii_case("fw"))
    })
}

/// The window title's first word.
pub fn title() -> &'static str {
    if is_future_warfare() {
        "Future Warfare"
    } else {
        "jmod"
    }
}
