//! The motor of every RC-XD, following its car.

use crate::ambient::{MapAmbient, MapEmitter};
use crate::clip_store::{ClipStore, clip_keys_for_alias};
use crate::pcm::PcmAudio;
use crate::playback::{MissingAliasGaps, SharedPlayAssets, SoundBank};
use bevy::prelude::*;
use net::PresentedSnapshot;
use std::sync::Arc;

pub(crate) const CAR_DRIVER: &str = "mpl_veh_rc_eng_plr";
pub(crate) const CAR: &str = "mpl_veh_rc_eng_npc";

#[derive(Component)]
pub(crate) struct CreatureLoop(u32);

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    mut commands: Commands,
    presented: Res<PresentedSnapshot>,
    local: Option<Res<net::LocalPresentClient>>,
    mut playing: Query<(Entity, &CreatureLoop, &mut MapEmitter, &mut Transform)>,
    bank: Option<Res<SoundBank>>,
    mut clips: Option<ResMut<ClipStore>>,
    mut pcm: ResMut<Assets<PcmAudio>>,
    mut shared: ResMut<SharedPlayAssets>,
    mut gaps: ResMut<MissingAliasGaps>,
) {
    let cars: Vec<_> = presented
        .snapshot()
        .map(|snapshot| {
            let cars = snapshot.meta.creatures.iter();
            cars.filter(|c| c.kind == sim::CreatureKind::RcXd).collect()
        })
        .unwrap_or_default();
    for (entity, held, mut emitter, mut transform) in &mut playing {
        match cars.iter().find(|car| car.id == held.0) {
            Some(car) => {
                emitter.origin_inches = car.origin;
                transform.translation = Vec3::from_array(car.origin);
            }
            None => commands.entity(entity).try_despawn(),
        }
    }
    let (Some(bank), Some(clips)) = (bank, clips.as_mut()) else {
        return;
    };
    for car in cars {
        if playing.iter().any(|(_, held, ..)| held.0 == car.id) {
            continue;
        }
        let mine = local.as_ref().is_some_and(|local| local.0 == car.owner);
        let alias = if mine { CAR_DRIVER } else { CAR };
        let ns = crate::match_set::alias_home(&bank.0, alias);
        let Some(sound) = bank.0.sound_in(ns, alias).and_then(|s| s.aliases.first()) else {
            gaps.record(alias);
            continue;
        };
        let Some(key) = clip_keys_for_alias(&bank.0, ns, alias).into_iter().next() else {
            gaps.record(alias);
            continue;
        };
        clips.request(key.clone());
        let Some(Ok(audio)) = clips.ready(&key) else {
            continue;
        };
        let knots = sound
            .volume_falloff
            .as_ref()
            .map(|curve| shared.intern_curve(&curve.name, &curve.knots))
            .unwrap_or_else(|| Arc::from(Vec::<[f32; 2]>::new()));
        commands.spawn((
            CreatureLoop(car.id),
            MapAmbient,
            MapEmitter {
                origin_inches: car.origin,
                dist_min: sound.dist_min,
                dist_max: sound.dist_max,
                knots,
                base_gain: sound.vol_min.max(0.0),
                pcm: pcm.add(audio),
                live_pan: None,
            },
            Transform::from_translation(Vec3::from_array(car.origin)),
        ));
    }
}
