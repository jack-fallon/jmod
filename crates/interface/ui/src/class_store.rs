use bevy::prelude::*;

use crate::class_setup::{ClassSetupScratch, ClassSlotState};
use frame::{HostClassLoadouts, HostClassSlot};

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct SessionClassStore {
    pub slots: Vec<ClassSlotState>,
    /// The outfit shared by every class: Allies, Axis, FFA / Sandbox keys.
    pub look: [String; 4],
    pub look_still: bool,

    pub equipped: Option<usize>,
    pub selected: usize,
}

impl Default for SessionClassStore {
    fn default() -> Self {
        Self::from_presets()
    }
}

impl SessionClassStore {
    pub fn from_presets() -> Self {
        Self {
            slots: crate::class_setup::default_slots(),
            look: Default::default(),
            look_still: false,
            equipped: None,
            selected: 0,
        }
    }

    pub fn commit_slots(&mut self, scratch: &ClassSetupScratch) {
        self.slots = scratch.slots.clone();
        self.look = scratch.look.clone();
        self.look_still = scratch.look_still;
        self.selected = scratch.selected;
    }

    pub fn commit_equip(&mut self, selected: usize) {
        if selected < self.slots.len() {
            self.selected = selected;
            self.equipped = Some(selected);
        }
    }

    pub fn equipped_slot(&self) -> Option<&ClassSlotState> {
        self.equipped.and_then(|i| self.slots.get(i))
    }

    pub fn apply_coverage_locks(&mut self, reasons: impl IntoIterator<Item = Option<String>>) {
        for (slot, reason) in self.slots.iter_mut().zip(reasons) {
            slot.lock_reason = reason;
        }
    }
}

impl From<&ClassSlotState> for HostClassSlot {
    fn from(slot: &ClassSlotState) -> Self {
        Self {
            name: slot.name.clone(),
            primary: slot.primary.clone(),
            primary_attachments: slot.primary_attachments.clone(),
            secondary: slot.secondary.clone(),
            secondary_attachments: slot.secondary_attachments.clone(),
            // Danger Close and Tactician each take the other grenade slot.
            lethal: if slot.has_lethal() { slot.lethal.clone() } else { String::new() },
            tactical: if slot.has_tactical() { slot.tactical.clone() } else { String::new() },
            // The Equipment slot is NX1's; jmod classes carry no extra item.
            equipment: if diag::edition::is_future_warfare() {
                slot.equipment.clone()
            } else {
                String::new()
            },
            killstreaks: slot.killstreaks.clone(),
            perks: [slot.perk1.clone(), slot.perk2.clone(), slot.perk3.clone()],
            wildcard: slot.wildcard.clone(),
            extra_perk: slot.extra_perk.clone(),
            camos: slot.camos.clone(),
            // jmod has no deathstreaks; Future Warfare keeps NX1's.
            deathstreak: if diag::edition::is_future_warfare() {
                slot.deathstreak.clone()
            } else {
                String::new()
            },
        }
    }
}

pub(crate) fn sync_host_class_loadouts(
    scratch: Res<ClassSetupScratch>,
    mut store: ResMut<SessionClassStore>,
    mut host: ResMut<HostClassLoadouts>,
) {
    if !scratch.is_changed() {
        return;
    }
    store.commit_slots(&scratch);
    host.slots = scratch.slots.iter().map(HostClassSlot::from).collect();
}

const CLASS_FILE_HEADER: &str = "iw4l-classes 1";
const NX1_CLASS_FILE_HEADER: &str = "iw4l-classes 2";

const DEFAULT_EQUIPMENT: &str = "iw4:weapon/claymore_mp";

const LOOK_FILE_HEADER: &str = "iw4l-appearance 1";

#[derive(Resource, Default)]
pub(crate) struct ClassStoreFile {
    path: Option<std::path::PathBuf>,
    loaded: bool,
    written: Option<String>,
    retry_at: Option<std::time::Instant>,
    look_path: Option<std::path::PathBuf>,
    look_written: Option<String>,
}

