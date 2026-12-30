use bevy::prelude::*;
use frame::{LifeFrontPublished, PresentedPublished, ViewSubject};
use net::{ClientSet, LocalPresentClient, PresentedSnapshot};

pub fn publish_view_subject(
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut subject: ResMut<ViewSubject>,
) {
    let ps = presented.player(local.0);
    // Out of lives: the seat is a living player's, and as live as one's own.
    let watched = presented
        .snapshot()
        .and_then(|snap| snap.meta.for_client(local.0))
        .filter(|m| m.killcam_hud.is_none() && m.lifecycle == sim::ClientLifecycle::Dead)
        .and_then(|m| m.spectating);
    *subject = match ps {
        None => ViewSubject::None,
        Some(p) if watched.is_some() || !p.is_live_frame() => ViewSubject::Seat {
            viewer: local.0.0,
            focus: watched
                .map(|id| id.0)
                .or_else(|| u32::try_from(p.kill_cam_client_num).ok()),
            spectating: watched.is_some(),
        },
        Some(_) => ViewSubject::Own { client: local.0.0 },
    };
}

pub fn register_view_subject(app: &mut App) {
    app.init_resource::<ViewSubject>()
        .add_systems(Update, publish_view_subject.in_set(PresentedPublished))
        .configure_sets(
            Update,
            LifeFrontPublished
                .in_set(ClientSet::Present)
                .after(publish_view_subject),
        );
}
