//! Lists the weapon attachments (CoD Online's asset type 43) of a CoD
//! Online zone: each name and its overrides (record field, kind, value).
//!
//! `codol_attach_dump <zone.ff> [string table name part]`: with a name
//! part, also prints the string tables whose names contain it.

use fastfile_iw4::{
    AssetLinkSink, AssetSink, AssetType, CodolAttachment, Ptr, Result, ScriptStrings, ZoneStream,
    load_asset_at_observed, load_zone,
};

#[derive(Default)]
struct Dump {
    tables: Option<String>,
    attachments: Vec<(String, Vec<(u32, u32, String)>)>,
}

impl AssetLinkSink for Dump {
    fn loaded(&mut self, _: &ZoneStream<'_>, _: AssetType, _: Ptr, _: Option<Ptr>) -> Result<()> {
        Ok(())
    }

    fn alias(&mut self, _: AssetType, _: Ptr, _: Ptr) -> Result<()> {
        Ok(())
    }

    fn capture_string_table(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let text = |p: Ptr, field: usize| match s.ptr_at(p, field) {
            Ok(fastfile_iw4::ZonePtr::Offset(q)) => {
                s.cstr(s.resolve_alias(q)).unwrap_or("").to_owned()
            }
            _ => String::new(),
        };
        let name = text(header, 0);
        if !self
            .tables
            .as_ref()
            .is_some_and(|f| name.contains(f.as_str()))
        {
            return Ok(());
        }
        let columns = s.i32_at(header, 4)?.max(0) as usize;
        let rows = s.i32_at(header, 8)?.max(0) as usize;
        let cells = match s.ptr_at(header, 12)? {
            fastfile_iw4::ZonePtr::Offset(q) => s.resolve_alias(q),
            _ => return Ok(()),
        };
        println!("table {name} ({rows} x {columns})");
        for r in 0..rows {
            let row: Vec<String> = (0..columns)
                .map(|c| text(cells.at((r * columns + c) * 8), 0))
                .collect();
            println!("  {}", row.join(","));
        }
        Ok(())
    }
}

impl AssetSink for Dump {
    fn set_script_strings(&mut self, _: ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut ZoneStream<'_>,
        _: usize,
        ty: AssetType,
        slot: Ptr,
    ) -> Result<()> {
        load_asset_at_observed(s, ty, slot, self).map(|_| ())
    }

    fn codol_attachment(&mut self, attachment: &CodolAttachment<'_, '_>) {
        let overrides = attachment
            .overrides()
            .map(|o| (o.field, o.kind, o.value.to_owned()))
            .collect();
        self.attachments
            .push((attachment.name().to_owned(), overrides));
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: codol_attach_dump <zone.ff>");
    let image = asset_transport::open_zone(&path).expect("open zone");
    let header = image.header().expect("zone header");
    let mut memory = asset_transport::ZoneMemory::for_header(&header);
    let mut stream = memory.stream(&image.bytes).expect("zone stream");
    let mut dump = Dump {
        tables: std::env::args().nth(2),
        ..Dump::default()
    };
    if let Err(e) = load_zone(&mut stream, &mut dump) {
        eprintln!("walk stopped: {e}");
    }
    for (name, overrides) in &dump.attachments {
        println!("{name} ({})", overrides.len());
        for (field, kind, value) in overrides {
            println!("  {field:#06x} {kind} {value:?}");
        }
    }
}
