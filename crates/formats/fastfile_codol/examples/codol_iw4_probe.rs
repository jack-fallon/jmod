//! Streams a decoded CoD Online zone image (`.zone` from `codol_zone --out`)
//! through jmod's MW2 (IW4) loader, one asset at a time, and checks against
//! CoD Online's asset directory that each asset ends exactly where the next
//! one starts. Stops at the first asset whose MW2 layout does not fit.
//!
//! `cargo run -p fastfile_codol --example codol_iw4_probe -- [--game <dir>] <x.zone | x.ff>`
//!
//! With `--game` (the install, for its key) a `.ff` is decoded first.
//!
//! The stream runs in its CoD Online mode (`ZoneStream::set_codol`).

use std::sync::Mutex;

use fastfile_codol::{AssetType as CodolType, parse_image};

/// The last allocations, printed when an asset fails.
static TRACE: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());
/// Every allocation start, per block, and back references that hit none.
static STARTS: Mutex<Vec<std::collections::BTreeSet<usize>>> = Mutex::new(Vec::new());
static ASSET: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MISSES: Mutex<Vec<(usize, usize, usize, i64)>> = Mutex::new(Vec::new());
static LAST: Mutex<(usize, usize)> = Mutex::new((usize::MAX, 0));
static IMAGES: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());
static ALLOCS_SHOWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DHIST: Mutex<std::collections::BTreeMap<(usize, i64), usize>> =
    Mutex::new(std::collections::BTreeMap::new());
static HITS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// Per asset: back references landing 4, 8, 12, 16 bytes past an allocation start.
static DRIFT: Mutex<Vec<[usize; 4]>> = Mutex::new(Vec::new());

fn offset_seen(block: usize, offset: usize) {
    let starts = STARTS.lock().unwrap();
    let Some(set) = starts.get(block) else { return };
    let asset = ASSET.load(std::sync::atomic::Ordering::Relaxed);
    let mut hits = HITS.lock().unwrap();
    if hits.len() <= asset {
        hits.resize(asset + 1, 0);
    }
    if set.contains(&offset) {
        hits[asset] += 1;
        return;
    }
    let before = set.range(..offset).next_back().copied().unwrap_or(0);
    let after = set.range(offset..).next().copied().unwrap_or(usize::MAX);
    if block == 3 {
        let mut h = DHIST.lock().unwrap();
        for &start in set.range(offset.saturating_sub(8192)..offset + 8192) {
            let d = offset as i64 - start as i64;
            *h.entry((asset, d)).or_insert(0usize) += 1;
        }
        drop(h);
        let mut d = DRIFT.lock().unwrap();
        if d.len() <= asset {
            d.resize(asset + 1, [0; 4]);
        }
        for (k, by) in [4usize, 8, 12, 16].iter().enumerate() {
            if offset >= *by && set.contains(&(offset - by)) {
                d[asset][k] += 1;
            }
        }
    }
    let near = if after - offset < offset - before {
        after as i64 - offset as i64
    } else {
        before as i64 - offset as i64
    };
    MISSES.lock().unwrap().push((asset, block, offset, near));
}

/// The first allocation of the asset being loaded: (block, offset).
static FIRST: Mutex<Option<(usize, usize)>> = Mutex::new(None);

