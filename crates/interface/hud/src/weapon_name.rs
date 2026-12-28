use assets::{PreparedLocalizedStrings, PreparedWeapons};

use crate::gaps::{GapCause, HudGap, HudPresentationGaps};

pub(crate) fn localized_weapon_name(
    viewmodel_index: u32,
    weapons: Option<&PreparedWeapons>,
    strings: Option<&PreparedLocalizedStrings>,
    gaps: &mut HudPresentationGaps,
) -> Option<String> {
    let Some(weapons) = weapons else {
        gaps.raise(GapCause::NameNoWeaponCatalog);
        return None;
    };
    if let Some(name) = codol_name(&weapons.0, viewmodel_index) {
        gaps.clear(HudGap::WeaponDisplayName);
        gaps.clear(HudGap::LocalizedText);
        return Some(name.to_owned());
    }
    let Some(key) = weapons.0.display_name_key_of(viewmodel_index) else {
        gaps.raise(GapCause::NameNoDisplayNameKey { viewmodel_index });
        return None;
    };
    gaps.clear(HudGap::WeaponDisplayName);
    let Some(strings) = strings else {
        gaps.raise(GapCause::NoStringTable);
        return None;
    };
    let text = match weapons.0.identity_namespace_of(viewmodel_index) {
        Some(namespace) => strings.0.text_in(namespace, key),
        None => strings.0.text(key),
    };
    match text {
        Some(text) => {
            gaps.clear(HudGap::LocalizedText);
            // A T6 configuration is named with its attachments, as IW4's
            // own rows are (`M4A1 Red Dot Sight`).
            let mut name = text.to_owned();
            for key in weapons.0.attachment_caption_keys_of(viewmodel_index) {
                let caption = match weapons.0.identity_namespace_of(viewmodel_index) {
                    Some(namespace) => strings.0.text_in(namespace, key),
                    None => strings.0.text(key),
                };
                if let Some(caption) = caption {
                    name.push(' ');
                    name.push_str(caption);
                }
            }
            Some(name)
        }
        None => {
            gaps.raise(GapCause::LocalizedRowMissing {
                key: key.to_owned(),
            });
            None
        }
    }
}

/// jmod's name for a CoD Online or Black Ops Zombies gun that needs one.
pub(crate) fn codol_name(weapons: &assets::WeaponRegistry, id: u32) -> Option<&'static str> {
    let name = weapons.name_of(id);
    match weapons.identity_namespace_of(id)? {
        assets::AssetNamespace::Codol => assets::codol_gun_caption(name),
        game @ assets::AssetNamespace::T5 => {
            assets::extra_weapon_caption(game, name.strip_suffix("_mp").unwrap_or(name))
        }
        _ => None,
    }
}
