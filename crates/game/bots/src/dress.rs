//! Game Setup's "Bot Models: Custom": each bot wears a random outfit from
//! the Appearance catalog that suits its side, and a new one after it
//! changes team.

use std::collections::HashMap;

use bevy::prelude::*;
use net::{AuthorityWorld, ClientActionInbox};
use sim::{ClientAction, ClientId, Tick};

use crate::roster::BotRoster;

/// Per bot: the side it was dressed for, the outfit sent and when.
#[derive(Default)]
pub(crate) struct Dressed {
    worn: HashMap<ClientId, (i32, bool, u32, f32)>,
    rng: u64,
    last_check: f32,
    /// The pool the bots were dressed from: a new one dresses them again.
    pool: u32,
}

impl Dressed {
    fn next(&mut self) -> u64 {
        if self.rng == 0 {
            self.rng = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x2545_f491_4f6c_dd1d, |d| d.as_nanos() as u64)
                | 1;
        }
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

pub(crate) fn dress_bots(
    roster: Res<BotRoster>,
    world: Option<Res<AuthorityWorld>>,
    mut actions: ResMut<ClientActionInbox>,
    mut request_ids: ResMut<net::ActionRequestIds>,
    time: Res<Time>,
    bodies: Option<Res<assets::PreparedBodies>>,
    mut dressed: Local<Dressed>,
) {
    if !sim::rules::bot_custom_models() {
        dressed.worn.clear();
        return;
    }
    // Twice a second is plenty to follow team changes.
    let now = time.elapsed_secs();
    if now - dressed.last_check < 0.5 {
        return;
    }
    dressed.last_check = now;
    let pool = outfits::bot_pool();
    if dressed.pool != pool {
        dressed.pool = pool;
        dressed.worn.clear();
    }
    let Some(world) = world else {
        return;
    };
    // Only outfits whose models this map loaded: any other is drawn as
    // MW2's default soldier (`KitKey::kit`), which is what Custom looked
    // like before the loader borrowed outfits for bots.
    let Some(bodies) = bodies else {
        return;
    };
    let snapshot = world.0.snapshot(Tick(0));
    let team_mode = snapshot.meta.kind.is_team();
    let catalog = assets::outfit_catalog::catalog();
    dressed.worn.retain(|id, _| roster.bots.iter().any(|bot| bot.id == *id));
    for bot in &roster.bots {
        if !bot.joined || bot.brain.is_none() {
            continue;
        }
        let Some(meta) = snapshot.meta.for_client(bot.id) else {
            continue;
        };
        let team = meta.client_state_team;
        let axis = match team {
            1 => true,
            2 => false,
            _ if team_mode => continue,
            _ => meta.ffa_team == Some(1),
        };
        // The next match starts with nobody dressed and the same bot ids, so
        // an outfit only counts while the match still has it.
        if dressed
            .worn
            .get(&bot.id)
            .is_some_and(|&(worn_team, worn_mode, outfit, sent)| {
                worn_team == team
                    && worn_mode == team_mode
                    && (now - sent < 3.0 || snapshot.meta.appearances.contains(&(bot.id, outfit)))
            })
        {
            continue;
        }
        let choices: Vec<u32> = catalog
            .outfits
            .iter()
            .map(|outfit| outfit.id)
            .filter(|id| outfits::bot_permits(*id, team_mode, axis))
            .filter(|id| outfits::bot_pool_permits_side(*id, team_mode, axis))
            .filter(|id| {
                outfits::record_by_id(*id)
                    .is_some_and(|record| bodies.0.chosen_kit(axis, record.model, None).is_some())
            })
            .collect();
        if choices.is_empty() {
            continue;
        }
        let outfit = choices[(dressed.next() % choices.len() as u64) as usize];
        let request_id = request_ids.allocate();
        if let Err(error) = actions.push(bot.id, ClientAction::SetAppearance { request_id, outfit }) {
            diag::warn!(Sim, "bots: outfit for client {} not sent — {error}", bot.id.0);
            continue;
        }
        dressed.worn.insert(bot.id, (team, team_mode, outfit, now));
        diag::info!(
            Sim,
            "bots: client {} wears {}",
            bot.id.0,
            outfits::record_by_id(outfit).map_or_else(|| outfit.to_string(), outfits::Record::key)
        );
    }
}