static INSERTS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn trace(block: usize, cursor: usize, size: usize, pos: usize) {
    if size == usize::MAX {
        INSERTS.lock().unwrap().push(pos);
        return;
    }
    if std::env::var("PROBE_ALLOCS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        == Some(ASSET.load(std::sync::atomic::Ordering::Relaxed))
    {
        let n = ALLOCS_SHOWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let window = std::env::var("PROBE_WIN")
            .ok()
            .and_then(|v| usize::from_str_radix(v.trim_start_matches("0x"), 16).ok());
        let show = match window {
            Some(w) => block == 3 && pos + 0x3000 >= w && pos <= w + 0x800,
            None => n < 40,
        };
        if show {
            println!("  alloc #{n}: block {block} +{pos:#x} size {size:#x} (stream {cursor:#x})");
        }
    }
    {
        let mut last = LAST.lock().unwrap();
        if block == 0 && size == 0x10 && last.0 == 0x24 {
            IMAGES.lock().unwrap().push((
                ASSET.load(std::sync::atomic::Ordering::Relaxed),
                last.1,
                cursor,
            ));
        }
        *last = (if block == 0 { size } else { usize::MAX }, cursor);
    }
    {
        let mut starts = STARTS.lock().unwrap();
        if starts.len() <= block {
            starts.resize(block + 1, Default::default());
        }
        starts[block].insert(pos);
    }
    let mut first = FIRST.lock().unwrap();
    if first.is_none() {
        *first = Some((block, pos));
    }
    drop(first);
    let mut t = TRACE.lock().unwrap();
    if t.len() >= 24 {
        t.remove(0);
    }
    t.push((block, cursor, size));
}

fn print_trace(start: usize) {
    for (block, cursor, size) in TRACE.lock().unwrap().iter() {
        println!(
            "    alloc block {block} at body+{:#x} size {size:#x}",
            cursor.wrapping_sub(start)
        );
    }
}
use fastfile_iw4::{
    AssetType, Iw4WireFormat, MAX_XFILE_COUNT, ZoneError, ZoneStream, load_asset_at,
    open_asset_table, parse_zone_header,
};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let game = args.iter().position(|a| a == "--game").map(|i| {
        let dir = args.remove(i + 1);
        args.remove(i);
        dir
    });
    let path = args
        .first()
        .expect("usage: codol_iw4_probe [--game <dir>] <x.zone | x.ff>");
    let mut codol = std::fs::read(path).unwrap();
    if let Some(game) = &game {
        let exe =
            std::fs::read(std::path::Path::new(game).join("codoMP_client_shipRetail.exe")).unwrap();
        let key = fastfile_codol::ZoneKey::find_in_exe(&exe).expect("zone key");
        codol = fastfile_codol::decode_zone(&codol, &key, Default::default()).unwrap();
    }
    let parsed = parse_image(&codol).unwrap();
    let count = parsed.assets.len();

    let image = codol.clone();
    let shift = 0usize;
    let header = parse_zone_header(&image).unwrap();
    let mut blocks: [Vec<u8>; MAX_XFILE_COUNT] =
        std::array::from_fn(|i| vec![0u8; header.block_size[i] as usize]);
    let mut insert_map = vec![0u8; ZoneStream::insert_map_len(&header)];
    let [b0, b1, b2, b3, b4, b5, b6, b7] = &mut blocks;
    let mut s = ZoneStream::new_with_format(
        &image,
        [b0, b1, b2, b3, b4, b5, b6, b7].map(|b| b.as_mut_slice()),
        &mut insert_map,
        Iw4WireFormat::X86,
    )
    .unwrap_or_else(|e| panic!("stream: {e:?}"));
    s.set_codol(true);
    s.set_alloc_trace(Some(trace));
    if std::env::var_os("PROBE_OFFSETS").is_some() {
        s.set_offset_trace(Some(offset_seen));
    }
    let mut sink = NameSink::default();
    let table = open_asset_table(&mut s).unwrap_or_else(|e| panic!("asset table: {e:?}"));
    sink.strings = table.strings;
    println!(
        "{path}: {count} assets, {} script strings",
        table.strings.count()
    );
    let mut done = 0usize;
    for (i, a) in parsed.assets.iter().enumerate() {
        let start = a.offset - shift;
        let end = start + a.body.len();
        let codol_name = CodolType::from_u32(a.type_id).map_or("?", CodolType::name);
        let label = format!(
            "#{i} {codol_name} ({} bytes{})",
            a.body.len(),
            match a.name() {
                Some(n) => format!(", {n}"),
                None => String::new(),
            }
        );
        if s.cursor() != start {
            println!(
                "{label}: stream at {:#x}, body starts {start:#x}",
                s.cursor()
            );
            break;
        }
        *FIRST.lock().unwrap() = None;
        ASSET.store(i, std::sync::atomic::Ordering::Relaxed);
        let result: Result<(), ZoneError> = match AssetType::from_u32(a.type_id) {
            Some(ty) => {
                if (matches!(ty, AssetType::Sound | AssetType::LoadedSound)
                    && std::env::var_os("SND_DUMP").is_some())
                    || (ty == AssetType::Weapon && std::env::var_os("WEAP_DUMP").is_some())
                {
                    println!("SND {i} {ty:?} {:#x}", s.cursor());
                }
                let r = fastfile_iw4::load_asset_at_observed(&mut s, ty, table.slot(i).unwrap(), &mut sink).map(|_| ());
                if r.is_ok()
                    && ty == AssetType::TechniqueSet
                    && std::env::var_os("TECH_DUMP").is_some()
                {
                    dump_techset(&s);
                }
                if r.is_ok() && ty == AssetType::Weapon && std::env::var_os("WEAP_GEOM").is_some() {
                    dump_geometry(&s);
                }
                if r.is_ok() && ty == AssetType::Weapon && std::env::var_os("WEAP_PTRS").is_some() {
                    if let Some((b, pos)) = *FIRST.lock().unwrap() {
                        let q = fastfile_iw4::Ptr { block: b as u8, offset: pos as u32 };
                        let name = s.cstr(match s.ptr_at(q, 0) { Ok(fastfile_iw4::ZonePtr::Offset(n)) => s.resolve_alias(n), _ => q }).unwrap_or("").to_owned();
                        dump_record_ptrs(&s, &sink, &format!("{name} R"), q, 3068);
                    }
                }
                r
            }
            None => {
                match fastfile_iw4::load_codol_asset_at(&mut s, a.type_id, table.slot(i).unwrap()) {
                    Ok(true) => Ok(()),
                    Ok(false) => {
                        println!("{label}: no loader for CoD Online asset type {}", a.type_id);
                        break;
                    }
                    Err(e) => Err(e),
                }
            }
        };
        if std::env::var_os("PROBE_PTRS").is_some() {
            let first = *FIRST.lock().unwrap();
            let dir = a.ptr;
            let (db, doff) = (
                (dir.wrapping_sub(1) >> 28) as usize,
                (dir.wrapping_sub(1) & 0x0fff_ffff) as usize,
            );
            match first {
                Some((b, pos)) => println!(
                    "{label}: dir ptr {dir:#010x} (block {db} +{doff:#x}); header at block {b} +{pos:#x}; delta {:+}",
                    doff as i64 - pos as i64
                ),
                None => println!("{label}: dir ptr {dir:#010x}; no allocation"),
            }
        }
        match result {
            Ok(()) if s.cursor() == end => done += 1,
            Ok(()) => {
                println!(
                    "{label}: MW2 layout read {} bytes of {} ({:+})",
                    s.cursor() - start,
                    a.body.len(),
                    s.cursor() as i64 - end as i64
                );
                print_trace(start);
                break;
            }
            Err(e) => {
                println!("{label}: error after {} bytes: {e:?}", s.cursor() - start);
                print_trace(start);
                break;
            }
        }
    }
    println!("{done} of {count} assets loaded with MW2 layouts");
    for (b, &size) in header.block_size.iter().enumerate() {
        let used = s.watermark(b as u8);
        let size = size as usize;
        if used != 0 || size != 0 {
            println!(
                "block {b}: used {used:#x} of {size:#x} ({:+})",
                used as i64 - size as i64
            );
        }
    }
    if std::env::var_os("PROBE_IMAGES").is_some() {
        for (asset, h, d) in IMAGES.lock().unwrap().iter() {
            let n = CodolType::from_u32(parsed.assets[*asset].type_id).map_or("?", CodolType::name);
            let len = u32::from_le_bytes(image[d + 12..d + 16].try_into().unwrap());
            let name_end = image[h + 0x24..].iter().position(|&b| b == 0).unwrap();
            let name = String::from_utf8_lossy(&image[h + 0x24..h + 0x24 + name_end]);
            println!(
                "image in #{asset} {n}: {name} map_type {} semantic {} category {} levels {} pixels {len}",
                image[h + 4],
                image[h + 5],
                image[h + 6],
                image[*d]
            );
        }
    }
    if std::env::var("PROBE_DHIST").is_ok() {
        let want: Vec<usize> = std::env::var("PROBE_DHIST")
            .unwrap()
            .split(',')
            .filter_map(|v| v.parse().ok())
            .collect();
        let h = DHIST.lock().unwrap();
        for a in want {
            let mut v: Vec<(i64, usize)> = h
                .iter()
                .filter(|((x, _), _)| *x == a)
                .map(|((_, d), c)| (*d, *c))
                .collect();
            v.sort_by_key(|x| std::cmp::Reverse(x.1));
            println!("dhist #{a}: {:?}", &v[..v.len().min(12)]);
        }
    }
    if std::env::var_os("PROBE_SURF").is_some()
        && let Some(g) = s.gfx_world()
        && let Some(surfs) = g.surfaces
    {
        println!("surfaces at block {} +{:#x}", surfs.block, surfs.offset);
        let inserts: std::collections::BTreeSet<usize> =
            INSERTS.lock().unwrap().iter().copied().collect();
        let mut hit = 0;
        let mut total = 0;
        let mut first_miss = None;
        for i in 0..g.surface_count {
            if let Ok(fastfile_iw4::ZonePtr::Offset(m)) = s.ptr_at(surfs.at(i * 24), 16) {
                total += 1;
                if inserts.contains(&(m.offset as usize)) {
                    hit += 1;
                } else if first_miss.is_none() {
                    let below = inserts
                        .range(..m.offset as usize)
                        .next_back()
                        .copied()
                        .unwrap_or(0);
                    first_miss = Some((i, m.offset, m.offset as i64 - below as i64));
                }
            }
        }
        println!("surface materials on insert slots: {hit}/{total}; first miss {first_miss:x?}");
        for i in 0..4 {
            let w: Vec<String> = (0..8)
                .map(|k| format!("{:08x}", s.u32_at(surfs, i * 24 + k * 4).unwrap()))
                .collect();
            println!("  surf {i}: {}", w.join(" "));
        }
    }
    if std::env::var_os("PROBE_CLIP").is_some()
        && let Some(g) = s.clip_map()
        && let (Some(planes), Some(nodes), Some(sides)) = (g.planes, g.nodes, g.brush_sides)
    {
        println!(
            "planes at block {} +{:#x}, {} planes; nodes at +{:#x}",
            planes.block, planes.offset, g.plane_count, nodes.offset
        );
        for k in [30usize, 33, 103] {
            // Undo the loader's reorder to show the stored words.
            let n: Vec<u32> = (0..5)
                .map(|j| s.u32_at(planes, k * 20 + j * 4).unwrap())
                .collect();
            let w = [n[0], n[1], n[2], n[3], n[4]];
            let f: Vec<String> = w
                .iter()
                .map(|v| {
                    let x = f32::from_bits(*v);
                    if x.abs() > 1e-30 || *v == 0 {
                        format!("{x}")
                    } else {
                        format!("i{v:#x}")
                    }
                })
                .collect();
            println!("  plane {k}: {f:?}");
        }
        let mut mods = std::collections::BTreeMap::new();
        for i in 0..g.node_count {
            if let Ok(fastfile_iw4::ZonePtr::Offset(p)) = s.ptr_at(nodes.at(i * 8), 0) {
                let d = p.offset as i64 - planes.offset as i64;
                *mods.entry((p.block, d.rem_euclid(20))).or_insert(0) += 1;
                if i < 3 {
                    println!(
                        "  node {i} -> block {} +{:#x} (plane {} rem {})",
                        p.block,
                        p.offset,
                        d / 20,
                        d.rem_euclid(20)
                    );
                }
            }
        }
        println!("node plane ptr (block, rem 20): {mods:?}");
        if let Some(brushes) = g.brushes {
            println!(
                "brush sides array at +{:#x} ({} sides), brushes at +{:#x}, leaves at +{:#x}",
                sides.offset,
                g.brush_side_count,
                brushes.offset,
                g.leaves.map_or(0, |l| l.offset)
            );
            let w: Vec<String> = (0..12)
                .map(|k| format!("{:08x}", s.u32_at(brushes, k * 4).unwrap()))
                .collect();
            println!("  brush 0 words: {}", w.join(" "));
            let mut lo = u32::MAX;
            let mut hi = 0u32;
            for i in 0..g.brush_count {
                if let Ok(fastfile_iw4::ZonePtr::Offset(p)) = s.ptr_at(brushes.at(i * 36), 4) {
                    let n = s.u32_at(brushes.at(i * 36), 0).unwrap() & 0xffff;
                    lo = lo.min(p.offset);
                    hi = hi.max(p.offset + n * 8);
                }
            }
            println!(
                "  brush side ptrs span +{lo:#x}..+{hi:#x}; my array +{:#x}..+{:#x}",
                sides.offset,
                sides.offset as usize + g.brush_side_count * 8
            );
        }
        let mut mods = std::collections::BTreeMap::new();
        for i in 0..g.brush_side_count.min(5000) {
            if let Ok(fastfile_iw4::ZonePtr::Offset(p)) = s.ptr_at(sides.at(i * 8), 0) {
                let d = p.offset as i64 - planes.offset as i64;
                *mods.entry((p.block, d.rem_euclid(20))).or_insert(0) += 1;
            }
        }
        println!("brush side plane ptr (block, rem 20): {mods:?}");
    }
    if std::env::var_os("PROBE_OFFSETS").is_some() {
        let misses = MISSES.lock().unwrap();
        let hits = HITS.lock().unwrap();
        let mut per: std::collections::BTreeMap<usize, Vec<i64>> = Default::default();
        for (asset, block, _offset, near) in misses.iter() {
            if *block == 3 {
                per.entry(*asset).or_default().push(*near);
            }
        }
        for (i, a) in parsed.assets.iter().enumerate() {
            let m = per.get(&i);
            let h = hits.get(i).copied().unwrap_or(0);
            if h == 0 && m.is_none() {
                continue;
            }
            let n = CodolType::from_u32(a.type_id).map_or("?", CodolType::name);
            let mut near: Vec<i64> = m.cloned().unwrap_or_else(Vec::new);
            near.sort();
            let mut counts: Vec<(i64, usize)> = Vec::new();
            for d in near {
                match counts.last_mut() {
                    Some((v, c)) if *v == d => *c += 1,
                    _ => counts.push((d, 1)),
                }
            }
            counts.sort_by_key(|c| std::cmp::Reverse(c.1));
            let d = DRIFT.lock().unwrap().get(i).copied().unwrap_or([0; 4]);
            println!(
                "offsets #{i} {n} {}: {h} hit, +4/+8/+12/+16 {d:?}",
                a.name().unwrap_or("")
            );
        }
    }
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for a in &parsed.assets[..done] {
        let n = CodolType::from_u32(a.type_id).map_or("?", CodolType::name);
        match kinds.iter_mut().find(|k| k.0 == n) {
            Some(k) => k.1 += 1,
            None => kinds.push((n, 1)),
        }
    }
    println!("  ok: {kinds:?}");
}

