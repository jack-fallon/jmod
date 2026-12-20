#[derive(Debug, Clone, Copy)]
pub struct PerkPreset {
    pub reference: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ClassPreset {
    pub name: &'static str,
    pub primary: &'static str,
    pub primary_attachments: &'static [&'static str],
    pub secondary: &'static str,
    pub secondary_attachments: &'static [&'static str],
    pub lethal: &'static str,
    pub tactical: &'static str,
    /// NX1's classTable `loadoutEquipment` for the matching default class.
    pub equipment: &'static str,
    pub perks: &'static [PerkPreset],

    pub deathstreak: &'static str,
}

pub fn default_presets() -> &'static [ClassPreset] {
    if diag::edition::is_future_warfare() {
        &NX1_DEFAULTS
    } else if diag::edition::is_cod_online() {
        &CODOL_DEFAULTS
    } else {
        &DEFAULTS
    }
}

pub(crate) fn nx1_default_name(index: usize, old_name: &str) -> Option<&'static str> {
    let old = DEFAULTS.get(index)?;
    (old_name == old.name).then(|| NX1_DEFAULTS[index].name)
}

pub fn preset_index(name: &str) -> Option<usize> {
    default_presets()
        .iter()
        .position(|preset| preset.name.eq_ignore_ascii_case(name))
}

pub fn preset_at(index: usize) -> Option<&'static ClassPreset> {
    default_presets().get(index)
}

const DEFAULTS: [ClassPreset; 5] = [
    ClassPreset {
        name: "assault",
        primary: "iw4:weapon/ak47_mp",
        primary_attachments: &["acog"],
        secondary: "iw4:weapon/usp_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_fastreload",
            },
            PerkPreset {
                reference: "specialty_bulletdamage",
            },
            PerkPreset {
                reference: "specialty_bulletaccuracy",
            },
        ],
        deathstreak: "specialty_copycat",
    },
    ClassPreset {
        name: "specops",
        primary: "iw4:weapon/ump45_mp",
        primary_attachments: &["silencer"],
        secondary: "iw4:weapon/usp_mp",
        secondary_attachments: &["silencer"],
        lethal: "iw4:weapon/throwingknife_mp",
        tactical: "iw4:weapon/smoke_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_marathon",
            },
            PerkPreset {
                reference: "specialty_lightweight",
            },
            PerkPreset {
                reference: "specialty_heartbreaker",
            },
        ],
        deathstreak: "specialty_finalstand",
    },
    ClassPreset {
        name: "demolitions",
        primary: "iw4:weapon/spas12_mp",
        primary_attachments: &["grip"],
        secondary: "iw4:weapon/deserteagle_mp",
        secondary_attachments: &["fmj"],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/c4_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_scavenger",
            },
            PerkPreset {
                reference: "specialty_explosivedamage",
            },
        ],
        deathstreak: "specialty_combathigh",
    },
    ClassPreset {
        name: "sniper",
        primary: "iw4:weapon/cheytac_mp",
        primary_attachments: &["fmj"],
        secondary: "iw4:weapon/usp_mp",
        secondary_attachments: &["silencer"],
        lethal: "iw4:weapon/throwingknife_mp",

        tactical: "iw4:weapon/smoke_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_bling",
            },
            PerkPreset {
                reference: "specialty_coldblooded",
            },
            PerkPreset {
                reference: "specialty_localjammer",
            },
        ],
        deathstreak: "specialty_copycat",
    },
    ClassPreset {
        name: "famas_burst",
        primary: "iw4:weapon/famas_mp",
        primary_attachments: &["eotech"],
        secondary: "iw4:weapon/beretta_mp",
        secondary_attachments: &["silencer"],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/concussion_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_scavenger",
            },
            PerkPreset {
                reference: "specialty_bulletdamage",
            },
        ],
        deathstreak: "specialty_copycat",
    },
];

const fn perk(reference: &'static str) -> PerkPreset {
    PerkPreset { reference }
}

