//! Start menu keyboard navigation and app/pin activation.

use super::*;
use super::layout::{pin_tile_rect, start_vp_h};
use super::rename::{cancel_group_rename};
use super::layout::{recent_horizontal, visible_pin_count};

pub(in crate::fly) fn move_start_sel(w: i32, wp: usize) -> bool {
    // Win7: single-column linear list — Down/Up/Left/Right all move by one row.
    if style() == i18n::style::Style::Win7 {
        let (_, total) = win7_rows();
        if total == 0 {
            return false;
        }
        let cur = SEL.get().min(total - 1);
        let down = wp == VK_DOWN as usize || wp == VK_RIGHT as usize;
        let up = wp == VK_UP as usize || wp == VK_LEFT as usize;
        if !down && !up {
            return false;
        }
        let next = if down { (cur + 1).min(total - 1) } else { cur.saturating_sub(1) };
        SEL.set(next);
        // Scroll to keep the selected row in view (logical px; the list ends at the real panel height).
        let (_, h) = size(Kind::Start);
        let avail = win7::rows_avail(h);
        let row_top = win7::TOP_MARGIN + next as i32 * win7::ROW_H;
        let row_bottom = row_top + win7::ROW_H;
        let sy = SCROLL_Y.get();
        let vp_top = win7::TOP_MARGIN + sy;
        let vp_bottom = vp_top + avail;
        let mut next_sy = sy;
        if row_top < vp_top {
            next_sy = (row_top - win7::TOP_MARGIN).max(0);
        } else if row_bottom > vp_bottom {
            next_sy = (row_bottom - avail - win7::TOP_MARGIN).max(0);
        }
        SCROLL_Y.set(next_sy.clamp(0, win7::max_scroll(h, total)));
        return true;
    }
    let layout = start_layout(w);
    let total = layout.pin_count + layout.app_count;
    if total == 0 {
        return false;
    }
    let cur = SEL.get().min(total - 1);
    let in_pin = cur < layout.pin_count;
    let is_lr = wp == VK_LEFT as usize || wp == VK_RIGHT as usize;
    let in_recent = !in_pin && cur - layout.pin_count < layout.recent_count;
    let horizontal_keys = in_pin || if in_recent { layout.horizontal_recent } else { layout.all_grid };
    if is_lr && !horizontal_keys {
        return false;
    }
    let next = if in_recent && is_lr {
        recent_horizontal(cur, layout.pin_count, layout.recent_count, wp == VK_RIGHT as usize)
    } else if layout.recent_count > 0 && !is_lr {
        let rects = layout.nodes.iter().filter_map(|n| match *n {
            StartNode::PinTile { idx, left, top, right, .. } => Some((idx, left + right, top)),
            StartNode::AppRow { idx, left, top, right, .. } => Some((layout.pin_count + idx, left + right, top)),
            _ => None,
        });
        let (_, x, y) = rects.clone().find(|r| r.0 == cur).unwrap_or((cur, 0, 0));
        let down = wp == VK_DOWN as usize;
        rects.filter(|r| if down { r.2 > y } else { r.2 < y })
            .min_by_key(|r| (r.2.abs_diff(y), r.1.abs_diff(x)))
            .map_or(cur, |r| r.0)
    } else if in_pin {
        match wp as u16 {
            VK_LEFT => cur.saturating_sub(1),
            VK_RIGHT => (cur + 1).min(total - 1),
            VK_UP => cur.saturating_sub(GRID_COLS),
            VK_DOWN => {
                if cur + GRID_COLS < layout.pin_count {
                    cur + GRID_COLS
                } else if cur / GRID_COLS < (layout.pin_count - 1) / GRID_COLS {
                    layout.pin_count - 1
                } else if layout.app_count > 0 {
                    if layout.all_grid {
                        layout.pin_count + (cur % GRID_COLS).min(layout.app_count - 1)
                    } else {
                        layout.pin_count
                    }
                } else {
                    cur
                }
            }
            _ => cur,
        }
    } else {
        let ai = cur - layout.pin_count;
        if layout.all_grid {
            match wp as u16 {
                VK_LEFT => cur.saturating_sub(1),
                VK_RIGHT => (cur + 1).min(total - 1),
                VK_DOWN => (cur + GRID_COLS).min(total - 1),
                VK_UP => {
                    if ai >= GRID_COLS {
                        cur - GRID_COLS
                    } else if layout.pin_count > 0 {
                        let last_row_start = ((layout.pin_count - 1) / GRID_COLS) * GRID_COLS;
                        (last_row_start + ai).min(layout.pin_count - 1)
                    } else {
                        0
                    }
                }
                _ => cur,
            }
        } else {
            match wp as u16 {
                VK_DOWN => (cur + 1).min(total - 1),
                VK_UP => cur.saturating_sub(1),
                _ => cur,
            }
        }
    };
    SEL.set(next);
    let bounds = layout.nodes.iter().find_map(|n| match *n {
        StartNode::PinTile { idx, top, bottom, .. } if next < layout.pin_count && idx == next => Some((top, bottom)),
        StartNode::AppRow { idx, top, bottom, .. } if next >= layout.pin_count && idx == next - layout.pin_count => Some((top, bottom)),
        _ => None,
    });
    if let Some((top, bottom)) = bounds {
        let vp_h = start_vp_h();
        let mut sy = SCROLL_Y.get();
        if next == 0 {
            sy = 0;
        } else if top < sy {
            sy = top;
        } else if bottom > sy + vp_h {
            sy = bottom - vp_h;
        }
        SCROLL_Y.set(sy.clamp(0, max_scroll_y(layout.content_h)));
    }
    true
}