/// `TECH_DUMP=1`: one line per technique argument of the set just loaded:
/// set, technique slot, pass, type, destination register, code constant.
fn dump_techset(s: &fastfile_iw4::ZoneStream<'_>) {
    let (Some(set), Some(graph)) = (s.latest_technique_set(), s.latest_technique_graph()) else {
        return;
    };
    let Some(name) = set.name.and_then(|p| s.cstr(p).ok()) else {
        return;
    };
    for row in &graph.rows[..graph.row_count as usize] {
        let start = row.argument_start as usize;
        for arg in graph
            .arguments
            .iter()
            .skip(start)
            .take(row.argument_count as usize)
        {
            let r = arg.raw;
            let ty = u16::from_le_bytes([r[0], r[1]]);
            let dest = u16::from_le_bytes([r[2], r[3]]);
            let code = u16::from_le_bytes([r[4], r[5]]);
            println!(
                "TECH {name} {} {} {ty} {dest} {code} {} {}",
                row.tech_slot, row.pass_index, r[6], r[7]
            );
        }
    }
}

/// `WEAP_PTRS=1`: every pointer word of a loaded record, with the string or
/// asset name it reaches.
fn dump_record_ptrs(s: &fastfile_iw4::ZoneStream<'_>, sink: &NameSink, tag: &str, p: fastfile_iw4::Ptr, len: usize) {
    use fastfile_iw4::{AssetLinkSink, ZonePtr};
    let text = |q: fastfile_iw4::Ptr| {
        s.cstr(q)
            .ok()
            .filter(|t| !t.is_empty() && t.bytes().all(|b| (0x20..0x7f).contains(&b)))
            .map(str::to_owned)
    };
    for off in (0..len).step_by(4) {
        let Ok(ZonePtr::Offset(q)) = s.ptr_at(p, off) else {
            continue;
        };
        let name = sink
            .xmodel_name_ptr(p.at(off))
            .and_then(|n| s.cstr(n).ok())
            .map(|t| format!("XModel:{t}"))
            .or_else(|| sink.find(s, p.at(off)));
        let q = s.resolve_alias(q);
        let name = name.or_else(|| text(q))
            .or_else(|| match s.ptr_at(q, 0) {
                Ok(ZonePtr::Offset(n)) => text(s.resolve_alias(n)).map(|t| format!("@{t}")),
                _ => None,
            })
            .unwrap_or_else(|| format!("? {:?} {:02x?}", q, s.cstr_bytes(q).map(|b| &b[..b.len().min(12)]).unwrap_or(&[])));
        println!("WP {tag} {off:#x} {name}");
    }
}

