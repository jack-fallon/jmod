use super::ui::{capture_menu, pointer};
use asset_game::MenuDef;
use fastfile_nx1::{MenuGeometry, Ptr, ZoneStream};

fn encoded(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::from("s:");
    for byte in text.bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn expression(
    s: &ZoneStream<'_>,
    slot: Ptr,
    dvars: &[String],
    depth: usize,
) -> Result<String, String> {
    let read = || -> Result<String, String> {
        let Some(p) = pointer(s, slot, 0).map_err(|e| format!("{e:?}"))? else {
            return Ok(String::new());
        };
        if depth > 16 {
            return Err("HUD expression depth".into());
        }
        let count = s.u32_at(p, 0).map_err(|e| format!("{e:?}"))? as usize;
        if count > 4096 {
            return Err("HUD expression entries".into());
        }
        let Some(entries) = pointer(s, p, 4).map_err(|e| format!("{e:?}"))? else {
            return Err("HUD expression entries missing".into());
        };
        let mut result = Vec::new();
        let mut i = 0;
        while i < count {
            let e = entries.at(i * 12);
            let kind = s.u32_at(e, 0).map_err(|e| format!("{e:?}"))?;
            let ty = s.u32_at(e, 4).map_err(|e| format!("{e:?}"))?;
            let token = if kind == 0 {
                if ty == 25 {
                    i += 1;
                    if i >= count {
                        return Err("HUD static float operand missing".into());
                    }
                    let operand = entries.at(i * 12);
                    if s.u32_at(operand, 0).ok() != Some(1) || s.u32_at(operand, 4).ok() != Some(0)
                    {
                        return Err("HUD static float operand unsupported".into());
                    }
                    let row = s.u32_at(operand, 8).map_err(|e| format!("{e:?}"))? as usize;
                    format!(
                        "op 37 {}",
                        encoded(dvars.get(row).ok_or("HUD static float name missing")?)
                    )
                } else {
                    let op = match ty {
                        0..=52 => ty,
                        54..=88 => ty - 1,
                        95..=101 => ty - 7,
                        125 => 117,
                        146 => 138,
                        _ => return Err(format!("HUD operator {ty} unsupported")),
                    };
                    format!("op {op}")
                }
            } else if kind == 1 {
                match ty {
                    0 => s.i32_at(e, 8).map_err(|e| format!("{e:?}"))?.to_string(),
                    1 => {
                        let value = s.f32_at(e, 8).map_err(|e| format!("{e:?}"))?;
                        if !value.is_finite() {
                            return Err("HUD nonfinite operand".into());
                        }
                        format!("f:{:08x}", value.to_bits())
                    }
                    2 => {
                        let text = pointer(s, e, 8)
                            .map_err(|e| format!("{e:?}"))?
                            .and_then(|p| s.cstr(p).ok())
                            .ok_or("HUD string missing")?;
                        encoded(text)
                    }
                    3 => format!("{{ {} }}", expression(s, e.at(8), dvars, depth + 1)?),
                    _ => return Err("HUD operand unsupported".into()),
                }
            } else {
                return Err("HUD expression entry unsupported".into());
            };
            result.push(token);
            i += 1;
        }
        let result = result.join(" ");
        if result.len() > 128 * 1024 {
            return Err("HUD expression byte budget".into());
        }
        Ok(result)
    };
    read()
}

pub(super) fn capture(
    s: &ZoneStream<'_>,
    g: MenuGeometry,
    material: impl FnMut(Ptr) -> Option<String>,
) -> Result<MenuDef, String> {
    let mut menu = capture_menu(s, g, material).map_err(|e| format!("{e:?}"))?;
    if menu.name.ends_with("/minimap_fullscreen") {
        menu.items.truncate(13);
        return Ok(menu);
    }
    let data = g.data.ok_or("HUD menu data missing")?;
    let support = pointer(s, data, 500)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("HUD supporting data missing")?;
    let count = s.u32_at(support, 8).map_err(|e| format!("{e:?}"))? as usize;
    if count > 1024 {
        return Err("HUD static dvar count".into());
    }
    let mut dvars = Vec::with_capacity(count);
    if let Some(array) = pointer(s, support, 12).map_err(|e| format!("{e:?}"))? {
        for i in 0..count {
            let dvar = pointer(s, array, i * 4)
                .map_err(|e| format!("{e:?}"))?
                .ok_or("HUD static dvar missing")?;
            let name = pointer(s, dvar, 4)
                .map_err(|e| format!("{e:?}"))?
                .and_then(|p| s.cstr(p).ok())
                .ok_or("HUD static dvar name missing")?;
            dvars.push(name.to_owned());
        }
    }
    menu.set_expr_dvars(
        dvars
            .iter()
            .enumerate()
            .map(|(i, n)| format!("d {i} {n} "))
            .collect(),
    );
    menu.vis_exp = expression(s, data.at(48), &dvars, 0)?;
    if let Some(array) = g.items {
        for (i, item) in menu.items.iter_mut().enumerate() {
            let p = pointer(s, array, i * 4)
                .map_err(|e| format!("{e:?}"))?
                .ok_or("HUD item missing")?;
            item.vis_exp = expression(s, p.at(408), &dvars, 0)?;
            item.text_exp = expression(s, p.at(416), &dvars, 0)?;
            item.material_exp = expression(s, p.at(420), &dvars, 0)?;
            item.vis_ptr = u8::from(!item.vis_exp.is_empty());
            item.mat_ptr = u8::from(!item.material_exp.is_empty());
            let count = s.u32_at(p, 400).map_err(|e| format!("{e:?}"))? as usize;
            if count > 64 {
                return Err("HUD item float count".into());
            }
            if let Some(floats) = pointer(s, p, 404).map_err(|e| format!("{e:?}"))? {
                for j in 0..count {
                    let field = s.u32_at(floats, j * 8).map_err(|e| format!("{e:?}"))?;
                    item.float_exp
                        .push((field, expression(s, floats.at(j * 8 + 4), &dvars, 0)?));
                }
            }
            if menu.name.ends_with("/weaponbar_hd") {
                item.owner_draw = match item.owner_draw {
                    119 => 117,
                    121 => 119,
                    122 => 120,
                    123 => 121,
                    other => other,
                };
            }
        }
    }
    Ok(menu)
}
