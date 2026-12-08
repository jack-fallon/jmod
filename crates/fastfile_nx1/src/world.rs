use crate::{GfxWorldGeometry, StreamError, StreamResult, ZonePtr, ZoneStream};

#[derive(Clone, Copy, Debug)]
pub struct WorldVertex {
    pub position: [f32; 3],
    pub binormal_sign: f32,
    pub packed_color: u32,
    pub packed_normal: u32,
    pub packed_tangent: u32,
    pub texture_uv: [f32; 2],
    pub lightmap_uv: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct WorldSurface {
    pub first_vertex: usize,
    pub vertex_count: usize,
    pub first_index: usize,
    pub triangle_count: usize,
    pub vertex_layer_offset: u32,
    pub lightmap_index: u8,
    pub reflection_probe_index: u8,
    pub primary_light_index: u8,
    pub flags: u8,
}

impl GfxWorldGeometry {
    pub fn sky_surface_indices(
        &self,
        stream: &ZoneStream<'_>,
        mut visit: impl FnMut(usize),
    ) -> StreamResult<()> {
        if let Some(skies) = self.skies {
            for index in 0..self.sky_count {
                let sky = skies.at(index * 16);
                let count = stream.u32_at(sky, 0)? as usize;
                if let ZonePtr::Offset(surfaces) = stream.ptr_at(sky, 4)? {
                    let surfaces = stream.resolve_alias(surfaces);
                    let sorted = self.sorted_surfaces.ok_or(StreamError::MissingGeometry)?;
                    for i in 0..count {
                        let order = stream.u32_at(surfaces, i * 4)? as usize;
                        if order >= self.static_surface_count {
                            return Err(StreamError::ElementIndex {
                                index: order,
                                count: self.static_surface_count,
                            });
                        }
                        let surface = stream.u16_at(sorted, order * 2)? as usize;
                        if surface >= self.surface_count {
                            return Err(StreamError::ElementIndex {
                                index: surface,
                                count: self.surface_count,
                            });
                        }
                        visit(surface);
                    }
                } else if count != 0 {
                    return Err(StreamError::MissingGeometry);
                }
            }
        }
        Ok(())
    }

    pub fn vertex(&self, stream: &ZoneStream<'_>, index: usize) -> StreamResult<WorldVertex> {
        if index >= self.vertex_count {
            return Err(StreamError::ElementIndex {
                index,
                count: self.vertex_count,
            });
        }
        let pointer = self
            .vertices
            .ok_or(StreamError::MissingGeometry)?
            .at(index * 44);
        Ok(WorldVertex {
            position: [
                stream.f32_at(pointer, 0)?,
                stream.f32_at(pointer, 4)?,
                stream.f32_at(pointer, 8)?,
            ],
            binormal_sign: stream.f32_at(pointer, 12)?,
            packed_color: stream.u32_at(pointer, 16)?,
            packed_normal: stream.u32_at(pointer, 36)?,
            packed_tangent: stream.u32_at(pointer, 40)?,
            texture_uv: [stream.f32_at(pointer, 20)?, stream.f32_at(pointer, 24)?],
            lightmap_uv: [stream.f32_at(pointer, 28)?, stream.f32_at(pointer, 32)?],
        })
    }

    pub fn surface(&self, stream: &ZoneStream<'_>, index: usize) -> StreamResult<WorldSurface> {
        if index >= self.surface_count {
            return Err(StreamError::ElementIndex {
                index,
                count: self.surface_count,
            });
        }
        let pointer = self
            .surfaces
            .ok_or(StreamError::MissingGeometry)?
            .at(index * 24);
        Ok(WorldSurface {
            vertex_layer_offset: stream.u32_at(pointer, 0)?,
            first_vertex: stream.u32_at(pointer, 4)? as usize,
            vertex_count: stream.u16_at(pointer, 8)? as usize,
            triangle_count: stream.u16_at(pointer, 10)? as usize,
            first_index: stream.u32_at(pointer, 12)? as usize,
            lightmap_index: stream.u8_at(pointer, 20)?,
            reflection_probe_index: stream.u8_at(pointer, 21)?,
            primary_light_index: stream.u8_at(pointer, 22)?,
            flags: stream.u8_at(pointer, 23)?,
        })
    }

    pub fn index(&self, stream: &ZoneStream<'_>, index: usize) -> StreamResult<usize> {
        if index >= self.index_count {
            return Err(StreamError::ElementIndex {
                index,
                count: self.index_count,
            });
        }
        Ok(stream.u16_at(self.indices.ok_or(StreamError::MissingGeometry)?, index * 2)? as usize)
    }
}
