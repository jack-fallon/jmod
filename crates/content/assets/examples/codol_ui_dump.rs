//! Writes the images and Scaleform movies of CoD Online's UI zones to a
//! folder, for working out its menu's look.
//!
//! `codol_ui_dump <out dir> <install main/> <zone.ff>...`: each image as
//! `<name>.png` (read from the install's archives when the zone holds no
//! pixels).

use fastfile_iw4::{
    AssetLinkSink, AssetSink, AssetType, Ptr, Result, ScriptStrings, ZoneStream,
    load_asset_at_observed, load_zone,
};

struct Dump {
    out: std::path::PathBuf,
    main: std::path::PathBuf,
    images: usize,
    failed: usize,
    kinds: std::collections::BTreeMap<String, usize>,
}

impl AssetLinkSink for Dump {
    fn loaded(&mut self, s: &ZoneStream<'_>, ty: AssetType, _: Ptr, _: Option<Ptr>) -> Result<()> {
        *self.kinds.entry(format!("{ty:?}")).or_default() += 1;
        if ty == AssetType::MapEnts
            && let Some(ents) = s.map_ents()
            && let Some(text) = ents.entity_string
            && let Ok(bytes) = s.cstr(text)
        {
            std::fs::write(self.out.join("mapents.txt"), bytes).expect("write map entities");
        }
        if ty != AssetType::Image {
            return Ok(());
        }
        let Some(image) = s.latest_image() else {
            return Ok(());
        };

        let name = image
            .name
            .and_then(|p| s.cstr(p).ok())
            .unwrap_or("")
            .trim_start_matches(',')
            .replace(['/', '\\'], "_");
        if name.is_empty() {
            return Ok(());
        }
        // CoD Online keeps UI pixels in its archives, not in the zone.
        let decoded = if image.source_len == 0 {
            asset_material::decode_ui_image_from_main(&self.main, &name)
                .and_then(|found| found.ok_or_else(|| "not in the archives".to_owned()))
        } else {
            s.source_slice(image.source_offset, image.source_len)
                .map_err(|e| e.to_string())
                .and_then(|payload| {
                    asset_material::decode_zone_image_rgba(
                        u32::from(image.width),
                        u32::from(image.height),
                        image.format,
                        payload,
                    )
                })
        };
        match decoded {
            Ok((w, h, rgba)) => {
                let file = std::fs::File::create(self.out.join(format!("{name}.png")))
                    .expect("create png");
                let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .and_then(|mut w| w.write_image_data(&rgba))
                    .expect("write png");
                self.images += 1;
            }
            Err(e) => {
                eprintln!("{name}: {e}");
                self.failed += 1;
            }
        }
        Ok(())
    }

    fn alias(&mut self, _: AssetType, _: Ptr, _: Ptr) -> Result<()> {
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
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(
        args.next()
            .expect("usage: codol_ui_dump <out> <main/> <zone.ff>..."),
    );
    std::fs::create_dir_all(&out).expect("out dir");
    let main = std::path::PathBuf::from(args.next().expect("install main/ folder"));
    for path in args {
        let image = asset_transport::open_zone(&path).expect("open zone");
        let header = image.header().expect("zone header");
        let mut memory = asset_transport::ZoneMemory::for_header(&header);
        let mut stream = memory.stream(&image.bytes).expect("zone stream");
        let mut dump = Dump {
            out: out.clone(),
            main: main.clone(),
            images: 0,
            failed: 0,
            kinds: Default::default(),
        };
        if let Err(e) = load_zone(&mut stream, &mut dump) {
            eprintln!("{path}: walk stopped: {e}");
        }
        println!("{path}: {} images, {} failed", dump.images, dump.failed);
        println!("  assets: {:?}", dump.kinds);
    }
}