/// The shared outfit file: a header, then `allies`, `axis`, `ffa` and `zombies` lines
/// of `side<TAB>key` (an empty key wears the native soldier), and `spin`
/// (0 keeps the preview still).
fn encode_look(look: &[String; 4], still: bool) -> String {
    let mut out = String::from(LOOK_FILE_HEADER);
    out.push('\n');
    for (side, key) in ["allies", "axis", "ffa", "zombies"].iter().zip(look) {
        out.push_str(&format!("{side}\t{}\n", clean_field(key)));
    }
    out.push_str(&format!("spin\t{}\n", u8::from(!still)));
    out
}

fn decode_look(text: &str) -> Option<([String; 4], bool)> {
    let mut lines = text.lines();
    if lines.next()? != LOOK_FILE_HEADER {
        return None;
    }
    let mut look: [String; 4] = Default::default();
    let mut still = false;
    for line in lines {
        let (side, key) = line.split_once('\t').unwrap_or((line, ""));
        if side == "spin" {
            still = key.trim() == "0";
            continue;
        }
        let index = match side {
            "allies" => 0,
            "axis" => 1,
            "ffa" => 2,
            "zombies" => 3,
            _ => continue,
        };
        look[index] = key.trim().to_owned();
    }
    Some((look, still))
}

