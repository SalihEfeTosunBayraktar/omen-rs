use egui::{pos2, CursorIcon, Rect, ResizeDirection};

use omen_rs::ui::window_chrome::{
    detect_resize_direction, detect_resize_direction_with_top, resize_cursor_icon,
};

fn sample_viewport() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1120.0, 740.0))
}

#[test]
fn detects_all_eight_resize_directions() {
    let rect = sample_viewport();
    let margin = 5.0;

    assert_eq!(detect_resize_direction(pos2(560.0, 2.0), rect, margin), Some(ResizeDirection::North));
    assert_eq!(detect_resize_direction(pos2(560.0, 738.0), rect, margin), Some(ResizeDirection::South));
    assert_eq!(detect_resize_direction(pos2(2.0, 370.0), rect, margin), Some(ResizeDirection::West));
    assert_eq!(detect_resize_direction(pos2(1118.0, 370.0), rect, margin), Some(ResizeDirection::East));
    assert_eq!(detect_resize_direction(pos2(2.0, 2.0), rect, margin), Some(ResizeDirection::NorthWest));
    assert_eq!(detect_resize_direction(pos2(1118.0, 2.0), rect, margin), Some(ResizeDirection::NorthEast));
    assert_eq!(detect_resize_direction(pos2(2.0, 738.0), rect, margin), Some(ResizeDirection::SouthWest));
    assert_eq!(detect_resize_direction(pos2(1118.0, 738.0), rect, margin), Some(ResizeDirection::SouthEast));
}

#[test]
fn interior_and_outside_points_return_none() {
    let rect = sample_viewport();
    let margin = 5.0;

    assert_eq!(detect_resize_direction(pos2(560.0, 370.0), rect, margin), None);
    assert_eq!(detect_resize_direction(pos2(12.0, 12.0), rect, margin), None);
    assert_eq!(detect_resize_direction(pos2(-1.0, 370.0), rect, margin), None);
    assert_eq!(detect_resize_direction(pos2(1125.0, 370.0), rect, margin), None);
    assert_eq!(detect_resize_direction(pos2(2.0, 2.0), rect, 0.0), None);
}

#[test]
fn maximized_window_suppresses_all_resize_handles() {
    let rect = sample_viewport();

    for point in [
        pos2(1.0, 1.0),
        pos2(560.0, 1.0),
        pos2(1119.0, 1.0),
        pos2(1.0, 370.0),
        pos2(1119.0, 370.0),
        pos2(1.0, 739.0),
        pos2(560.0, 739.0),
        pos2(1119.0, 739.0),
    ] {
        assert_eq!(
            detect_resize_direction_with_top(point, rect, 5.0, 3.0, true),
            None
        );
    }
}

#[test]
fn top_margin_guard_preserves_window_control_buttons() {
    let rect = sample_viewport();
    // 2px from top triggers North resize; 4px down stays clear for titlebar controls
    assert_eq!(
        detect_resize_direction_with_top(pos2(1060.0, 2.0), rect, 5.0, 3.0, false),
        Some(ResizeDirection::North)
    );
    assert_eq!(
        detect_resize_direction_with_top(pos2(1060.0, 4.0), rect, 5.0, 3.0, false),
        None
    );
    // Top-right corner within 3px top and 5px right triggers NorthEast
    assert_eq!(
        detect_resize_direction_with_top(pos2(1117.0, 2.0), rect, 5.0, 3.0, false),
        Some(ResizeDirection::NorthEast)
    );
    // Close button center (inset from both top and right edges) never triggers resize
    assert_eq!(
        detect_resize_direction_with_top(pos2(1090.0, 24.0), rect, 5.0, 3.0, false),
        None
    );
}

#[test]
fn maps_all_eight_directions_to_matching_cursor_icons() {
    assert_eq!(resize_cursor_icon(ResizeDirection::North), CursorIcon::ResizeVertical);
    assert_eq!(resize_cursor_icon(ResizeDirection::South), CursorIcon::ResizeVertical);
    assert_eq!(resize_cursor_icon(ResizeDirection::East), CursorIcon::ResizeHorizontal);
    assert_eq!(resize_cursor_icon(ResizeDirection::West), CursorIcon::ResizeHorizontal);
    assert_eq!(resize_cursor_icon(ResizeDirection::NorthWest), CursorIcon::ResizeNwSe);
    assert_eq!(resize_cursor_icon(ResizeDirection::SouthEast), CursorIcon::ResizeNwSe);
    assert_eq!(resize_cursor_icon(ResizeDirection::NorthEast), CursorIcon::ResizeNeSw);
    assert_eq!(resize_cursor_icon(ResizeDirection::SouthWest), CursorIcon::ResizeNeSw);
}
