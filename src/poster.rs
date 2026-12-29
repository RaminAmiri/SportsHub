use super::*;

pub(super) const CREST: f32 = 53.;

#[derive(Clone, Default)]
pub(super) struct Change {
    current: String,
    previous: String,
    start: Option<f64>,
}

impl Change {
    fn update(&mut self, value: &str, now: f64) {
        if value != self.current {
            self.previous = std::mem::replace(&mut self.current, value.to_owned());
            self.start = (!self.previous.is_empty() && !value.is_empty()).then_some(now);
        }
    }
    fn remaining(&self, now: f64, seconds: f64) -> f32 {
        self.start
            .map_or(0., |s| (1. - (now - s) / seconds).clamp(0., 1.) as f32)
    }
    pub(super) fn pulse(&self, now: f64) -> f32 {
        let t = 1. - self.remaining(now, 0.78);
        (std::f32::consts::PI * t).sin().max(0.) * (1. - t) * 1.6
    }
    pub(super) fn roll(
        &self,
        p: &Painter,
        center: Pos2,
        width: f32,
        size: f32,
        accent: Color32,
        now: f64,
    ) {
        let t = self.remaining(now, 0.34);
        let dy = size * 1.3;
        let p = p.with_clip_rect(Rect::from_center_size(center, vec2(width, dy)));
        let font = FontId::new(size, FontFamily::Name("Score".into()));
        let offset = t * t * (3. - 2. * t);
        if t > 0. {
            p.text(
                center - vec2(0., dy * (1. - offset)),
                Align2::CENTER_CENTER,
                &self.previous,
                font.clone(),
                Color32::WHITE.gamma_multiply(t),
            );
        }
        p.text(
            center + vec2(0., dy * offset),
            Align2::CENTER_CENTER,
            &self.current,
            font,
            Color32::WHITE
                .lerp_to_gamma(accent, self.pulse(now))
                .gamma_multiply(1. - offset),
        );
    }
}

pub(super) fn changes(ui: &Ui, g: &Game, visible: bool, now: f64) -> [Change; 2] {
    let id = Id::new(("poster-score", g.l, &g.id, g.start.timestamp()));
    if !visible {
        ui.data_mut(|d| d.remove::<[Change; 2]>(id));
        return Default::default();
    }
    let state = ui.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<[Change; 2]>(id);
        s[0].update(&g.a.score, now);
        s[1].update(&g.b.score, now);
        s.clone()
    });
    if state.iter().any(|s| s.remaining(now, 0.78) > 0.) {
        ui.ctx().request_repaint();
    }
    state
}

// A soft elliptical light with a transparent edge. Keep all vertices within the card.
pub(super) fn light(p: &Painter, center: Pos2, radius: Vec2, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..=24 {
        let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / 24.);
        mesh.colored_vertex(center + dir * radius, Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}

pub(super) fn hover_lift(t: f32) -> f32 {
    let u = t - 1.;
    1. + 2.3 * u * u * u + 1.3 * u * u
}

#[test]
fn only_changed_side_rolls() {
    let mut sides = [Change::default(), Change::default()];
    for s in &mut sides {
        s.update("0", 0.);
        assert_eq!(s.pulse(0.1), 0.);
    }
    sides[1].update("1", 1.);
    sides[1].update("1", 1.1);
    assert_eq!(sides[1].previous, "0");
    assert!(sides[1].pulse(1.2) > 0.5);
    assert_eq!(sides[0].pulse(1.2), 0.);
    assert_eq!(sides[1].remaining(1.8, 0.78), 0.);
    sides[1].update("", 2.);
    assert!(sides[1].start.is_none());
}

#[test]
fn hover_stays_inside_shelf_spacing() {
    assert!(hover_lift(0.).abs() < 0.001);
    assert_eq!(hover_lift(1.), 1.);
    for i in 0..=100 {
        assert!(hover_lift(i as f32 / 100.) <= 1.07);
    }
}
