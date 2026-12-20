//! Geometry for the hover-only Windows lyric input layer, independent of Win32.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Click {
    Drag,
    Previous,
    Play,
    Next,
    Close,
}

#[derive(Clone, Copy)]
pub(super) struct Button {
    pub bounds: [i32; 4],
    pub action: Click,
    pub title: &'static str,
}

pub(super) const WIDTH: i32 = 640;
pub(super) const HEIGHT: i32 = 128;
// Both rows, not just the letter strokes. Top/bottom chrome remain independent.
pub(super) const DRAG_BODY: [i32; 4] = [11, 27, WIDTH - 11, 96];
pub(super) const BUTTONS: [Button; 5] = [
    Button {
        bounds: [12, 3, 114, 25],
        action: Click::Drag,
        title: "✥ 拖动悬浮歌词",
    },
    Button {
        bounds: [WIDTH - 36, 3, WIDTH - 12, 25],
        action: Click::Close,
        title: "×",
    },
    Button {
        bounds: [WIDTH / 2 - 49, 99, WIDTH / 2 - 17, 124],
        action: Click::Previous,
        title: "▏◀",
    },
    Button {
        bounds: [WIDTH / 2 - 16, 99, WIDTH / 2 + 16, 124],
        action: Click::Play,
        title: "▶",
    },
    Button {
        bounds: [WIDTH / 2 + 17, 99, WIDTH / 2 + 49, 124],
        action: Click::Next,
        title: "▶▏",
    },
];

pub(super) fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi.max(96) as i32 + 48) / 96
}
pub(super) fn rect(logical: [i32; 4], dpi: u32) -> [i32; 4] {
    logical.map(|value| scale(value, dpi))
}
pub(super) fn contains([left, top, right, bottom]: [i32; 4], [x, y]: [i32; 2]) -> bool {
    left <= x && x < right && top <= y && y < bottom
}
pub(super) fn relative([x, y]: [i32; 2], [origin_x, origin_y]: [i32; 2]) -> [i32; 2] {
    [x - origin_x, y - origin_y]
}
// Coordinates and drag anchors are always in physical desktop pixels, including
// monitors with negative origins. Re-use the initial anchor across all moves.
pub(super) fn drag_origin(pointer: [i32; 2], anchor: [i32; 2]) -> [i32; 2] {
    relative(pointer, anchor)
}
pub(super) fn target(point: [i32; 2], dpi: u32, hovered: bool) -> Option<Click> {
    if !hovered {
        return None;
    }
    BUTTONS
        .into_iter()
        .find(|button| contains(rect(button.bounds, dpi), point))
        .map(|button| button.action)
        .or_else(|| contains(rect(DRAG_BODY, dpi), point).then_some(Click::Drag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_has_no_targets_even_over_letters_or_close() {
        for point in [[24, 12], [200, 58], [615, 16], [320, 110]] {
            assert_eq!(target(point, 96, false), None);
        }
    }

    #[test]
    fn hovered_lyric_body_and_grip_drag_without_capturing_blank_margin_or_buttons() {
        for point in [[50, 11], [12, 28], [350, 55], [500, 79], [628, 95]] {
            assert_eq!(target(point, 96, true), Some(Click::Drag));
        }
        for point in [
            [1, 0],
            [9, 52],
            [100, 100],
            [629, 95],
            [640, 80],
            [300, 128],
        ] {
            assert_eq!(target(point, 96, true), None);
        }
        assert_eq!(target([615, 10], 96, true), Some(Click::Close));
        assert_eq!(target([280, 111], 96, true), Some(Click::Previous));
        assert_eq!(target([320, 111], 96, true), Some(Click::Play));
        assert_eq!(target([360, 111], 96, true), Some(Click::Next));
    }

    #[test]
    fn same_physical_offset_survives_outside_and_negative_desktop_coordinates() {
        let original = [-1080, 400];
        let pressed = [-656, 458];
        let anchor = relative(pressed, original);
        assert_eq!(anchor, [424, 58]);
        assert_eq!(target(anchor, 96, true), Some(Click::Drag));
        assert_eq!(drag_origin(pressed, anchor), original);
        assert_eq!(drag_origin([220, -120], anchor), [-204, -178]);
        assert_eq!(drag_origin([900, 490], anchor), [476, 432]);
    }

    #[test]
    fn high_dpi_alpha_geometry_and_target_boundaries_are_identical() {
        assert_eq!(scale(32, 144), 48);
        assert_eq!(scale(WIDTH, 192), 2 * WIDTH);
        let [left, top, right, bottom] = rect(DRAG_BODY, 144);
        assert_eq!(target([left, top], 144, true), Some(Click::Drag));
        assert_eq!(
            target([right - 1, bottom - 1], 144, true),
            Some(Click::Drag)
        );
        assert_eq!(target([right, bottom - 1], 144, true), None);
    }
}
