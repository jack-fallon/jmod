//! CoD Online: puts a look picked during a match on, once
//! [`assets::codol_looks`] has built it.

use std::sync::{Arc, Mutex, mpsc};

use assets::codol_looks::{Change, Tables, Wanted};
use bevy::prelude::*;

/// How long a pick must stand before it is built: stepping through a
/// wardrobe passes over many.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(600);

#[derive(Default)]
pub(crate) struct LookChange {
    /// What is wanted, and since when.
    asked: Option<(Wanted, std::time::Instant)>,
    /// The last one tried in a generation, so a failure is not repeated.
    tried: Option<(u64, Wanted)>,
    building: Option<Mutex<mpsc::Receiver<Result<Change, String>>>>,
}

pub(crate) fn change_looks(
    mut state: Local<LookChange>,
    load: Option<Res<assets::MapLoadProcess>>,
    bodies: Option<ResMut<assets::PreparedBodies>>,
    fpv: Option<ResMut<assets::PreparedFpvMeshes>>,
    weapons: Option<ResMut<assets::PreparedWeapons>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    handles: Option<ResMut<crate::assemble::drawsurf::RuntimeImageHandles>>,
    mut kits: ResMut<render_anim::remote_body::PreparedRemoteKits>,
    mut tess: ResMut<render_scene::TessMaterials>,
    mut images: ResMut<Assets<Image>>,
) {
    if !diag::edition::is_cod_online() {
        return;
    }
    let (Some(mut bodies), Some(mut fpv), Some(mut weapons), Some(xanims), Some(mut handles)) =
        (bodies, fpv, weapons, xanims, handles)
    else {
        return;
    };
    let generation = handles.generation_id.0;
    let built = state.building.as_ref().and_then(|building| {
        match building
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .try_recv()
        {
            Ok(built) => Some(built),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("its worker stopped".into())),
        }
    });
    if let Some(built) = built {
        state.building = None;
        match built {
            // A map loaded meanwhile built its own.
            Ok(change) if change.generation != generation => {}
            Ok(change) => {
                let carry = kits.owner_is(&bodies, &weapons);
                let mut filled = tess.material_images.as_ref().clone();
                let live = handles.make_mut();
                for (place, image) in change.images {
                    if let (Some(slot), Some(shown)) =
                        (filled.get_mut(place), live.material_images.get_mut(place))
                        && slot.is_none()
                    {
                        let handle = images.add((*image).clone());
                        *slot = Some(handle.clone());
                        *shown = Some(handle);
                    }
                }
                tess.material_images = Arc::new(filled);
                bodies.0 = change.bodies;
                fpv.0 = change.fpv;
                // The same guns in the same places: what watches for a new
                // weapon table (Gun Game's order) has nothing to redo.
                weapons.bypass_change_detection().0 = change.weapons;
                if carry {
                    kits.carry_to(&bodies, &weapons);
                }
                diag::info!(World, "look change: {}", change.report);
            }
            Err(error) => diag::warn!(World, "look change: not built — {error}"),
        }
        return;
    }
    if state.building.is_some()
        || tess.material_images.is_empty()
        || load.is_some_and(|load| !load.is_complete())
    {
        return;
    }
    let wanted = Wanted::now();
    if wanted.met_by(&bodies.0) {
        state.asked = None;
        return;
    }
    let now = std::time::Instant::now();
    match &state.asked {
        Some((asked, since)) if *asked == wanted => {
            if now.duration_since(*since) < SETTLE {
                return;
            }
        }
        _ => {
            state.asked = Some((wanted, now));
            return;
        }
    }
    if state.tried.as_ref() == Some(&(generation, wanted.clone())) {
        return;
    }
    let Some(installed) = assets::codol_looks::installed(generation) else {
        return;
    };
    state.tried = Some((generation, wanted.clone()));
    let tables = Tables {
        bodies: Arc::clone(&bodies.0),
        fpv: fpv.0.clone(),
        weapons: Arc::clone(&weapons.0),
        xanims: Arc::clone(&xanims.0),
    };
    let (send, receive) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("codol look".into())
        .spawn(move || {
            let _ = send.send(assets::codol_looks::build(&wanted, &installed, tables));
        });
    match worker {
        Ok(_) => state.building = Some(Mutex::new(receive)),
        Err(error) => diag::warn!(World, "look change: no thread — {error}"),
    }
}
