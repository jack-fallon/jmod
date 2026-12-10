use assets::{AssetNamespace, PreparedWeapons};
use bevy::prelude::*;
use net::{CgFrameClock, LocalPresentClient, PresentedSnapshot};

use crate::{AliasCommand, PlayAlias, SND_ENT_LOCAL, SoundBank};

#[derive(Default)]
struct LoopAudio {
    owner: Option<(
        frame::WorldGeneration,
        sim::ClientId,
        sim::LifeSequence,
        u32,
    )>,
    active: Option<(AssetNamespace, String, Option<String>)>,
    last_time: i32,
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(Update, present.in_set(net::ClientSet::Effects));
}

fn present(
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    generation: Res<frame::WorldGeneration>,
    clock: Res<CgFrameClock>,
    weapons: Option<Res<PreparedWeapons>>,
    bank: Option<Res<SoundBank>>,
    mut cursor: Local<LoopAudio>,
    mut commands: MessageWriter<AliasCommand>,
) {
    let state = presented.snapshot().and_then(|snapshot| {
        let meta = snapshot.meta.for_client(local.0)?;
        let ps = presented.player(local.0)?;
        (meta.lifecycle == sim::ClientLifecycle::Alive).then_some((
            (*generation, local.0, meta.life_sequence, ps.weapon),
            ps.weaponstate_primary == weapon_iw4::WeaponState::Firing as i32,
        ))
    });
    let now = clock.time();
    let owner = state.map(|(owner, _)| owner);
    let firing = state.is_some_and(|(_, firing)| firing);
    if cursor.active.is_some() && (owner != cursor.owner || !firing || now < cursor.last_time) {
        let (namespace, alias, tail) = cursor.active.take().unwrap();
        commands.write(AliasCommand::Stop {
            namespace,
            alias,
            snd_ent: Some(SND_ENT_LOCAL),
        });
        if owner == cursor.owner
            && now >= cursor.last_time
            && let Some(alias) = tail
        {
            commands.write(AliasCommand::Play(PlayAlias {
                namespace,
                alias,
                fallback: None,
                origin_inches: None,
                snd_ent: Some(SND_ENT_LOCAL),
            }));
        }
    }
    cursor.owner = owner;
    cursor.last_time = now;
    if firing
        && cursor.active.is_none()
        && let (Some((_, _, _, weapon)), Some(weapons), Some(bank)) =
            (owner, weapons.as_deref(), bank.as_deref())
        && let Some(namespace) = weapons.0.namespace_of(weapon)
        && let Some(sounds) = weapons.0.sounds_of(weapon)
        && sounds.fire_player.is_none()
        && let Some(alias) = sounds
            .fire_loop_player
            .as_deref()
            .filter(|name| bank.0.index_in(namespace, name).is_some())
    {
        let alias = alias.to_owned();
        let tail = sounds
            .fire_stop_player
            .clone()
            .filter(|name| bank.0.index_in(namespace, name).is_some());
        commands.write(AliasCommand::Play(PlayAlias {
            namespace,
            alias: alias.clone(),
            fallback: None,
            origin_inches: None,
            snd_ent: Some(SND_ENT_LOCAL),
        }));
        cursor.active = Some((namespace, alias, tail));
    }
}
