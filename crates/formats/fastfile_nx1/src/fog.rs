use crate::{Ptr, StreamResult, ZoneStream};

pub const FOG_DEFINITION_SIZE: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogValues {
    pub start_dist: f32,
    pub halfway_dist: f32,
    pub color_rgb: [f32; 3],
    pub max_opacity: f32,
    pub transition_time: f32,
    pub multiplied_blend: f32,
    pub multiplied_near_rgb: [f32; 3],
    pub multiplied_far_rgb: [f32; 3],
    pub sun_color_rgb: [f32; 3],
    pub sun_dir: [f32; 3],
    pub sun_begin_angle_deg: f32,
    pub sun_end_angle_deg: f32,
    pub sun_scale: f32,
}

impl FogValues {
    pub fn read(stream: &ZoneStream<'_>, header: Ptr) -> StreamResult<Self> {
        stream.slice_at(header, 0, FOG_DEFINITION_SIZE)?;
        let rgb = |offset| -> StreamResult<[f32; 3]> {
            Ok([
                stream.f32_at(header, offset)?,
                stream.f32_at(header, offset + 4)?,
                stream.f32_at(header, offset + 8)?,
            ])
        };
        Ok(Self {
            start_dist: stream.f32_at(header, 4)?,
            halfway_dist: stream.f32_at(header, 8)?,
            color_rgb: rgb(12)?,
            max_opacity: stream.f32_at(header, 24)?,
            transition_time: stream.f32_at(header, 28)?,
            multiplied_blend: stream.f32_at(header, 32)?,
            multiplied_near_rgb: rgb(36)?,
            multiplied_far_rgb: rgb(48)?,
            sun_color_rgb: rgb(60)?,
            sun_dir: rgb(72)?,
            sun_begin_angle_deg: stream.f32_at(header, 84)?,
            sun_end_angle_deg: stream.f32_at(header, 88)?,
            sun_scale: stream.f32_at(header, 92)?,
        })
    }
}
