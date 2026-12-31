//! One model shown in several ways: a name may end in `%-bone,bone` to leave
//! those bones' geometry out, or in `%+bone,bone` to have only theirs.

use crate::ModelSkel;

/// The model's own name, without what is to be left out.
pub fn variant_of(name: &str) -> &str {
    name.split('%').next().unwrap_or(name)
}

/// `skel` as `name` asks for it.
pub fn variant(skel: &ModelSkel, name: &str) -> ModelSkel {
    let mut out = skel.clone();
    out.name = name.to_owned();
    let Some((only, bones)) = name.split_once('%').and_then(|(_, how)| {
        how.strip_prefix('+')
            .map(|b| (true, b))
            .or_else(|| how.strip_prefix('-').map(|b| (false, b)))
    }) else {
        return out;
    };
    let bones: Vec<&str> = bones.split(',').collect();
    let named = |vertex: u32| {
        let Some(skin) = skel.vert_skin.get(vertex as usize) else {
            return false;
        };
        let most = (0..4).max_by(|a, b| skin.weights[*a].total_cmp(&skin.weights[*b]));
        let bone = usize::from(skin.bones[most.unwrap_or(0)]);
        skel.bone_names
            .get(bone)
            .is_some_and(|b| bones.contains(&b.as_str()))
    };
    for triangle in out.indices.chunks_exact_mut(3) {
        if named(triangle[0]) != only {
            // Drawn as nothing.
            triangle[1] = triangle[0];
            triangle[2] = triangle[0];
        }
    }
    out
}
