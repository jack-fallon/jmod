#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UserCmd {
    pub server_time: i32,
    pub buttons: u32,
    pub angles: [i32; 3],
    pub weapon: u16,
    pub weapon_mapped: u16,
    pub off_hand_index: u16,
    pub forwardmove: i8,
    pub rightmove: i8,
    pub melee_charge_yaw: f32,
    pub melee_charge_dist: u8,
    pub selected_location: [u8; 3],
    pub remote_control: [u8; 2],
    /// Set while an outside system (such as a Skate mode) moves the player:
    /// pmove takes this pose instead of walking. Not a retail field.
    pub external: Option<ExternalPose>,
}

/// A pose supplied from outside pmove, in world units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExternalPose {
    pub origin: [f32; 3],
    pub velocity: [f32; 3],
    pub on_ground: bool,
}

pub mod buttons {
    pub const ATTACK: u32 = 0x1;

    pub const SPRINT: u32 = 1 << 1;

    pub const MELEE_CHARGE: u32 = 0x4;

    pub const USE: u32 = 0x8;

    pub const RELOAD: u32 = 0x10;

    pub const USE_RELOAD: u32 = 0x20;

    pub const PRONE: u32 = 0x100;

    pub const CROUCH: u32 = 0x200;

    pub const JUMP: u32 = 0x400;

    pub const ADS: u32 = 0x800;

    pub const STANCE_HELD: u32 = 0x1000;

    pub const BREATH: u32 = 0x2000;

    /// This machine's player is holding the breath button (the local view's
    /// scope steadies off it; the server never needs it).
    pub mod local_breath {
        use core::sync::atomic::{AtomicBool, Ordering};
        static HELD: AtomicBool = AtomicBool::new(false);
        pub fn set(held: bool) {
            HELD.store(held, Ordering::Relaxed);
        }
        pub fn held() -> bool {
            HELD.load(Ordering::Relaxed)
        }
    }

    pub const FRAG: u32 = 0x4000;

    pub const SMOKE: u32 = 0x8000;

    pub const LOCATION_SELECT: u32 = 0x10000;

    pub const THROW: u32 = 0x80000;

    pub const REMOTE_CONTROL: u32 = 0x100000;

    pub const OFFHAND_HOLD_CANCEL: u32 = 0x200000;

    /// NX1's dpad-up equipment, sent with FRAG so the throw runs as usual.
    pub const EQUIPMENT: u32 = 0x400000;

    /// jmod: the grappling hook (`grapple on`). Not a retail button.
    pub const GRAPPLE: u32 = 0x800000;

    pub const SPRINT_INTERFERING: u32 = 0xcc35;
}
