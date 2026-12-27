use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use asset_material::{AssetRef, OwnedShaderArgument, TechsetKey, TechsetResolve};
use d3d9_sm3::{ShaderStage, Sm3InstructionBody, Sm3Opcode, Sm3RegisterFile, Sm3SourceModifier};

fn continuous_program(program: &[u8], diffuse: u16) -> Option<Vec<u8>> {
    let ir = d3d9_sm3::decode_sm3_program(program, ShaderStage::Pixel).ok()?;
    let mut mask = None;
    let mut gated = false;
    for instruction in &ir.instructions {
        let Sm3InstructionBody::Operation {
            destination,
            sources,
        } = &instruction.body
        else {
            continue;
        };
        if instruction.opcode == Sm3Opcode::TexLd
            && sources.get(1).is_some_and(|s| {
                s.register.file == Sm3RegisterFile::Sampler && s.register.index == 2
            })
        {
            let destination = destination.as_ref()?;
            if destination.register.file != Sm3RegisterFile::Temporary
                || destination.relative.is_some()
            {
                return None;
            }
            mask = Some(destination.register.index);
            continue;
        }
        let Some(mask_register) = mask else {
            continue;
        };
        if instruction.opcode == Sm3Opcode::Cmp
            && sources.first().is_some_and(|s| {
                s.register.file == Sm3RegisterFile::Temporary
                    && s.register.index == mask_register
                    && s.swizzle == [0; 4]
                    && s.modifier == Sm3SourceModifier::AbsoluteNegate
            })
        {
            gated = true;
        }
        if gated
            && instruction.opcode == Sm3Opcode::Mul
            && sources.iter().any(|s| {
                s.register.file == Sm3RegisterFile::FloatConstant
                    && s.register.index == diffuse
                    && s.relative.is_none()
            })
        {
            let destination = destination.as_ref()?;
            if destination.register.file != Sm3RegisterFile::Temporary
                || destination.write_mask.count_ones() != 3
                || destination.relative.is_some()
                || destination.saturate
            {
                return None;
            }
            let offset = instruction.at_word * 4;
            let token = u32::from_le_bytes(program.get(offset..offset + 4)?.try_into().ok()?);
            if token != 0x03000005 {
                return None;
            }
            let target = u32::from_le_bytes(program.get(offset + 4..offset + 8)?.try_into().ok()?);
            let words = [
                token,
                target,
                0x80e40000 | u32::from(destination.register.index),
                0x80000000 | u32::from(mask_register),
            ];
            let insert = offset + 16;
            let mut result = Vec::with_capacity(program.len() + 16);
            result.extend_from_slice(program.get(..insert)?);
            result.extend(words.into_iter().flat_map(u32::to_le_bytes));
            result.extend_from_slice(program.get(insert..)?);
            d3d9_sm3::decode_sm3_program(&result, ShaderStage::Pixel).ok()?;
            return Some(result);
        }
        if destination.as_ref().is_some_and(|d| {
            d.register.file == Sm3RegisterFile::Temporary
                && d.register.index == mask_register
                && d.write_mask & 1 != 0
        }) {
            return None;
        }
    }
    None
}

pub(super) fn apply(
    materials: &mut crate::MatchMaterials,
    draw: &asset_world::WorldDraw,
) -> String {
    let locals: HashSet<_> = draw.surface_materials.iter().copied().flatten().collect();
    let population = Arc::make_mut(&mut materials.population);
    let mut shaders = HashMap::new();
    let mut sets = HashMap::new();
    let mut changed = 0;
    for local in locals {
        let Some(global) = materials.map_ids.get(local).copied().flatten() else {
            continue;
        };
        let mut material = population.materials[global].clone();
        if !material.technique_set.as_str().starts_with("wc_l_") {
            continue;
        }
        let name = material.technique_set.as_str().to_owned();
        let mapped = sets
            .entry((material.namespace, name.clone()))
            .or_insert_with(|| {
                let TechsetResolve::Hit { facts, .. } =
                    population.resolve_technique_set(TechsetKey::new(material.namespace, &name))
                else {
                    return None;
                };
                let mut facts = facts.clone();
                let graph = facts.table.as_mut()?.graph.as_mut()?;
                let mut adapted = false;
                for technique in graph.slots.iter_mut().flatten() {
                    for pass in &mut technique.passes {
                        if pass.custom_sampler_flags & 2 == 0
                            || pass.t5_custom_sampler_flags != 0
                            || !pass.arguments.iter().any(|a| {
                                matches!(a, OwnedShaderArgument::CodePixelSampler { index: 6, .. })
                            })
                        {
                            continue;
                        }
                        let diffuse = pass.arguments.iter().find_map(|a| match a {
                            OwnedShaderArgument::CodePixelConstant {
                                index, destination, ..
                            } if *index == lighting_iw4::CONST_SRC_CODE_LIGHT_DIFFUSE => {
                                Some(*destination)
                            }
                            _ => None,
                        });
                        let Some((source, diffuse)) = pass.pixel_shader.shader.zip(diffuse) else {
                            continue;
                        };
                        let shader = shaders.entry((source, diffuse)).or_insert_with(|| {
                            let mut shader = population.shaders[source].clone();
                            shader.program = continuous_program(&shader.program, diffuse)?;
                            shader.name =
                                AssetRef::Real(format!("nx1/coverage/{}", shader.name.as_str()));
                            let index = population.shaders.len();
                            population.shaders.push(shader);
                            Some(index)
                        });
                        if let Some(shader) = *shader {
                            pass.pixel_shader.shader = Some(shader);
                            adapted = true;
                        }
                    }
                }
                if !adapted {
                    return None;
                }
                facts.name = AssetRef::Real(format!("nx1/coverage/{name}"));
                let index = population.append_owned_technique_set(facts.clone());
                Some((index, facts))
            });
        let Some((index, facts)) = mapped else {
            continue;
        };
        material.name = AssetRef::Real(format!("nx1/coverage/{}", material.name.as_str()));
        material.technique_set = facts.name.clone();
        material.technique_table = facts.table.clone().map(std::sync::Arc::new);
        material.technique_set_edge = asset_material::AssetEdge::bind_order(*index, facts.zone);
        let global = population.materials.len();
        population.materials.push(material);
        materials.map_ids[local] = Some(global);
        changed += 1;
    }
    format!(
        "NX1 continuous baked sun coverage: {changed} world materials, {} pixel programs",
        shaders.values().filter(|v| v.is_some()).count()
    )
}