/// Records the name of every asset a record points at, as it loads:
/// references to shared assets go through scratch memory that later assets
/// reuse, so names cannot be read back afterwards.
#[derive(Default)]
struct NameSink {
    names: std::collections::HashMap<(u8, u32), String>,
    models: std::collections::HashMap<(u8, u32), fastfile_iw4::Ptr>,
    /// The zone's script strings, for `BONE_DUMP`.
    strings: fastfile_iw4::ScriptStrings,
}

/// `BONE_DUMP=<text>`: the bone names of every XModel and XAnim whose name
/// contains the text.
fn bone_dump_wanted(name: &str) -> bool {
    std::env::var("BONE_DUMP").is_ok_and(|want| name.contains(&want))
}

fn print_bones(
    s: &fastfile_iw4::ZoneStream<'_>,
    strings: &fastfile_iw4::ScriptStrings,
    label: &str,
    names: Option<fastfile_iw4::Ptr>,
    count: usize,
) {
    let bones: Vec<String> = (0..count)
        .map(|i| {
            let id = names.and_then(|p| s.u16_at(p, i * 2).ok()).unwrap_or(u16::MAX);
            strings.get(s, id).unwrap_or("?").to_owned()
        })
        .collect();
    println!("BONES {label} ({count}): {}", bones.join(" "));
}

