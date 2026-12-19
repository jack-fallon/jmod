//! CoD Online keeps most weapon models' surfaces out of its zones: a LOD
//! names a file in the `iw_model_*.iwd` packs (`models/<name>`) instead.
//!
//! The file starts with a header of section rows (size, then offset) at
//! 0x08 + 20·k: the surface records, the triangle indices, the vertices and
//! a tail jmod does not need. The records are an XModelSurfs and its
//! 84-byte XSurfaces as a CoD Online zone holds them, with every pointer an
//! offset into one section: triangles into the index section, vertices into
//! the vertex section, blend weights and rigid vertex lists into the
//! records themselves.
//!
//! [`with_codol_surface_stream`] lays the sections out as zone blocks,
//! turns those offsets into zone pointers and reads the surfaces with the
//! MW2 model reader: [`capture_codol_surface_file`] for a gun, whose
//! result joins [`SharedXModelSurfaces`] like a surface set another model in
//! the zone holds, and the map mesh builder for props.

use asset_iw4::size as sz;
use fastfile_iw4::{
    Iw4WireFormat, MAX_XFILE_COUNT, Ptr, ScriptStrings, XFILE_BLOCK_INDEX, XFILE_BLOCK_VERTEX,
    XFILE_BLOCK_VIRTUAL, XFILE_HEADER_LEN, XModelGeometry, ZonePtr, ZoneStream, parse_zone_header,
};

use crate::{ModelSkel, SharedXModelSurfaces};

/// Section rows: (size, offset) at these header offsets.
const SECTION_ROWS: [usize; 4] = [0x08, 0x1c, 0x30, 0x44];
const RECORDS: usize = 0;
const INDICES: usize = 1;
const VERTICES: usize = 2;

const SURFS_NAME: usize = 0;
const SURFS_ARRAY: usize = 4;
const SURFS_COUNT: usize = 8;

const XSURFACE: usize = 84;
const XSURFACE_TRIS: usize = 16;
const XSURFACE_BLEND_COUNTS: usize = 20;
const XSURFACE_BLEND: usize = 28;
const XSURFACE_VERTS: usize = 32;
const XSURFACE_EXTRA: usize = 36;
const XSURFACE_VERT_LIST_COUNT: usize = 40;
const XSURFACE_VERT_LIST: usize = 44;
const RIGID_VERT_LIST: usize = 12;
const RIGID_VERT_LIST_TREE: usize = 8;

/// Bones the stand-in skeleton offers the surfaces: a vertex list's bone
/// offset is checked against it, then again against the real model's count
/// when [`SharedXModelSurfaces`] hands the surfaces on.
const STAND_IN_BONES: usize = 255;

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn put_ptr(b: &mut [u8], o: usize, target: Option<Ptr>) -> Option<()> {
    let word = target.map_or(0, ZonePtr::encode_offset);
    b.get_mut(o..o + 4)?.copy_from_slice(&word.to_le_bytes());
    Some(())
}

fn in_block(block: usize, offset: u32) -> Ptr {
    Ptr {
        block: block as u8,
        offset,
    }
}

/// The surfaces of one CoD Online surface file (`models/<name>` in its
/// packs), read as LOD 0 of a model with a stand-in skeleton. `None` when
/// the file does not read as one.
pub fn capture_codol_surface_file(bytes: &[u8]) -> Option<ModelSkel> {
    with_codol_surface_stream(bytes, |stream, surfaces, count, layout| {
        let mut geometry = XModelGeometry {
            name: layout.name,
            num_bones: STAND_IN_BONES,
            bone_names: layout.bone_names,
            base_mat: layout.base_mat,
            ..Default::default()
        };
        geometry.lod_xsurfaces[0] = Some(surfaces);
        geometry.lod_numsurfs[0] = count as u16;
        geometry.surfaces = geometry.lod_xsurfaces[0];
        geometry.surface_count = count;
        crate::capture_untyped_skel(stream, &ScriptStrings::default(), geometry, None)
    })
}

/// Where the stand-in model's pieces sit in a surface file's stream.
pub struct CodolSurfaceLayout {
    pub name: Option<Ptr>,
    pub bone_names: Option<Ptr>,
    pub base_mat: Option<Ptr>,
}