fn clean_field(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn encode_slots(slots: &[ClassSlotState]) -> String {
    let mut out = String::from(if diag::edition::is_future_warfare() {
        NX1_CLASS_FILE_HEADER
    } else {
        CLASS_FILE_HEADER
    });
    out.push('\n');
    for slot in slots {
        let attachments = |list: &[String]| {
            list.iter()
                .map(|value| clean_field(value).replace(',', " "))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut fields = vec![
            clean_field(&slot.name),
            clean_field(&slot.primary),
            attachments(&slot.primary_attachments),
            clean_field(&slot.secondary),
            attachments(&slot.secondary_attachments),
            clean_field(&slot.lethal),
            clean_field(&slot.tactical),
            clean_field(&slot.perk1),
            clean_field(&slot.perk2),
            clean_field(&slot.perk3),
            clean_field(&slot.deathstreak),
            clean_field(&slot.equipment),
            clean_field(&slot.killstreaks[0]),
            clean_field(&slot.killstreaks[1]),
            clean_field(&slot.killstreaks[2]),
        ];
        // Only a class with a wildcard says so: builds from before them can
        // still read the rest.
        let camo = slot.camos.iter().any(|camo| camo != assets::NO_CAMO);
        if camo || slot.wildcard != crate::class_setup::NO_PERK {
            fields.extend([clean_field(&slot.wildcard), clean_field(&slot.extra_perk)]);
        }
        // Likewise its camos, after the wildcard's two.
        if camo {
            fields.extend(slot.camos.iter().map(|camo| clean_field(camo)));
        }
        out.push_str(&fields.join("\t"));
        out.push('\n');
    }
    out
}

/// The classes, and the outfits a file from when each class kept its own
/// carried (per side, the first class's that was set).
/// Whether a saved weapon is one Create a Class no longer offers.
fn dropped_weapon(value: &str) -> bool {
    value
        .split_once(":weapon/")
        .is_some_and(|(game, base)| {
            assets::not_a_loadout_choice(base).is_some() || (game == "codol" && assets::codol_needs_lock_on(base))
        })
}

/// Whether a saved attachment is one Create a Class withholds for this gun
/// (`assets::attachment_withheld`, e.g. BO1's flamethrower).
fn withheld_attachment(weapon: &str, attachment: &str) -> bool {
    weapon
        .split_once(':')
        .and_then(|(ns, _)| assets::AssetNamespace::parse(ns))
        .is_some_and(|ns| assets::attachment_withheld(ns, attachment))
}

/// A saved attachment list without the ones no longer offered.
fn kept_attachments(weapon: &str, field: &str) -> Vec<String> {
    field
        .split(',')
        .filter(|value| !value.is_empty() && !withheld_attachment(weapon, value))
        .map(str::to_owned)
        .collect()
}

fn decode_slots(text: &str) -> Option<(Vec<ClassSlotState>, [String; 4])> {
    let mut lines = text.lines();
    if !matches!(lines.next()?, CLASS_FILE_HEADER | NX1_CLASS_FILE_HEADER) {
        return None;
    }
    let mut slots = Vec::new();
    let mut look: [String; 4] = Default::default();
    for line in lines.filter(|line| !line.is_empty()) {
        let mut fields: Vec<&str> = line.split('\t').collect();
        // Files from before the equipment slot: NX1 classes carry a claymore.
        if fields.len() == 11 {
            fields.push(DEFAULT_EQUIPMENT);
        }
        // ... and before the killstreak picker: the default streaks.
        if fields.len() == 12 {
            fields.extend([crate::class_setup::NO_STREAK; 3]);
        }
        // Appearance was per class for a while; it is shared now.
        if fields.len() == 18 {
            for (side, key) in fields.drain(15..).enumerate() {
                if look[side].is_empty() {
                    look[side] = key.to_owned();
                }
            }
        }
        // A class without a wildcard.
        if fields.len() == 15 {
            fields.extend([crate::class_setup::NO_PERK; 2]);
        }
        // ... or without camos.
        if fields.len() == 17 {
            fields.extend([assets::NO_CAMO; 2]);
        }
        let [
            name,
            primary,
            primary_attachments,
            secondary,
            secondary_attachments,
            lethal,
            tactical,
            perk1,
            perk2,
            perk3,
            deathstreak,
            equipment,
            streak1,
            streak2,
            streak3,
            wildcard,
            extra_perk,
            camo1,
            camo2,
        ] = fields.as_slice()
        else {
            return None;
        };
        // A gun Create a Class no longer offers (killstreak, Juggernaut,
        // development weapons: `assets::not_a_loadout_choice`) becomes the
        // slot's default gun, without attachments.
        let default = ClassSlotState::default_for(slots.len());
        // An NX1 gun that is MW2's own becomes MW2's.
        let twins = [*primary, *secondary].map(assets::nx1_mw2_twin);
        let primary = twins[0].as_deref().unwrap_or(primary);
        let secondary = twins[1].as_deref().unwrap_or(secondary);
        // CoD Online's edition offers only its own guns: another game's
        // becomes the slot's default too.
        let (primary, primary_attachments) = if dropped_weapon(primary)
            || !crate::class_setup::gun_offered(primary)
        {
            (default.primary.clone(), default.primary_attachments.clone())
        } else {
            (primary.to_owned(), kept_attachments(primary, primary_attachments))
        };
        let (secondary, secondary_attachments) = if dropped_weapon(secondary)
            || !crate::class_setup::gun_offered(secondary)
        {
            (default.secondary.clone(), default.secondary_attachments.clone())
        } else {
            (secondary.to_owned(), kept_attachments(secondary, secondary_attachments))
        };
        let camos = [camo1, camo2].map(|camo| {
            if assets::camo_number(camo) != 0 {
                (*camo).to_owned()
            } else {
                assets::NO_CAMO.to_owned()
            }
        });
        // CoD Online's classes from before it had its own perks.
        let [perk1, perk2, perk3] = codol_perks([perk1, perk2, perk3], &default)
            .unwrap_or_else(|| [perk1, perk2, perk3].map(|perk| (*perk).to_owned()));
        slots.push(ClassSlotState {
            name: (*name).to_owned(),
            primary,
            primary_attachments,
            secondary,
            secondary_attachments,
            // Other games' lethals and special grenades that are not offered
            // become MW2's.
            lethal: crate::class_setup::mw2_lethal(lethal),
            tactical: crate::class_setup::mw2_tactical(tactical),
            perk1,
            perk2,
            perk3,
            // jmod has no deathstreaks: a saved one is dropped.
            deathstreak: if diag::edition::is_future_warfare() {
                (*deathstreak).to_owned()
            } else {
                crate::class_setup::NO_PERK.to_owned()
            },
            equipment: if dropped_weapon(equipment) {
                default.equipment.clone()
            } else {
                (*equipment).to_owned()
            },
            // A streak this edition does not offer (NX1's Night Raven in
            // jmod), or one not ready yet, leaves its slot empty.
            killstreaks: [streak1, streak2, streak3].map(|s| {
                let offered = gamemode_iw4::killstreaks::Killstreak::from_name(s).is_none_or(|streak| {
                    assets::streak_playable(streak)
                        && gamemode_iw4::killstreaks::Killstreak::offered(sim::streak_set())
                        .contains(&streak)
                });
                if offered {
                    (*s).to_owned()
                } else {
                    crate::class_setup::NO_STREAK.to_owned()
                }
            }),
            wildcard: (*wildcard).to_owned(),
            extra_perk: (*extra_perk).to_owned(),
            camos,
            lock_reason: None,
        });
    }
    (!slots.is_empty()).then_some((slots, look))
}

/// The class's perks in CoD Online's, when that edition reads a class with
/// perks it does not offer.
fn codol_perks(saved: [&str; 3], default: &ClassSlotState) -> Option<[String; 3]> {
    if !diag::edition::is_cod_online() {
        return None;
    }
    assets::codol_perks_from_mw2(saved, [&default.perk1, &default.perk2, &default.perk3])
}

pub(crate) fn load_class_store(
    identity: Option<Res<frame::LaunchIdentity>>,
    mut file: ResMut<ClassStoreFile>,
    mut scratch: ResMut<ClassSetupScratch>,
) {
    if file.loaded {
        return;
    }
    let Some(identity) = identity else {
        return;
    };
    if identity.artifacts.as_os_str().is_empty() {
        return;
    }
    // Each edition keeps its own classes: jmod's may hold other games' guns
    // that Future Warfare never loads, Future Warfare's hold NX1's and CoD
    // Online's its own.
    let name = if diag::edition::is_future_warfare() {
        "classes-future-warfare.txt"
    } else if diag::edition::is_cod_online() {
        "classes-cod-online.txt"
    } else {
        "classes.txt"
    };
    // Test runs bring their own classes and leave the player's alone.
    let path = std::env::var_os("JMOD_CLASSES_PATH").map_or_else(
        || diag::home::profile_beside(&identity.artifacts).join(name),
        std::path::PathBuf::from,
    );
    file.loaded = true;
    let look_name = if diag::edition::is_future_warfare() {
        "appearance-future-warfare.txt"
    } else if diag::edition::is_cod_online() {
        "appearance-cod-online.txt"
    } else {
        "appearance.txt"
    };
    let look_path = diag::home::profile_beside(&identity.artifacts).join(look_name);
    let mut legacy_look = None;
    match std::fs::read_to_string(&path) {
        Ok(text) => match decode_slots(&text) {
            Some((mut slots, look)) => {
                diag::info!(Ui, "classes: {} read from {}", slots.len(), path.display());
                // A class whose lethal or special grenade was swapped for MW2's on
                // load is written back once, so the file holds the fix.
                let legacy_nx1_names = diag::edition::is_future_warfare()
                    && text.lines().next() == Some(CLASS_FILE_HEADER);
                if legacy_nx1_names {
                    for (index, slot) in slots.iter_mut().enumerate() {
                        if let Some(name) = crate::class_presets::nx1_default_name(index, &slot.name) {
                            slot.name = name.to_owned();
                        }
                    }
                }
                let migrated = legacy_nx1_names || text.lines().skip(1).any(|line| {
                    let field = |n| line.split('\t').nth(n);
                    [1, 3, 11].into_iter().any(|n| field(n).is_some_and(dropped_weapon))
                        || [(1, 2), (3, 4)].into_iter().any(|(gun, list)| {
                            let gun = field(gun).unwrap_or_default();
                            field(list).is_some_and(|list| {
                                list.split(',').any(|a| withheld_attachment(gun, a))
                            })
                        })
                        || field(5).is_some_and(|lethal| crate::class_setup::mw2_lethal(lethal) != lethal)
                        || field(6).is_some_and(|tactical| {
                            crate::class_setup::mw2_tactical(tactical) != tactical
                        })
                        || [7, 8, 9].map(|n| field(n).unwrap_or_default()).into_iter().any(|perk| {
                            diag::edition::is_cod_online()
                                && !matches!(perk, "" | crate::class_setup::NO_PERK)
                                && assets::codol_perk(perk).is_none()
                        })
                });
                // (An empty "written" still waits for the store to take the
                // loaded classes before anything is saved.)
                file.written = Some(if migrated { String::new() } else { encode_slots(&slots) });
                // Files from when there were five classes get the new slots'
                // defaults after their own classes.
                crate::class_setup::pad_slots(&mut slots);
                scratch.slots = slots;
                legacy_look = Some(look);
                scratch.reset_navigation();
            }
            None => {
                diag::warn!(
                    Ui,
                    "classes: {} is not a class file this build reads; file preserved",
                    path.display()
                );
                return;
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            diag::warn!(
                Ui,
                "classes: cannot read {}: {error}; file preserved",
                path.display()
            );
            return;
        }
    }
    file.path = Some(path);
    load_look(&look_path, legacy_look, &mut file, &mut scratch);
}

/// Reads the shared outfit; without its file, takes the one the class file
/// carried from when each class kept its own.
fn load_look(
    path: &std::path::Path,
    legacy: Option<[String; 4]>,
    file: &mut ClassStoreFile,
    scratch: &mut ClassSetupScratch,
) {
    match std::fs::read_to_string(path) {
        Ok(text) => match decode_look(&text) {
            Some((look, still)) => {
                file.look_written = Some(encode_look(&look, still));
                scratch.look = look;
                scratch.look_still = still;
            }
            None => {
                diag::warn!(Ui, "appearance: {} is not a file this build reads; file preserved", path.display());
                return;
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(look) = legacy.filter(|look| look.iter().any(|key| !key.is_empty())) {
                diag::info!(Ui, "appearance: taken from the per-class picks in the class file");
                scratch.look = look;
            }
        }
        Err(error) => {
            diag::warn!(Ui, "appearance: cannot read {}: {error}; file preserved", path.display());
            return;
        }
    }
    scratch.bump_revision();
    file.look_path = Some(path.to_owned());
}

fn write_class_file(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let pending = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        let mut output = std::fs::File::create(&pending)?;
        output.write_all(contents.as_bytes())?;
        output.sync_all()?;
        drop(output);
        std::fs::rename(&pending, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&pending);
    }
    result
}

pub(crate) fn save_class_store(
    store: Res<SessionClassStore>,
    mut file: ResMut<ClassStoreFile>,
    menu_shots: Option<Res<crate::MenuShotPlan>>,
) {
    // The menu screenshot tour edits classes to show them; it never saves.
    if menu_shots.is_some() {
        return;
    }
    if !file.loaded
        || file
            .retry_at
            .is_some_and(|at| std::time::Instant::now() < at)
    {
        return;
    }
    if !store.is_changed() && file.retry_at.is_none() && file.written.is_some() {
        return;
    }
    if let Some(look_path) = file.look_path.clone() {
        let contents = encode_look(&store.look, store.look_still);
        if file.look_written.as_ref() != Some(&contents) {
            match write_class_file(&look_path, &contents) {
                Ok(()) => file.look_written = Some(contents),
                Err(error) => {
                    diag::warn!(Ui, "appearance: cannot write {}: {error}", look_path.display());
                    file.retry_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
                    return;
                }
            }
        }
    }
    let Some(path) = file.path.clone() else {
        return;
    };
    let contents = encode_slots(&store.slots);
    if file.written.as_ref() == Some(&contents) {
        return;
    }
    match write_class_file(&path, &contents) {
        Ok(()) => {
            file.written = Some(contents);
            file.retry_at = None;
        }
        Err(error) => {
            diag::warn!(Ui, "classes: cannot write {}: {error}", path.display());
            file.retry_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
        }
    }
}

#[cfg(test)]
mod wildcard_file_tests {
    use super::*;

    #[test]
    fn wildcards_are_saved_and_old_files_have_none() {
        let mut slots = crate::class_setup::default_slots();
        let old = encode_slots(&slots);
        assert!(old.lines().skip(1).all(|line| line.split('\t').count() == 15));
        slots[1].wildcard = "wildcard_perk1_greed".to_owned();
        slots[1].extra_perk = "specialty_scavenger".to_owned();
        slots[2].primary = "iw4:weapon/m4_mp".to_owned();
        slots[2].camos[0] = "iw4:camo/desert".to_owned();
        let (read, _) = decode_slots(&encode_slots(&slots)).unwrap();
        assert_eq!(read[1].wildcard, "wildcard_perk1_greed");
        assert_eq!(read[1].extra_perk, "specialty_scavenger");
        assert_eq!(read[2].camos, ["iw4:camo/desert", assets::NO_CAMO]);
        assert_eq!(read[1].camos, [assets::NO_CAMO; 2]);
        assert_eq!(read[0].wildcard, crate::class_setup::NO_PERK);
    }
}