impl NameSink {
    fn key(p: fastfile_iw4::Ptr) -> (u8, u32) {
        (p.block, p.offset)
    }

    fn find(&self, s: &fastfile_iw4::ZoneStream<'_>, p: fastfile_iw4::Ptr) -> Option<String> {
        let mut at = vec![p, s.resolve_alias(p)];
        if let Ok(fastfile_iw4::ZonePtr::Offset(q)) = s.ptr_at(p, 0) {
            at.push(q);
            at.push(s.resolve_alias(q));
        }
        at.into_iter().find_map(|q| self.names.get(&Self::key(q)).cloned())
    }
}

impl fastfile_iw4::AssetLinkSink for NameSink {
    fn capture_xanim(
        &mut self,
        s: &fastfile_iw4::ZoneStream<'_>,
        g: fastfile_iw4::XAnimPartsGeometry,
    ) -> fastfile_iw4::Result<()> {
        if let Some(name) = g.name.and_then(|n| s.cstr(n).ok())
            && bone_dump_wanted(name)
        {
            let label = format!("xanim {name} frames={} counts={:?}", g.numframes, g.bone_count);
            print_bones(s, &self.strings, &label, g.names, usize::from(g.bone_count[9]));
        }
        Ok(())
    }

    fn remember_xmodel_name(
        &mut self,
        slot: fastfile_iw4::Ptr,
        insert_slot: Option<fastfile_iw4::Ptr>,
        name: fastfile_iw4::Ptr,
    ) {
        self.models.insert(Self::key(slot), name);
        if let Some(i) = insert_slot {
            self.models.insert(Self::key(i), name);
        }
    }

