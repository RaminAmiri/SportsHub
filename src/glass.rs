use super::*;

pub(super) fn glass() -> Frame {
    Frame::NONE
        .inner_margin(12)
        .corner_radius(12)
        .fill(Color32::from_white_alpha(8))
        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(17)))
}
