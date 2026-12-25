//! Loads a CoD Online map the way a match does (map zone plus common_mp),
//! without a window, and reports what came through.
//!
//! `cargo run --release -p assets --example codol_match -- <install> <map>`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [install, map] = args.as_slice() else {
        eprintln!("usage: codol_match <install> <map>");
        std::process::exit(2);
    };
    let root = std::path::Path::new(install);
    // `--mw2 <zone dir>`: the MW2 map of the same name, to compare.
    let (zone, common) = if install == "--mw2-dir" {
        let dir = std::path::Path::new(map).parent().unwrap().to_path_buf();
        (
            Ok(std::path::PathBuf::from(map)),
            Ok(dir.join("common_mp.ff")),
        )
    } else {
        (
            asset_transport::codol::find_zone(root, map).ok_or(format!("no zone {map}")),
            asset_transport::codol::find_zone(root, "common_mp").ok_or("no common_mp".into()),
        )
    };
    let started = std::time::Instant::now();
    let outcome = bevy::tasks::futures_lite::future::block_on(assets::load_prepared_match(
        zone,
        common,
        assets::LoadProgress::default(),
    ));
    let assets::MatchLoadOutcome::Ready(prepared) = outcome else {
        println!("canceled");
        return;
    };
    for line in &prepared.report {
        println!("report: {line}");
    }
    let world = &prepared.world;
    println!("--- {map} in {:.1}s", started.elapsed().as_secs_f32());
    println!(
        "world draw: {}",
        if world.draw.is_some() { "yes" } else { "NO" }
    );
    println!(
        "static models: {} meshes, {} placements",
        world.static_model_meshes.len(),
        world.static_model_instances.len()
    );
    println!(
        "collision: {}",
        if prepared.clip.is_some() { "yes" } else { "NO" }
    );
    println!("spawns: {}", prepared.prepared_map.spawns.len());
    println!("gaps: {:?}", prepared.prepared_map.gaps);
    let mut kinds = std::collections::BTreeMap::<&str, usize>::new();
    for spawn in &prepared.prepared_map.spawns {
        *kinds.entry(&spawn.classname).or_default() += 1;
    }
    println!("spawn kinds: {kinds:?}");
    for spawn in &prepared.prepared_map.spawns {
        if spawn.classname == "mp_dm_spawn" {
            println!("ffa spawn {:?} yaw {}", spawn.origin, spawn.angles[1]);
        }
    }
    for spawn in prepared.prepared_map.spawns.iter().take(3) {
        println!("spawn {} at {:?}", spawn.classname, spawn.origin);
    }
    if let Some(clip) = &prepared.clip {
        let mut contents = std::collections::BTreeMap::new();
        for brush in &clip.brushes {
            *contents.entry(brush.contents).or_insert(0) += 1;
        }
        println!("brush contents: {contents:x?}");
        if let Some(brush) = clip.brushes.first() {
            println!(
                "brush 0 planes: {:?}",
                &brush.planes[..brush.planes.len().min(8)]
            );
        }
        let verts = &clip.mesh.verts;
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in verts {
            for a in 0..3 {
                lo[a] = lo[a].min(v[a]);
                hi[a] = hi[a].max(v[a]);
            }
        }
        println!(
            "mesh: {} verts, bounds {lo:?}..{hi:?}, {} aabb nodes, {} partitions, roots {}",
            verts.len(),
            clip.mesh.aabb_trees.len(),
            clip.mesh.partitions.len(),
            clip.mesh.aabb_roots.len()
        );
        let mut tri_contents = std::collections::BTreeMap::new();
        for c in &clip.mesh.tri_content_flags {
            *tri_contents.entry(*c).or_insert(0) += 1;
        }
        println!("tri contents: {tri_contents:x?}");
        println!(
            "nodes {} leaves {} leafbrushes {} cmodels {}",
            clip.nodes.len(),
            clip.leaves.len(),
            clip.leafbrushes.len(),
            clip.cmodels.len()
        );
        if let Some(c) = clip.cmodels.first() {
            println!("cmodel 0: {c:?}");
        }
        {
            let o = prepared.prepared_map.spawns[0].origin;
            let v = &clip.mesh.verts;
            let t = &clip.mesh.tri_indices;
            let mut under = Vec::new();
            for (i, tri) in t.chunks(3).enumerate() {
                let [a, b, c] = [v[tri[0] as usize], v[tri[1] as usize], v[tri[2] as usize]];
                let s1 = (b[0] - a[0]) * (o[1] - a[1]) - (b[1] - a[1]) * (o[0] - a[0]);
                let s2 = (c[0] - b[0]) * (o[1] - b[1]) - (c[1] - b[1]) * (o[0] - b[0]);
                let s3 = (a[0] - c[0]) * (o[1] - c[1]) - (a[1] - c[1]) * (o[0] - c[0]);
                if (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0) {
                    under.push((i, a[2], b[2], c[2]));
                }
            }
            println!("tris under spawn 0: {:?}", &under[..under.len().min(6)]);
            println!("first aabb nodes: {:?}", &clip.mesh.aabb_trees[..3]);
            println!("first partitions: {:?}", &clip.mesh.partitions[..3]);
            println!("first roots: {:?}", &clip.mesh.aabb_roots[..6]);
            println!("first leaves: {:?}", &clip.leaves[..3]);
            let with: Vec<_> = clip
                .leaves
                .iter()
                .filter(|l| l.coll_aabb_count != 0)
                .collect();
            println!(
                "leaves with mesh roots: {} of {}; sample {:?}",
                with.len(),
                clip.leaves.len(),
                &with[..with.len().min(4)]
            );
            println!(
                "max root index from leaves: {:?} (aabb nodes {})",
                with.iter()
                    .map(|l| l.first_coll_aabb_index as u32 + l.coll_aabb_count as u32)
                    .max(),
                clip.mesh.aabb_trees.len()
            );
            println!("first nodes: {:?}", &clip.nodes[..3]);
            println!(
                "tri count {} partitions' tris max {:?}",
                t.len() / 3,
                clip.mesh
                    .partitions
                    .iter()
                    .map(|p| p.first_tri + p.tri_count as i32)
                    .max()
            );
        }
        for spawn in prepared.prepared_map.spawns.iter().take(3) {
            let o = spawn.origin;
            let hit = clip.sweep_box(
                [o[0], o[1], o[2] + 18.0],
                [o[0], o[1], o[2] - 400.0],
                [-15.0, -15.0, 0.0],
                [15.0, 15.0, 70.0],
                0x2810011,
            );
            println!(
                "down trace from spawn: fraction {} start_solid {}",
                hit.fraction, hit.startsolid
            );
        }
    }
}