/// CoD Online's defaults: MW2's classes with CoD Online's own guns (its
/// grenades and equipment are MW2's). The assault rifle carries its red dot;
/// the other guns start without parts.
const CODOL_DEFAULTS: [ClassPreset; 5] = [
    ClassPreset {
        name: "assault",
        primary: "codol:weapon/ak47_mp",
        primary_attachments: &["red_ak"],
        secondary: "codol:weapon/usp_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_fastreload",
            },
            PerkPreset {
                reference: "specialty_bulletdamage",
            },
            PerkPreset {
                reference: "specialty_bulletaccuracy",
            },
        ],
        deathstreak: "specialty_copycat",
    },
    ClassPreset {
        name: "specops",
        primary: "codol:weapon/ump45_mp",
        primary_attachments: &[],
        secondary: "codol:weapon/usp_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/throwingknife_mp",
        tactical: "iw4:weapon/smoke_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_marathon",
            },
            PerkPreset {
                reference: "specialty_lightweight",
            },
            PerkPreset {
                reference: "specialty_heartbreaker",
            },
        ],
        deathstreak: "specialty_finalstand",
    },
    ClassPreset {
        name: "demolitions",
        primary: "codol:weapon/spas12_mp",
        primary_attachments: &[],
        secondary: "codol:weapon/deserteagle_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/c4_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_scavenger",
            },
            PerkPreset {
                reference: "specialty_explosivedamage",
            },
        ],
        deathstreak: "specialty_combathigh",
    },
    ClassPreset {
        name: "sniper",
        primary: "codol:weapon/cheytac_mp",
        primary_attachments: &[],
        secondary: "codol:weapon/usp_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/throwingknife_mp",

        tactical: "iw4:weapon/smoke_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_bling",
            },
            PerkPreset {
                reference: "specialty_coldblooded",
            },
            PerkPreset {
                reference: "specialty_localjammer",
            },
        ],
        deathstreak: "specialty_copycat",
    },
    ClassPreset {
        name: "famas_burst",
        primary: "codol:weapon/famas_mp",
        primary_attachments: &[],
        secondary: "codol:weapon/beretta_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/concussion_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",

        perks: &[
            PerkPreset {
                reference: "specialty_scavenger",
            },
            PerkPreset {
                reference: "specialty_bulletdamage",
            },
        ],
        deathstreak: "specialty_copycat",
    },
];

// First five columns of NX1's multiplayer class table. Use the supported
// grenades and placed equipment, and Hardline in the unfinished Overkill slot.
const NX1_DEFAULTS: [ClassPreset; 5] = [
    ClassPreset {
        name: "Assault",
        primary: "nx1:weapon/ecr_mp",
        primary_attachments: &["match", "reflex"],
        secondary: "nx1:weapon/needler_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/frag_grenade_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",
        perks: &[
            perk("specialty_fastreload"),
            perk("specialty_hardline"),
            perk("specialty_detectexplosive"),
        ],
        deathstreak: "specialty_revenge",
    },
    ClassPreset {
        name: "Assault Heavy",
        primary: "nx1:weapon/scar2_mp",
        primary_attachments: &["match", "reflex"],
        secondary: "nx1:weapon/m320_mp",
        secondary_attachments: &[],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",
        perks: &[
            perk("specialty_scavenger"),
            perk("specialty_flakjacket"),
            perk("specialty_fastadsmove"),
        ],
        deathstreak: "specialty_revenge",
    },
    ClassPreset {
        name: "Assault Burst",
        primary: "nx1:weapon/asmk27_mp",
        primary_attachments: &["gl", "match"],
        secondary: "nx1:weapon/type104_mp",
        secondary_attachments: &["hrof", "reflex"],
        lethal: "iw4:weapon/frag_grenade_mp",
        tactical: "iw4:weapon/concussion_grenade_mp",
        equipment: "iw4:weapon/c4_mp",
        perks: &[
            perk("specialty_fastreload"),
            perk("specialty_hardline"),
            perk("specialty_quieter"),
        ],
        deathstreak: "specialty_revenge",
    },
    ClassPreset {
        name: "Assault Energy",
        primary: "nx1:weapon/pulserifle_mp",
        primary_attachments: &["acog", "xmags"],
        secondary: "nx1:weapon/glock_mp",
        secondary_attachments: &["akimbo", "xmags"],
        lethal: "iw4:weapon/frag_grenade_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",
        perks: &[
            perk("specialty_paint"),
            perk("specialty_coldblooded"),
            perk("specialty_quieter"),
        ],
        deathstreak: "specialty_revenge",
    },
    ClassPreset {
        name: "Run And Gun",
        primary: "nx1:weapon/type104_mp",
        primary_attachments: &["match", "reflex"],
        secondary: "nx1:weapon/glock_mp",
        secondary_attachments: &["reflex", "xmags"],
        lethal: "iw4:weapon/semtex_mp",
        tactical: "iw4:weapon/flash_grenade_mp",
        equipment: "iw4:weapon/claymore_mp",
        perks: &[
            perk("specialty_longersprint"),
            perk("specialty_quickdraw"),
            perk("specialty_fastadsmove"),
        ],
        deathstreak: "specialty_revenge",
    },
];
