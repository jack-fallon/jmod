use gamemode_iw4::ffa;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreeForAllRules {
    pub gametype_token: &'static str,
    pub display_name: &'static str,
    pub score_limit: i32,
    pub time_limit_ms: u32,
}

impl FreeForAllRules {
    pub const fn retail_defaults() -> Self {
        Self {
            gametype_token: ffa::GAMETYPE_TOKEN,
            display_name: ffa::DISPLAY_NAME,
            score_limit: ffa::SCORE_LIMIT,
            time_limit_ms: ffa::TIME_LIMIT_MS,
        }
    }
}

pub const FFA: FreeForAllRules = FreeForAllRules::retail_defaults();

/// The score a match of `kind` plays to when nothing overrides it (0: none).
pub fn default_score_limit(kind: gamemode_iw4::GameModeKind) -> i32 {
    use gamemode_iw4::GameModeKind as Kind;
    match kind {
        Kind::Domination => gamemode_iw4::dom::SCORE_LIMIT,
        Kind::TeamDeathmatch => gamemode_iw4::war::SCORE_LIMIT,
        Kind::CaptureTheFlag => gamemode_iw4::ctf::SCORE_LIMIT,
        Kind::Headquarters => gamemode_iw4::koth::SCORE_LIMIT,
        Kind::Demolition | Kind::SearchAndDestroy | Kind::Sabotage | Kind::Sandbox => 0,
        _ => FFA.score_limit,
    }
}

/// Limits picked in the lobby's Game Setup for the next match on this
/// machine: `None` keeps the mode's (or map's) own, `Some(0)` is unlimited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LobbyLimits {
    pub score_limit: Option<i32>,
    pub time_limit_minutes: Option<u32>,
}

static LOBBY_LIMITS: std::sync::Mutex<LobbyLimits> =
    std::sync::Mutex::new(LobbyLimits { score_limit: None, time_limit_minutes: None });

pub fn set_lobby_limits(limits: LobbyLimits) {
    *LOBBY_LIMITS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = limits;
}

pub fn lobby_limits() -> LobbyLimits {
    *LOBBY_LIMITS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The round a Zombies match starts on and the points everyone gets, unless
/// its lobby says otherwise.
pub const ZOMBIES_START: (u16, i32) = (1, 500);

static ZOMBIES_STARTS: std::sync::Mutex<(u16, i32)> = std::sync::Mutex::new(ZOMBIES_START);

pub fn set_zombies_start(start: (u16, i32)) {
    *ZOMBIES_STARTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = start;
}

pub fn zombies_start() -> (u16, i32) {
    *ZOMBIES_STARTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Game Setup's "Bot Models" toggle: bots wear random outfits from the
/// Appearance catalog instead of the map's soldiers.
static BOT_CUSTOM_MODELS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_bot_custom_models(on: bool) {
    BOT_CUSTOM_MODELS.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn bot_custom_models() -> bool {
    BOT_CUSTOM_MODELS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Names given to bots this run (see `bots::names`), so code that only sees
/// a client's packed name can still tell a bot. `bot` and `dummy`, the names
/// bots used to all share, always count.
static BOT_NAMES: std::sync::RwLock<Vec<[u8; entity_iw4::CLIENT_STATE_NAME_LEN]>> = std::sync::RwLock::new(Vec::new());

pub fn mark_bot_name(name: [u8; entity_iw4::CLIENT_STATE_NAME_LEN]) {
    let mut names = BOT_NAMES.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !names.contains(&name) {
        names.push(name);
    }
}

pub fn is_bot_name(name: &[u8; entity_iw4::CLIENT_STATE_NAME_LEN]) -> bool {
    *name == entity_iw4::pack_client_state_name("bot")
        || *name == entity_iw4::pack_client_state_name("dummy")
        || BOT_NAMES
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(name)
}
