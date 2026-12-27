use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use asset_game::{FontDef, MenuCatalog, MenuDef, MenuItem, MenuRect, ZoneUiImage};
use fastfile_iw4::GlyphCapture;
use fastfile_nx1::*;

use super::materials::CapturedImage;

pub(super) fn pointer(s: &ZoneStream<'_>, p: Ptr, field: usize) -> StreamResult<Option<Ptr>> {
    Ok(match s.ptr_at(p, field)? {
        ZonePtr::Offset(p) => Some(s.resolve_alias(p)),
        _ => None,
    })
}

fn string(s: &ZoneStream<'_>, p: Ptr, field: usize) -> StreamResult<String> {
    pointer(s, p, field)?
        .map(|p| s.cstr(p).map(str::to_owned))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn rect(s: &ZoneStream<'_>, p: Ptr) -> StreamResult<MenuRect> {
    Ok(MenuRect {
        x: s.f32_at(p, 0)?,
        y: s.f32_at(p, 4)?,
        w: s.f32_at(p, 8)?,
        h: s.f32_at(p, 12)?,
        horz_align: s.u8_at(p, 16)?,
        vert_align: s.u8_at(p, 17)?,
    })
}

fn colour(s: &ZoneStream<'_>, p: Ptr, at: usize) -> StreamResult<[f32; 4]> {
    Ok([
        s.f32_at(p, at)?,
        s.f32_at(p, at + 4)?,
        s.f32_at(p, at + 8)?,
        s.f32_at(p, at + 12)?,
    ])
}

#[derive(Default)]
struct Capture {
    images: Vec<(String, CapturedImage, [u32; 6])>,
    image_slots: HashMap<Ptr, usize>,
    material_slots: HashMap<Ptr, String>,
    models: HashMap<Ptr, Ptr>,
    bindings: HashMap<String, usize>,
    pending: Option<usize>,
    ordinal: usize,
    catalog: MenuCatalog,
}

impl MaterialSink for Capture {
    fn remember_xmodel_surfaces(&mut self, p: Ptr, s: Ptr) {
        self.models.insert(p, s);
    }
    fn xmodel_surfaces(&self, p: Ptr) -> Option<Ptr> {
        self.models.get(&p).copied()
    }
    fn image(&mut self, s: &ZoneStream<'_>, g: ImageGeometry) -> StreamResult<()> {
        let ordinal =
            (g.pixels.is_none() && g.streams.iter().any(|v| v.pixel_bytes > 0)).then(|| {
                let n = self.ordinal;
                self.ordinal += 1;
                n
            });
        let embedded = if g.pixel_bytes <= 16 * 1024 * 1024 {
            g.pixels
                .map(|p| s.slice_at(p, 0, g.pixel_bytes).map(<[u8]>::to_vec))
                .transpose()?
        } else {
            None
        };
        let fetch = [
            s.u32_at(g.header, 28)?.swap_bytes(),
            s.u32_at(g.header, 32)?.swap_bytes(),
            s.u32_at(g.header, 36)?.swap_bytes(),
            s.u32_at(g.header, 40)?.swap_bytes(),
            s.u32_at(g.header, 44)?.swap_bytes(),
            s.u32_at(g.header, 48)?.swap_bytes(),
        ];
        self.images.push((
            g.name
                .map(|p| s.cstr(p).map(str::to_owned))
                .transpose()?
                .unwrap_or_default(),
            CapturedImage {
                name: g
                    .name
                    .map(|p| s.cstr(p).map(str::to_owned))
                    .transpose()?
                    .unwrap_or_default(),
                geometry: g,
                fetch,
                embedded,
                external_ordinal: ordinal,
            },
            fetch,
        ));
        Ok(())
    }
    fn image_asset(
        &mut self,
        _: &ZoneStream<'_>,
        p: Ptr,
        i: Option<Ptr>,
        _: ImageGeometry,
    ) -> StreamResult<()> {
        let index = self.images.len() - 1;
        self.image_slots.insert(p, index);
        if let Some(p) = i {
            self.image_slots.insert(p, index);
        }
        Ok(())
    }
    fn image_alias(&mut self, p: Ptr, t: Ptr) -> StreamResult<()> {
        if let Some(i) = self.image_slots.get(&t).copied() {
            self.image_slots.insert(p, i);
        }
        Ok(())
    }
    fn material_texture(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        _: Option<ImageGeometry>,
    ) -> StreamResult<()> {
        let semantic = s.u8_at(p, 7)?;
        if semantic == 0 || (semantic == 2 && self.pending.is_none()) {
            self.pending = self.image_slots.get(&p.at(8)).copied();
        }
        Ok(())
    }
    fn material_asset(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        i: Option<Ptr>,
        g: MaterialGeometry,
    ) -> StreamResult<()> {
        let name = g
            .name
            .map(|p| s.cstr(p).map(str::to_owned))
            .transpose()?
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let Some(image) = self.pending.take() {
            self.bindings.insert(name.clone(), image);
        }
        self.material_slots.insert(p, name.clone());
        if let Some(p) = i {
            self.material_slots.insert(p, name);
        }
        Ok(())
    }
    fn material_alias(&mut self, p: Ptr, t: Ptr) -> StreamResult<()> {
        if let Some(n) = self.material_slots.get(&t).cloned() {
            self.material_slots.insert(p, n);
        }
        Ok(())
    }
    fn font(&mut self, s: &ZoneStream<'_>, g: FontGeometry) -> StreamResult<()> {
        let Some(glyphs) = pointer(s, g.header, 20)? else {
            return Ok(());
        };
        if g.glyph_count > 8192 {
            return Err(StreamError::MenuCount(g.glyph_count as i32));
        }
        let mut rows = Vec::with_capacity(g.glyph_count);
        for i in 0..g.glyph_count {
            let p = glyphs.at(i * 24);
            rows.push(GlyphCapture {
                letter: s.u16_at(p, 0)?,
                x0: s.u8_at(p, 2)? as i8,
                y0: s.u8_at(p, 3)? as i8,
                dx: s.u8_at(p, 4)?,
                pixel_width: s.u8_at(p, 5)?,
                pixel_height: s.u8_at(p, 6)?,
                s0: s.f32_at(p, 8)?,
                t0: s.f32_at(p, 12)?,
                s1: s.f32_at(p, 16)?,
                t1: s.f32_at(p, 20)?,
            });
        }
        let name = format!("nx1_ui/{}", string(s, g.header, 0)?);
        let material = self
            .material_slots
            .get(&g.header.at(12))
            .cloned()
            .unwrap_or_default();
        let glow = self
            .material_slots
            .get(&g.header.at(16))
            .cloned()
            .unwrap_or_default();
        self.catalog.fonts.insert(
            name.to_ascii_lowercase(),
            FontDef {
                name,
                pixel_height: s.i32_at(g.header, 4)?,
                material: format!("nx1_ui/{material}"),
                glow_material: format!("nx1_ui/{glow}"),
                glyphs: rows,
            },
        );
        Ok(())
    }
    fn menu(&mut self, s: &ZoneStream<'_>, g: MenuGeometry) -> StreamResult<()> {
        let menu = capture_menu(s, g, |p| {
            self.material_slots.get(&p).map(|n| format!("nx1_ui/{n}"))
        })?;
        self.catalog.menus.insert(menu.name.clone(), menu);
        Ok(())
    }
}

pub(super) fn capture_menu(
    s: &ZoneStream<'_>,
    g: MenuGeometry,
    mut material: impl FnMut(Ptr) -> Option<String>,
) -> StreamResult<MenuDef> {
    let mut menu = MenuDef::default();
    menu.name = format!("nx1/source/{}", string(s, g.window, 0)?);
    menu.rect = rect(s, g.window.at(4))?;
    if let Some(array) = g.items {
        for i in 0..g.item_count {
            let Some(p) = pointer(s, array, i * 4)? else {
                continue;
            };
            menu.items.push(MenuItem {
                name: string(s, p, 0)?,
                text_key: string(s, p, 300)?,
                item_type: s.i32_at(p, 256)?,
                style: s.i32_at(p, 48)?,
                owner_draw: s.i32_at(p, 56)?,
                static_flags: s.i32_at(p, 68)?,
                rect: rect(s, p.at(4))?,
                fore_color: colour(s, p, 92)?,
                back_color: colour(s, p, 108)?,
                glow_color: colour(s, p, 428)?,
                font_enum: s.i32_at(p, 268)?,
                text_scale: s.f32_at(p, 284)?,
                text_align_mode: s.i32_at(p, 272)?,
                text_align_x: s.f32_at(p, 276)?,
                text_align_y: s.f32_at(p, 280)?,
                text_style: s.i32_at(p, 288)?,
                background: material(p.at(172)).unwrap_or_default(),
                ..Default::default()
            });
        }
    }
    Ok(menu)
}

fn load_zone(path: &Path, budget: &mut usize) -> Result<MenuCatalog, String> {
    let file = asset_transport::open_nx1_zone(path).map_err(|e| e.to_string())?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(
        &file.header().map_err(|e| e.to_string())?,
        384 * 1024 * 1024,
    )
    .map_err(|e| e.to_string())?;
    let mut stream = memory.stream(&file.bytes).map_err(|e| format!("{e:?}"))?;
    let mut capture = Capture::default();
    let walked = load_shared_prefix(&mut stream, &mut capture);
    if let Err(e) = walked {
        return Err(format!("menu archive walk: {e:?}"));
    }
    let source = asset_transport::open_nx1_stream_index(path).map_err(|e| e.to_string())?;
    let mut decoded = HashMap::new();
    for (material, index) in &capture.bindings {
        let Some((name, image, fetch)) = capture.images.get(*index) else {
            continue;
        };
        let wanted = [
            "menu_",
            "mw2_game_",
            "bg_",
            "logo_",
            "button_",
            "start_menu_",
            "ui_button_",
            "preview_",
            "loadscreen",
        ]
        .iter()
        .any(|p| name.contains(p))
            || capture.catalog.fonts.values().any(|f| {
                f.material == format!("nx1_ui/{material}")
                    || f.glow_material == format!("nx1_ui/{material}")
            });
        if !wanted {
            continue;
        }
        let decoded = decoded.entry(*index).or_insert_with(|| {
            match super::textures::decode_ui(
                &source,
                image,
                *fetch,
                (*budget).min(16 * 1024 * 1024),
            ) {
                Ok(p) => {
                    *budget = budget.saturating_sub(p.rgba.len());
                    Some(ZoneUiImage {
                        material: format!("nx1_ui/{name}").to_ascii_lowercase(),
                        image: name.clone(),
                        width: p.width.into(),
                        height: p.height.into(),
                        rgba: Arc::new(p.rgba),
                        source: "NX1",
                    })
                }
                Err(e) => {
                    diag::warn!(Ui, "NX1 UI image {name}: {e}");
                    None
                }
            }
        });
        if let Some(image) = decoded {
            capture
                .catalog
                .zone_images
                .insert(format!("nx1_ui/{material}"), image.clone());
            capture
                .catalog
                .zone_images
                .insert(format!("nx1_ui/{name}").to_ascii_lowercase(), image.clone());
        }
    }
    capture
        .catalog
        .fonts
        .retain(|_, f| capture.catalog.zone_images.contains_key(&f.material));
    Ok(capture.catalog)
}

pub fn load() -> (MenuCatalog, Vec<String>) {
    let mut catalog = MenuCatalog::default();
    let mut report = Vec::new();
    let Some(root) = asset_transport::nx1_maps::assets_root() else {
        return (catalog, vec!["NX1 menu source not configured".into()]);
    };
    let mut budget = 224 * 1024 * 1024;
    let previews = asset_transport::nx1_maps::MAP_STEMS
        .iter()
        .map(|stem| format!("{stem}_load"));
    for stem in ["code_post_gfx_mp".to_owned(), "ui".to_owned()]
        .into_iter()
        .chain(previews)
    {
        let stem = stem.as_str();
        let before = budget;
        let result = asset_transport::nx1_maps::zone_path(Path::new(&root), stem)
            .and_then(|path| load_zone(&path, &mut budget));
        match result {
            Ok(c) => {
                report.push(format!(
                    "NX1 UI {stem}: {} layouts, {} fonts, {} source images, {} KiB",
                    c.menus.len(),
                    c.fonts.len(),
                    c.zone_images.len(),
                    (before - budget) / 1024
                ));
                catalog.absorb(c);
            }
            Err(e) => report.push(format!("NX1 UI {stem}: {e}")),
        }
    }
    (catalog, report)
}

/// NX1's fonts with their decoded atlases, read from `code_post_gfx_mp`
/// alone (the font options list them; see `game_fonts`).
pub fn load_fonts() -> Result<Vec<(FontDef, ZoneUiImage)>, String> {
    let root = asset_transport::nx1_maps::assets_root().ok_or("NX1 assets not configured")?;
    let path = asset_transport::nx1_maps::zone_path(Path::new(&root), "code_post_gfx_mp")?;
    let mut budget = 64 * 1024 * 1024;
    let catalog = load_zone(&path, &mut budget)?;
    Ok(catalog
        .fonts
        .values()
        .filter_map(|def| {
            let atlas = catalog.zone_images.get(&def.material)?.clone();
            let mut def = def.clone();
            def.name = def.name.trim_start_matches("nx1_ui/").to_owned();
            Some((def, atlas))
        })
        .collect())
}