/// Lays a CoD Online surface file out as a zone stream and hands `read` the
/// stream, its XSurface array and the surface count. `None` when the file
/// does not read as one, or when `read` gives `None`.
pub fn with_codol_surface_stream<R>(
    bytes: &[u8],
    read: impl FnOnce(&ZoneStream<'_>, Ptr, usize, CodolSurfaceLayout) -> Option<R>,
) -> Option<R> {
    let mut sections = [(0usize, 0usize); 4];
    for (row, section) in SECTION_ROWS.iter().zip(&mut sections) {
        let size = u32_at(bytes, *row)? as usize;
        let offset = u32_at(bytes, row + 4)? as usize;
        if offset.checked_add(size)? > bytes.len() {
            return None;
        }
        *section = (offset, size);
    }
    let section = |k: usize| &bytes[sections[k].0..sections[k].0 + sections[k].1];

    // The records, then a zeroed stand-in skeleton (bone names, base poses).
    let records_len = sections[RECORDS].1;
    let bone_names = records_len.next_multiple_of(4);
    let base_mat = bone_names + (STAND_IN_BONES * 2).next_multiple_of(4);
    let mut virtual_block = vec![0u8; base_mat + STAND_IN_BONES * sz::DOBJ_ANIM_MAT];
    virtual_block[..records_len].copy_from_slice(section(RECORDS));
    let mut vertex_block = section(VERTICES).to_vec();
    let mut index_block = section(INDICES).to_vec();

    let records = |o: u32| Some(in_block(XFILE_BLOCK_VIRTUAL, o));
    let v = &mut virtual_block;
    let surfaces = u32_at(v, SURFS_ARRAY)?;
    let count = usize::from(u16_at(v, SURFS_COUNT)?);
    if count == 0 || surfaces as usize + count * XSURFACE > records_len {
        return None;
    }
    let name = u32_at(v, SURFS_NAME)?;
    put_ptr(v, SURFS_NAME, records(name))?;
    put_ptr(v, SURFS_ARRAY, records(surfaces))?;
    for i in 0..count {
        let at = surfaces as usize + i * XSURFACE;
        let tris = u32_at(v, at + XSURFACE_TRIS)?;
        put_ptr(
            v,
            at + XSURFACE_TRIS,
            Some(in_block(XFILE_BLOCK_INDEX, tris)),
        )?;
        let verts = u32_at(v, at + XSURFACE_VERTS)?;
        put_ptr(
            v,
            at + XSURFACE_VERTS,
            Some(in_block(XFILE_BLOCK_VERTEX, verts)),
        )?;
        let blended = (0..4).any(|k| u16_at(v, at + XSURFACE_BLEND_COUNTS + k * 2) != Some(0));
        let blend = u32_at(v, at + XSURFACE_BLEND)?;
        put_ptr(v, at + XSURFACE_BLEND, records(blend).filter(|_| blended))?;
        put_ptr(v, at + XSURFACE_EXTRA, None)?;
        let lists = u32_at(v, at + XSURFACE_VERT_LIST_COUNT)? as usize;
        let list = u32_at(v, at + XSURFACE_VERT_LIST)?;
        put_ptr(
            v,
            at + XSURFACE_VERT_LIST,
            records(list).filter(|_| lists > 0),
        )?;
        for k in 0..lists {
            // Collision trees are not read: the lists keep their bones only.
            put_ptr(
                v,
                list as usize + k * RIGID_VERT_LIST + RIGID_VERT_LIST_TREE,
                None,
            )?;
        }
    }

    let mut header = [0u8; XFILE_HEADER_LEN];
    let sizes = [
        (XFILE_BLOCK_VIRTUAL, virtual_block.len()),
        (XFILE_BLOCK_VERTEX, vertex_block.len()),
        (XFILE_BLOCK_INDEX, index_block.len()),
    ];
    for (block, len) in sizes {
        header[8 + block * 4..12 + block * 4].copy_from_slice(&(len as u32).to_le_bytes());
    }
    let zone_header = parse_zone_header(&header).ok()?;
    let mut insert_map = vec![0u8; ZoneStream::insert_map_len(&zone_header)];
    let mut empty: [Vec<u8>; MAX_XFILE_COUNT] = Default::default();
    let [b0, b1, b2, _, b4, b5, _, _] = &mut empty;
    let blocks: [&mut [u8]; MAX_XFILE_COUNT] = [
        b0.as_mut_slice(),
        b1.as_mut_slice(),
        b2.as_mut_slice(),
        virtual_block.as_mut_slice(),
        b4.as_mut_slice(),
        b5.as_mut_slice(),
        vertex_block.as_mut_slice(),
        index_block.as_mut_slice(),
    ];
    let mut stream =
        ZoneStream::new_with_format(&header, blocks, &mut insert_map, Iw4WireFormat::X86).ok()?;
    stream.set_codol(true);
    let layout = CodolSurfaceLayout {
        name: records(name),
        bone_names: records(bone_names as u32),
        base_mat: records(base_mat as u32),
    };
    read(&stream, records(surfaces)?, count, layout)
}

impl SharedXModelSurfaces {
    /// Adds the surfaces of a CoD Online surface file under `name`, the
    /// name a LOD gives them. Returns whether the file read.
    pub fn insert_codol_file(&mut self, name: &str, bytes: &[u8]) -> bool {
        let Some(skel) = capture_codol_surface_file(bytes) else {
            return false;
        };
        self.0
            .insert(name.to_owned(), (std::sync::Arc::new(skel), 0));
        true
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}