    fn xmodel_name_ptr(&self, slot: fastfile_iw4::Ptr) -> Option<fastfile_iw4::Ptr> {
        self.models.get(&Self::key(slot)).copied()
    }

    fn loaded(
        &mut self,
        s: &fastfile_iw4::ZoneStream<'_>,
        ty: fastfile_iw4::AssetType,
        slot: fastfile_iw4::Ptr,
        insert_slot: Option<fastfile_iw4::Ptr>,
    ) -> fastfile_iw4::Result<()> {
        use fastfile_iw4::ZonePtr;
        let body = match s.ptr_at(slot, 0) {
            Ok(ZonePtr::Offset(q)) => Some(s.resolve_alias(q)),
            _ => None,
        };
        if ty == fastfile_iw4::AssetType::XModel
            && let Some(g) = s.xmodel()
            && let Some(name) = g.name.and_then(|n| s.cstr(n).ok())
            && bone_dump_wanted(name)
        {
            let label = format!("xmodel {name} roots={}", g.num_root_bones);
            print_bones(s, &self.strings, &label, g.bone_names, g.num_bones);
        }
        let name = if ty == fastfile_iw4::AssetType::XModel {
            s.xmodel().and_then(|g| g.name).and_then(|n| s.cstr(n).ok().map(str::to_owned))
        } else {
            body.and_then(|b| match s.ptr_at(b, 0) {
                Ok(ZonePtr::Offset(n)) => s.cstr(s.resolve_alias(n)).ok().map(str::to_owned),
                _ => None,
            })
        };
        if let Some(name) = name {
            let name = format!("{ty:?}:{name}");
            for p in [Some(slot), insert_slot, body].into_iter().flatten() {
                self.names.insert(Self::key(p), name.clone());
            }
        }
        Ok(())
    }

