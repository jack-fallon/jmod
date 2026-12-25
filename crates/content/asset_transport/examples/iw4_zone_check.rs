//! Streams MW2 (IW4) zones through `fastfile_iw4`'s loader, every asset in
//! order, and reports how many load. A regression check for loader changes.
//!
//! `cargo run --release -p asset_transport --example iw4_zone_check -- <zone.ff>... [--dump <dir>]`

use asset_transport::zone::{ZoneMemory, parse_zone_image};
use fastfile_iw4::{load_asset_at, open_asset_table, parse_zone_header};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--dump <dir>` also writes each decoded zone image there, for inspection.
    let dump = args.iter().position(|a| a == "--dump").map(|i| {
        let dir = args.remove(i + 1);
        args.remove(i);
        std::path::PathBuf::from(dir)
    });
    let mut failed = 0;
    for path in args {
        let bytes = std::fs::read(&path).unwrap();
        let image = match parse_zone_image(&bytes) {
            Ok(image) => image,
            Err(e) => {
                println!("{path}: not an IW4 zone image: {e:?}");
                failed += 1;
                continue;
            }
        };
        if let Some(dir) = &dump {
            let name = std::path::Path::new(&path)
                .file_stem()
                .unwrap()
                .to_string_lossy();
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.mw2zone")), &image.bytes).unwrap();
        }
        let header = parse_zone_header(&image.bytes).unwrap();
        let mut memory = ZoneMemory::for_header(&header);
        let mut s = memory.stream(&image.bytes).unwrap();
        let mut sink = NameSink::default();
    let table = open_asset_table(&mut s).unwrap();
        sink.strings = table.strings;
        let mut loaded = 0;
        let mut error = None;
        for i in 0..table.count() {
            let ty = match table.kind(&s, i) {
                Ok(ty) => ty,
                Err(e) => {
                    error = Some(format!("#{i}: {e:?}"));
                    break;
                }
            };
            if ty == fastfile_iw4::AssetType::Weapon && std::env::var_os("WEAP_DUMP").is_some() {
                println!("SND {i} {ty:?} {:#x}", s.cursor());
            }
            if let Err(e) = fastfile_iw4::load_asset_at_observed(&mut s, ty, table.slot(i).unwrap(), &mut sink).map(|_| ()) {
                error = Some(format!("#{i} {ty:?}: {e:?}"));
                break;
            }
            if ty == fastfile_iw4::AssetType::TechniqueSet
                && std::env::var_os("TECH_DUMP").is_some()
            {
                dump_techset(&s);
            }
            if ty == fastfile_iw4::AssetType::Weapon && std::env::var_os("WEAP_GEOM").is_some() {
                dump_geometry(&s);
            }
            if ty == fastfile_iw4::AssetType::Weapon && std::env::var_os("WEAP_PTRS").is_some() {
                if let Some(g) = s.weapon() && let (Some(n), Some(w)) = (g.name, g.weap_def) {
                    let name = s.cstr(n).unwrap_or("").to_owned();
                    let q = fastfile_iw4::Ptr { block: n.block, offset: n.offset - 116 };
                    dump_record_ptrs(&s, &sink, &format!("{name} C"), q, 116);
                    dump_record_ptrs(&s, &sink, &format!("{name} W"), w, 1668);
                    for (set, arr) in [g.sz_xanims, g.sz_xanims_right, g.sz_xanims_left].into_iter().enumerate() {
                        let Some(arr) = arr else { continue };
                        for k in 0..37 {
                            if let Ok(fastfile_iw4::ZonePtr::Offset(q)) = s.ptr_at(arr, 4 * k)
                                && let Ok(t) = s.cstr(s.resolve_alias(q))
                                && !t.is_empty()
                            {
                                println!("WA {name} {set} {k} {t}");
                            }
                        }
                    }
                }
            }
            if ty == fastfile_iw4::AssetType::Weapon
                && std::env::var_os("WEAP_CAMO").is_some()
                && let Some(g) = s.weapon()
            {
                let text = |p: Option<fastfile_iw4::Ptr>| p.and_then(|p| s.cstr(p).ok()).unwrap_or("-");
                println!(
                    "CAMO {} view={} world={}",
                    text(g.name),
                    g.gun_xmodel_names.map(text).join(","),
                    g.world_model_names.map(text).join(",")
                );
            }
            loaded += 1;
        }
        let end = if s.cursor() == image.bytes.len() {
            "stream fully read"
        } else {
            "stream NOT at end"
        };
        println!(
            "{path}: {loaded} of {} assets, {end}{}",
            table.count(),
            match error {
                Some(e) => format!(", {e}"),
                None => String::new(),
            }
        );
        if loaded != table.count() || s.cursor() != image.bytes.len() {
            failed += 1;
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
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
            .unwrap_or_else(|| "?".into());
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
    strings: fastfile_iw4::ScriptStrings,
}

#[path = "../../../formats/fastfile_codol/examples/common/bone_dump.rs"]
mod bone_dump;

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
        bone_dump::xanim(s, &self.strings, &g);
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
        if ty == fastfile_iw4::AssetType::XModel {
            bone_dump::xmodel(s, &self.strings);
        }
        let body = match s.ptr_at(slot, 0) {
            Ok(ZonePtr::Offset(q)) => Some(s.resolve_alias(q)),
            _ => None,
        };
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
