//! World at War UI menus: COD4's with an `onFocus` script on menus, an
//! `onListboxSelectionChange` on items and two more listbox materials.
//! Only walked, so the stream reaches the assets after them in `common_mp`.

use super::{AssetLinkSink, always_array, asset_header, asset_ptr_at, count_i32, follow_name};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, ZoneStream};

const MENU_LIST: usize = 12;
const MENU_DEF: usize = 288;
const ITEM_DEF: usize = 376;
const ITEM_KEY_HANDLER: usize = 12;
const EXPRESSION_ENTRY: usize = 12;
const LIST_BOX_DEF: usize = 364;
const EDIT_FIELD_DEF: usize = 32;
const MULTI_DEF: usize = 392;

const EET_OPERAND: i32 = 1;
const VAL_STRING: i32 = 2;

const ITEM_TYPE_LISTBOX: i32 = 6;
const ITEM_TYPE_MULTI: i32 = 12;
const ITEM_TYPE_DVARENUM: i32 = 13;
const EDIT_FIELD_TYPES: [i32; 9] = [0, 4, 9, 10, 11, 14, 16, 17, 18];

pub(super) fn load_menu_list(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, MENU_LIST)?;
    follow_name(s, p, 0)?;
    let count = count_i32(s, p, 4)?;
    if let Some(arr) = always_array(s, p.at(8), 4, 4 * count)? {
        for i in 0..count {
            asset_ptr_at(s, links, AssetType::Menu, arr.at(4 * i))?;
        }
    }
    s.pop()
}

pub(super) fn load_menu(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, MENU_DEF)?;
    load_window(s, links, p)?;
    for field in [156, 196, 200, 204, 208] {
        follow_name(s, p, field)?;
    }
    load_key_handler(s, p.at(212))?;
    load_statement(s, p.at(216))?;
    follow_name(s, p, 224)?;
    follow_name(s, p, 228)?;
    load_statement(s, p.at(268))?;
    load_statement(s, p.at(276))?;
    let items = count_i32(s, p, 164)?;
    if let Some(arr) = always_array(s, p.at(284), 4, 4 * items)? {
        for i in 0..items {
            if let Some(item) = always_array(s, arr.at(4 * i), 4, ITEM_DEF)? {
                load_item(s, links, item)?;
            }
        }
    }
    s.pop()
}

fn load_window(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink, w: Ptr) -> Result<()> {
    follow_name(s, w, 0)?;
    follow_name(s, w, 52)?;
    asset_ptr_at(s, links, AssetType::Material, w.at(152))
}

fn load_key_handler(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<()> {
    let mut slot = slot;
    while let Some(handler) = always_array(s, slot, 4, ITEM_KEY_HANDLER)? {
        follow_name(s, handler, 4)?;
        slot = handler.at(8);
    }
    Ok(())
}

/// An embedded `statement_s`: a count and an array of entry pointers.
fn load_statement(s: &mut ZoneStream<'_>, statement: Ptr) -> Result<()> {
    let n = count_i32(s, statement, 0)?;
    if let Some(arr) = always_array(s, statement.at(4), 4, 4 * n)? {
        for i in 0..n {
            if let Some(entry) = always_array(s, arr.at(4 * i), 4, EXPRESSION_ENTRY)? {
                if s.i32_at(entry, 0)? == EET_OPERAND && s.i32_at(entry, 4)? == VAL_STRING {
                    follow_name(s, entry, 8)?;
                }
            }
        }
    }
    Ok(())
}

fn load_item(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink, item: Ptr) -> Result<()> {
    load_window(s, links, item)?;
    follow_name(s, item, 224)?;
    for field in (236..=276).step_by(4) {
        follow_name(s, item, field)?;
    }
    load_key_handler(s, item.at(280))?;
    follow_name(s, item, 284)?;
    asset_ptr_at(s, links, AssetType::Sound, item.at(292))?;

    let ty = s.i32_at(item, 180)?;
    let data = item.at(304);
    if ty == ITEM_TYPE_LISTBOX {
        if let Some(list) = always_array(s, data, 4, LIST_BOX_DEF)? {
            follow_name(s, list, 288)?;
            for field in [352, 356, 360] {
                asset_ptr_at(s, links, AssetType::Material, list.at(field))?;
            }
        }
    } else if EDIT_FIELD_TYPES.contains(&ty) {
        always_array(s, data, 4, EDIT_FIELD_DEF)?;
    } else if ty == ITEM_TYPE_MULTI {
        if let Some(multi) = always_array(s, data, 4, MULTI_DEF)? {
            for i in 0..64 {
                follow_name(s, multi, 4 * i)?;
            }
        }
    } else if ty == ITEM_TYPE_DVARENUM {
        follow_name(s, item, 304)?;
    }

    for field in (312..=368).step_by(8) {
        load_statement(s, item.at(field))?;
    }
    Ok(())
}
