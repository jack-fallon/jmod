use super::*;
use crate::StreamError;

#[derive(Clone, Copy)]
enum Record {
    List,
    Menu,
    MenuData,
    Item,
    Support,
    Statement,
    StaticDvar,
    Handlers,
    Event,
    Conditional,
    LocalVar,
    Key,
    Animation,
    ListBox,
    Multi,
    Edit,
    News,
    Scroll,
    Byte,
}

impl Record {
    fn size(self) -> usize {
        match self {
            Self::List | Self::Key => 12,
            Self::Menu => 188,
            Self::MenuData => 504,
            Self::Item => 600,
            Self::Support | Self::Statement => 24,
            Self::StaticDvar
            | Self::Handlers
            | Self::Event
            | Self::Conditional
            | Self::LocalVar => 8,
            Self::Animation => 116,
            Self::ListBox => 344,
            Self::Multi => 392,
            Self::Edit => 32,
            Self::News => 28,
            Self::Scroll => 4,
            Self::Byte => 1,
        }
    }
}

struct Reader<'s, 'data, 'sink> {
    stream: &'s mut ZoneStream<'data>,
    sink: &'sink mut dyn MaterialSink,
    stats: MaterialWalkStats,
    sound_stats: SoundWalkStats,
}

impl Reader<'_, '_, '_> {
    fn count(&self, body: Ptr, field: usize) -> StreamResult<usize> {
        let value = self.stream.i32_at(body, field)?;
        if !(0..=16_384).contains(&value) {
            return Err(StreamError::MenuCount(value));
        }
        Ok(value as usize)
    }

    fn array(&mut self, slot: Ptr, count: usize, size: usize) -> StreamResult<Option<Ptr>> {
        if self.stream.u32_at(slot, 0)? == 0 {
            return Ok(None);
        }
        let body = self.stream.alloc_load(4, count * size)?;
        self.stream.fixup_slot(slot, body)?;
        Ok(Some(body))
    }

    fn read(&mut self, slot: Ptr, kind: Record, depth: usize, alias: bool) -> StreamResult<()> {
        if depth >= 64 {
            return Err(StreamError::MenuDepthLimit);
        }
        let fresh = if alias {
            self.stream.begin_body(slot)?
        } else {
            self.stream.u32_at(slot, 0)? != 0
        };
        if fresh {
            let align = if matches!(kind, Record::Byte) { 1 } else { 4 };
            let body = self.stream.alloc_load(align, kind.size())?;
            self.stream.fixup_slot(slot, body)?;
            self.body(body, kind, depth + 1)?;
        }
        Ok(())
    }

    fn material(&mut self, slot: Ptr) -> StreamResult<()> {
        load_material_asset(self.stream, slot, &mut self.stats, self.sink)?;
        Ok(())
    }

    fn window(&mut self, body: Ptr) -> StreamResult<()> {
        self.stream.follow_string(body, 0)?;
        self.stream.follow_string(body, 44)?;
        self.material(body.at(172))
    }

    fn body(&mut self, body: Ptr, kind: Record, depth: usize) -> StreamResult<()> {
        match kind {
            Record::List => {
                let count = self.count(body, 4)?;
                self.stream.push(XFILE_BLOCK_VIRTUAL)?;
                self.stream.follow_string(body, 0)?;
                if let Some(array) = self.array(body.at(8), count, 4)? {
                    for index in 0..count {
                        self.stream.push(XFILE_BLOCK_TEMP)?;
                        self.read(array.at(index * 4), Record::Menu, depth, true)?;
                        self.stream.pop()?;
                    }
                }
                self.stream.pop()?;
            }
            Record::Menu => {
                let count = self.count(body, 180)?;
                self.stream.push(XFILE_BLOCK_VIRTUAL)?;
                self.read(body, Record::MenuData, depth, false)?;
                self.window(body.at(4))?;
                let items = self.array(body.at(184), count, 4)?;
                if let Some(array) = items {
                    for index in 0..count {
                        self.read(array.at(index * 4), Record::Item, depth, false)?;
                    }
                }
                self.sink.menu(
                    self.stream,
                    MenuGeometry {
                        data: match self.stream.ptr_at(body, 0)? {
                            ZonePtr::Offset(p) => Some(self.stream.resolve_alias(p)),
                            _ => None,
                        },
                        window: body.at(4),
                        items,
                        item_count: count,
                    },
                )?;
                self.stream.pop()?;
            }
            Record::MenuData => {
                self.read(body.at(500), Record::Support, depth, true)?;
                for field in [28, 36, 32, 40] {
                    self.read(body.at(field), Record::Handlers, depth, false)?;
                }
                self.read(body.at(44), Record::Key, depth, false)?;
                self.read(body.at(48), Record::Statement, depth, true)?;
                self.stream.follow_string(body, 52)?;
                self.stream.follow_string(body, 56)?;
                for field in [76, 80, 84, 88, 92, 96] {
                    self.read(body.at(field), Record::Statement, depth, true)?;
                }
            }
            Record::Item => self.item(body, depth)?,
            Record::Support => {
                for (field, record, alias) in
                    [(0, Record::Statement, true), (8, Record::StaticDvar, false)]
                {
                    let count = self.count(body, field)?;
                    if let Some(array) = self.array(body.at(field + 4), count, 4)? {
                        for index in 0..count {
                            self.read(array.at(index * 4), record, depth, alias)?;
                        }
                    }
                }
                let count = self.count(body, 16)?;
                if let Some(array) = self.array(body.at(20), count, 4)? {
                    for index in 0..count {
                        self.stream.follow_string(array, index * 4)?;
                    }
                }
            }
            Record::Statement => {
                let count = self.count(body, 0)?;
                if let Some(array) = self.array(body.at(4), count, 12)? {
                    for index in 0..count {
                        let entry = array.at(index * 12);
                        if self.stream.u32_at(entry, 0)? == 1 {
                            match self.stream.u32_at(entry, 4)? {
                                2 => {
                                    self.stream.follow_string(entry, 8)?;
                                }
                                3 => self.read(entry.at(8), Record::Statement, depth, true)?,
                                _ => {}
                            }
                        }
                    }
                }
                self.read(body.at(8), Record::Support, depth, true)?;
            }
            Record::StaticDvar => {
                self.stream.follow_string(body, 4)?;
            }
            Record::Handlers => {
                let count = self.count(body, 0)?;
                if let Some(array) = self.array(body.at(4), count, 4)? {
                    for index in 0..count {
                        self.read(array.at(index * 4), Record::Event, depth, false)?;
                    }
                }
            }
            Record::Event => match self.stream.u8_at(body, 4)? {
                0 => {
                    self.stream.follow_string(body, 0)?;
                }
                1 => self.read(body, Record::Conditional, depth, false)?,
                2 => self.read(body, Record::Handlers, depth, false)?,
                3..=6 => self.read(body, Record::LocalVar, depth, false)?,
                value => return Err(StreamError::MenuEvent(value)),
            },
            Record::Conditional => {
                self.read(body.at(4), Record::Statement, depth, true)?;
                self.read(body, Record::Handlers, depth, false)?;
            }
            Record::LocalVar => {
                self.stream.follow_string(body, 0)?;
                self.read(body.at(4), Record::Statement, depth, true)?;
            }
            Record::Key => {
                let mut current = body;
                for _ in 0..16_384 {
                    self.read(current.at(4), Record::Handlers, depth, false)?;
                    if self.stream.u32_at(current, 8)? == 0 {
                        return Ok(());
                    }
                    let next = self.stream.alloc_load(4, 12)?;
                    self.stream.fixup_slot(current.at(8), next)?;
                    current = next;
                }
                return Err(StreamError::MenuCount(16_385));
            }
            Record::Animation => {
                self.stream.follow_string(body, 0)?;
                self.read(body.at(112), Record::Handlers, depth, false)?;
            }
            Record::ListBox => {
                self.read(body.at(308), Record::Handlers, depth, false)?;
                self.material(body.at(340))?;
            }
            Record::Multi => {
                for index in 0..64 {
                    self.stream.follow_string(body, index * 4)?;
                }
            }
            Record::Edit | Record::News | Record::Scroll | Record::Byte => {}
        }
        Ok(())
    }

    fn item(&mut self, body: Ptr, depth: usize) -> StreamResult<()> {
        self.window(body)?;
        self.stream.follow_string(body, 300)?;
        for field in (312..=344).step_by(4) {
            self.read(body.at(field), Record::Handlers, depth, false)?;
        }
        self.stream.follow_string(body, 348)?;
        self.stream.follow_string(body, 352)?;
        self.read(body.at(356), Record::Key, depth, false)?;
        self.stream.follow_string(body, 360)?;
        self.stream.follow_string(body, 364)?;
        self.stream.push(XFILE_BLOCK_TEMP)?;
        if self.stream.begin_body(body.at(372))? {
            load_snd_alias_list(self.stream, &mut self.sound_stats, self.sink)?;
        }
        self.stream.pop()?;
        let slot = body.at(396);
        match self.stream.i32_at(body, 256)? {
            6 => self.read(slot, Record::ListBox, depth, false)?,
            0 | 4 | 9 | 10 | 11 | 14 | 16 | 17 | 18 | 22 | 23 => {
                self.read(slot, Record::Edit, depth, false)?
            }
            12 => self.read(slot, Record::Multi, depth, false)?,
            13 => {
                self.stream.follow_string(slot, 0)?;
            }
            20 => self.read(slot, Record::News, depth, false)?,
            21 => self.read(slot, Record::Scroll, depth, false)?,
            1 | 2 | 3 | 5 | 7 | 8 | 15 | 19 => self.read(slot, Record::Byte, depth, false)?,
            _ => {}
        }
        let count = self.count(body, 400)?;
        if let Some(array) = self.array(body.at(404), count, 8)? {
            for index in 0..count {
                self.read(array.at(index * 8 + 4), Record::Statement, depth, true)?;
            }
        }
        for field in [408, 412, 416, 420] {
            self.read(body.at(field), Record::Statement, depth, true)?;
        }
        let count = self.count(body, 464)?;
        if let Some(array) = self.array(body.at(468), count, 4)? {
            for index in 0..count {
                self.read(array.at(index * 4), Record::Animation, depth, false)?;
            }
        }
        self.body(body.at(472), Record::Animation, depth)?;
        self.read(body.at(588), Record::Animation, depth, true)
    }
}

pub fn load_menu_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let root_kind = table.kind(stream, start)?;
    let kind = match root_kind {
        AssetType::MenuList => Record::List,
        AssetType::Menu => Record::Menu,
        _ => return Ok(MaterialWalkStats::default()),
    };
    let mut reader = Reader {
        stream,
        sink,
        stats: MaterialWalkStats::default(),
        sound_stats: SoundWalkStats::default(),
    };
    for index in start..table.count {
        if table.kind(reader.stream, index)? != root_kind {
            break;
        }
        reader.stream.push(XFILE_BLOCK_TEMP)?;
        reader.read(table.slot(index).unwrap(), kind, 0, true)?;
        reader.stream.pop()?;
        reader.stats.root_assets += 1;
    }
    Ok(reader.stats)
}