// Windows-style Start numbers pins and filtered apps together for both Enter keys.
fn selected_row(sel: usize, pins: usize) -> Act {
    if sel < pins { Act::PinItem(sel) } else { Act::App(sel - pins) }
}

pub(in crate::fly) fn start_sel_target() -> Option<Act> {
    if style() == i18n::style::Style::Win7 {
        let (pins, total) = win7_rows();
        return Some(selected_row(SEL.get().min(total.checked_sub(1)?), pins));
    }
    let pins = visible_pin_count(QUERY.with_borrow(|q| q.is_empty()));
    Some(selected_row(SEL.get(), pins))
}

pub(in crate::fly) unsafe fn activate_start_sel(w: i32) -> bool {
    match start_sel_target() {
        Some(Act::PinItem(i)) => activate_pin_item(w, i),
        Some(Act::App(i)) => launch(i),
        _ => false,
    }
}

pub(in crate::fly) fn app_name_for_path(apps: &[AppEntry], path: &str) -> String {
    if let Some(a) = apps.iter().find(|a| a.path_str.eq_ignore_ascii_case(path)) {
        return a.name.clone();
    }
    let stem = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy().to_string();
    stem.chars().take(1).flat_map(char::to_uppercase).chain(stem.chars().skip(1)).collect()
}

pub(in crate::fly) unsafe fn launch_path(path: &str) {
    let store_name = lock_apps().iter().find(|a| a.path_str.eq_ignore_ascii_case(path) && a.is_store).map(|a| a.name.clone());
    if let Some(name) = store_name {
        bump_name(&name);
    }
    open(&wide(path));
}

pub(super) unsafe fn activate_pin_item(w: i32, idx: usize) -> bool {
    let item = lock_pins().items.get(idx).cloned();
    match item {
        Some(crate::start_pins::StartItem::App(path)) => {
            launch_path(&path);
            true
        }
        Some(crate::start_pins::StartItem::Group { .. }) => {
            let from = if style() == i18n::style::Style::Win7 {
                win7::left_row(idx, SCROLL_Y.get())
            } else {
                pin_tile_rect(w, idx).unwrap_or_else(|| r(w / 2 - 44, list_y(), w / 2 + 44, list_y() + PIN_H))
            };
            open_pin_group_at(idx, from);
            false
        }
        None => false,
    }
}

/// Opens the Pinned Group card for pin `idx`, growing from `from` (the clicked tile or row). Shared by every style
/// that can open a group card, including Win7, where the card grows out of the group's left-column row.
pub(in crate::fly) unsafe fn open_pin_group_at(idx: usize, from: RECT) {
    OPEN_PIN_GROUP.set(Some(OpenPinGroup { idx, from, t0: std::time::Instant::now(), scroll_row: 0, sel: 0 }));
    cancel_group_rename(FH.get());
}

#[test]
fn enter_counts_only_visible_pins_before_app_rows() {
    assert!(matches!(selected_row(0, 4), Act::PinItem(0)));
    assert!(matches!(selected_row(3, 4), Act::PinItem(3)));
    assert!(matches!(selected_row(4, 4), Act::App(0)));
    assert!(matches!(selected_row(6, 4), Act::App(2)));
    assert!(matches!(selected_row(2, 0), Act::App(2)));
}