    fn alias(
        &mut self,
        _ty: fastfile_iw4::AssetType,
        slot: fastfile_iw4::Ptr,
        target: fastfile_iw4::Ptr,
    ) -> fastfile_iw4::Result<()> {
        let hit = self
            .names
            .get(&Self::key(target))
            .cloned();
        if let Some(name) = hit {
            self.names.insert(Self::key(slot), name);
        }
        Ok(())
    }
}

/// `WEAP_GEOM=1`: the weapon geometry jmod records, with every pointer that
/// reaches readable text shown as that text and the rest as `P`.
fn dump_geometry(s: &fastfile_iw4::ZoneStream<'_>) {
    let Some(g) = s.weapon() else { return };
    let name = g.name.and_then(|n| s.cstr(n).ok()).unwrap_or("?").to_owned();
    let text = format!("{g:?}");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("Ptr { block: ") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 13..];
        let (b, tail) = tail.split_once(", offset: ").unwrap();
        let (o, tail) = tail.split_once(" }").unwrap();
        let p = fastfile_iw4::Ptr { block: b.parse().unwrap(), offset: o.parse().unwrap() };
        match s.cstr(p) {
            Ok(t) if !t.is_empty() && t.bytes().all(|c| (0x20..0x7f).contains(&c)) => {
                out.push_str(&format!("{t:?}"))
            }
            _ => out.push('P'),
        }
        rest = tail;
    }
    out.push_str(rest);
    println!("WG {name} {out}");
    for (set, arr) in [g.sz_xanims, g.sz_xanims_right, g.sz_xanims_left].into_iter().enumerate() {
        let Some(arr) = arr else { continue };
        for k in 0..37 {
            if let Ok(fastfile_iw4::ZonePtr::Offset(q)) = s.ptr_at(arr, 4 * k)
                && let Ok(t) = s.cstr(s.resolve_alias(q))
                && !t.is_empty()
            {
                println!("WGA {name} {set} {k} {t}");
            }
        }
    }
}
