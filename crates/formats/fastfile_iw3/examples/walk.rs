//! Walks an inflated IW3 zone (`<zone>` bytes after the 12-byte preamble,
//! already inflated) and reports where each asset ends.
use fastfile_iw3::{
    AssetLinkSink, AssetSink, AssetType, MAX_XFILE_COUNT, Ptr, Result, ScriptStrings, ZonePtr,
    ZoneShape, ZoneStream, load_asset_at_observed, load_zone, parse_zone_header_shaped,
};

/// Prints each image the zone loads (`image <name> <embedded bytes>`) with `--images`.
struct Images(bool);

impl AssetLinkSink for Images {
    fn loaded(&mut self, _: &ZoneStream<'_>, _: AssetType, _: Ptr, _: Option<Ptr>) -> Result<()> {
        Ok(())
    }

    fn alias(&mut self, _: AssetType, _: Ptr, _: Ptr) -> Result<()> {
        Ok(())
    }

    fn capture_image(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        load_def: Option<Ptr>,
    ) -> Result<()> {
        if self.0 {
            let name = match s.ptr_at(header, 32)? {
                ZonePtr::Offset(p) => s.cstr(s.resolve_alias(p)).unwrap_or("?"),
                _ => "?",
            };
            let (bytes, format, levels) = match load_def {
                Some(def) => (s.u32_at(def, 12)?, s.u32_at(def, 8)?, s.u8_at(def, 0)?),
                None => (0, 0, 0),
            };
            let (w, h, d) = (s.u16_at(header, 24)?, s.u16_at(header, 26)?, s.u16_at(header, 28)?);
            println!("image {name} {bytes} fmt={format} {w}x{h}x{d} levels={levels}");
        }
        Ok(())
    }
}

struct Walk {
    counts: std::collections::BTreeMap<&'static str, usize>,
    verbose: bool,
    images: Images,
}

impl AssetSink for Walk {
    fn set_script_strings(&mut self, strings: ScriptStrings) {
        println!("script strings: {}", strings.count());
    }

    fn load_asset(
        &mut self,
        s: &mut ZoneStream<'_>,
        index: usize,
        ty: AssetType,
        slot: Ptr,
    ) -> Result<()> {
        let before = s.cursor();
        let result = load_asset_at_observed(s, ty, slot, &mut self.images).map(|_| ());
        if self.verbose || result.is_err() {
            println!(
                "#{index:4} {:12} {before:>10} -> {:>10} {result:?}",
                ty.name(),
                s.cursor()
            );
        }
        *self.counts.entry(ty.name()).or_default() += 1;
        result
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("inflated zone path");
    let verbose = std::env::args().any(|a| a == "-v");
    let image = std::fs::read(&path).unwrap();
    let shape = if std::env::args().any(|a| a == "--t4") {
        ZoneShape::T4
    } else {
        ZoneShape::Iw3
    };
    let header = parse_zone_header_shaped(&image, shape).unwrap();
    println!("header: {header:?}");
    let mut storage: Vec<Vec<u8>> = header
        .block_size
        .iter()
        .map(|&n| vec![0u8; n as usize])
        .collect();
    let mut insert_map = vec![0u8; ZoneStream::insert_map_len(&header)];
    let mut iter = storage.iter_mut();
    let blocks: [&mut [u8]; MAX_XFILE_COUNT] =
        core::array::from_fn(|_| iter.next().unwrap().as_mut_slice());
    let mut s = ZoneStream::new_shaped(&image, blocks, &mut insert_map, shape).unwrap();
    let mut walk = Walk {
        counts: Default::default(),
        verbose,
        images: Images(std::env::args().any(|a| a == "--images")),
    };
    let result = load_zone(&mut s, &mut walk);
    println!("result: {:?}", result.map(|t| t.count()));
    println!(
        "cursor {} of {} ({} left)",
        s.cursor(),
        s.len(),
        s.len() - s.cursor()
    );
    for (k, v) in &walk.counts {
        println!("  {v:5} {k}");
    }
}
