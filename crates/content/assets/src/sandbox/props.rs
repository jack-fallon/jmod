use asset_world::{MapXModelSceneAsset, MapXModelSceneCatalog};

/// A model the spawn menu offers, with the box it collides as in its own
/// space. `collision` is `None` for things players walk through (bushes).
#[derive(Clone, Debug, PartialEq)]
pub struct PropDef {
    pub name: String,
    pub collision: Option<([f32; 3], [f32; 3])>,
    /// Boxes stacked up the model, each fitted to its vertices at that
    /// height, when they hug it closer than `collision` (a snowman, not the
    /// box round its wide base). Empty: `collision` alone.
    pub parts: Vec<([f32; 3], [f32; 3])>,
    /// The collision model's handle in the sandbox clip map, once built.
    pub cmodel: Option<u32>,
    /// Local bounds of the whole model; placement stands it on its base.
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
}

/// Sizes the physics gun can give a prop; each prop model gets a collision
/// box per size, in this order (`sim::SANDBOX_PROP_SCALES` must match).
pub const PROP_SCALES: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0];

/// Models that are characters, view models, weapons or effect pieces rather
/// than things to put in the world.
const NOT_PROPS: &[&str] = &[
    // Blocks drawn as models on another game's map.
    "sandbox_block_",
    "mp_body_",
    "body_",
    "head_",
    "viewhands_",
    "viewmodel_",
    "weapon_",
    "worldmodel_",
    "projectile_",
    "prop_flag_",
    "fx_",
    "prop_suitcase_bomb",
    "com_bomb_objective",
    "mil_tntbomb_mp",
];

/// Tall thin things collide as a trunk, not as the box around their crown.
const TRUNKS: &[&str] = &["tree", "pine", "powerpole", "streetlight", "com_powerline"];

const TRUNK_HALF: f32 = 10.0;

/// Low plants players brush through.
const WALK_THROUGH: &[&str] = &[
    "foliage_bush",
    "foliage_shrub",
    "foliage_hedge",
    "grass",
    "jeepride_",
    // Thin decorations: never worth snagging a player or a shot on.
    "candy_cane",
    "christmas_light",
    "icicle",
    "wreath",
];

/// Midpoint and half-size of the box around `positions`, as XModel bounds are
/// stored. `None` for a model with no finite vertex.
fn vertex_bounds(positions: &[[f32; 3]]) -> Option<([f32; 3], [f32; 3])> {
    let mut finite = positions.iter().filter(|p| p.iter().all(|v| v.is_finite()));
    let first = *finite.next()?;
    let (min, max) = finite.fold((first, first), |(min, max), p| {
        (
            [0, 1, 2].map(|a| min[a].min(p[a])),
            [0, 1, 2].map(|a| max[a].max(p[a])),
        )
    });
    Some((
        [0, 1, 2].map(|a| (min[a] + max[a]) * 0.5),
        [0, 1, 2].map(|a| (max[a] - min[a]) * 0.5),
    ))
}

/// Height bands a prop's collision is cut into.
const COLLISION_BANDS: usize = 4;

/// `COLLISION_BANDS` boxes up the model, each round the vertices in its band
/// of height (and the band's edges), kept only when together they fill
/// clearly less than the whole box. A model whose vertices don't match its
/// stored bounds keeps the one box.
fn fitted_parts(positions: &[[f32; 3]], mins: [f32; 3], maxs: [f32; 3]) -> Vec<([f32; 3], [f32; 3])> {
    let size = [0, 1, 2].map(|a| maxs[a] - mins[a]);
    if positions.len() < 8 || size[2] < 24.0 {
        return Vec::new();
    }
    let Some((mid, half)) = vertex_bounds(positions) else { return Vec::new() };
    let fits = (0..3).all(|a| {
        let slack = size[a] * 0.2 + 2.0;
        (mid[a] - half[a] - mins[a]).abs() <= slack && (mid[a] + half[a] - maxs[a]).abs() <= slack
    });
    if !fits {
        return Vec::new();
    }
    let band = size[2] / COLLISION_BANDS as f32;
    let mut parts = Vec::with_capacity(COLLISION_BANDS);
    for i in 0..COLLISION_BANDS {
        let (z0, z1) = (mins[2] + band * i as f32, mins[2] + band * (i + 1) as f32);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for p in positions.iter().filter(|p| p.iter().all(|v| v.is_finite())) {
            // A little overlap, so a face crossing the edge is in both.
            if p[2] >= z0 - band * 0.25 && p[2] <= z1 + band * 0.25 {
                for a in 0..2 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
        }
        if lo[0] > hi[0] {
            continue;
        }
        let lo = [lo[0].max(mins[0]), lo[1].max(mins[1]), z0];
        let hi = [hi[0].min(maxs[0]).max(lo[0] + 1.0), hi[1].min(maxs[1]).max(lo[1] + 1.0), z1];
        parts.push((lo, hi));
    }
    let volume = |(lo, hi): &([f32; 3], [f32; 3])| (0..3).map(|a| hi[a] - lo[a]).product::<f32>();
    let whole = volume(&(mins, maxs));
    if parts.len() < 2 || parts.iter().map(volume).sum::<f32>() > whole * 0.8 {
        return Vec::new();
    }
    parts
}

/// Whether a model by its name may be a Sandbox prop (not a body, a
/// weapon, an effect or an objective).
pub(crate) fn is_prop_name(name: &str) -> bool {
    !name.starts_with(',') && !NOT_PROPS.iter().any(|prefix| name.starts_with(prefix))
}

pub fn catalog(models: &MapXModelSceneCatalog) -> Vec<PropDef> {
    let mut out = Vec::new();
    for (key, asset) in models.iter() {
        let name = key.0.as_str();
        if name.starts_with(',') || NOT_PROPS.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        let skel = match asset {
            MapXModelSceneAsset::Iw4(skel)
            | MapXModelSceneAsset::Iw5(skel)
            | MapXModelSceneAsset::T5(skel) => skel,
            MapXModelSceneAsset::Unavailable { .. } => continue,
        };
        // MW3 and Black Ops models are captured without the XModel's stored
        // bounds, so an MW3 or BO host would offer no props at all; measure
        // theirs from the model's own vertices instead.
        let Some((mid, half)) = skel.bounds.or_else(|| vertex_bounds(&skel.positions)) else {
            continue;
        };
        if !mid.iter().chain(&half).all(|v| v.is_finite()) || half.iter().all(|h| *h < 0.5) {
            continue;
        }
        let half = half.map(|h| h.abs().max(0.5));
        let mins = [0, 1, 2].map(|axis| mid[axis] - half[axis]);
        let maxs = [0, 1, 2].map(|axis| mid[axis] + half[axis]);
        let collision = if WALK_THROUGH.iter().any(|part| name.contains(part)) {
            None
        } else if TRUNKS.iter().any(|part| name.contains(part)) {
            Some((
                [-TRUNK_HALF, -TRUNK_HALF, mins[2]],
                [TRUNK_HALF, TRUNK_HALF, maxs[2]],
            ))
        } else {
            Some((mins, maxs))
        };
        let parts = match collision {
            Some((lo, hi)) if lo == mins && hi == maxs => fitted_parts(&skel.positions, mins, maxs),
            _ => Vec::new(),
        };
        out.push(PropDef {
            name: name.to_owned(),
            collision,
            parts,
            cmodel: None,
            mins,
            maxs,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
