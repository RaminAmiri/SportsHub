use super::*;

impl Live {
    pub(super) fn loading(&self) -> bool {
        !self.exhausted && (self.progress.is_none() || self.texture.is_none())
    }
}

fn caption(p: &Painter, center: Pos2, label: &str, width: f32, size: f32, color: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        label.into(),
        FontId::new(size, FontFamily::Name("Display".into())),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley((center - galley.size() * 0.5).round(), galley, color);
}

impl App {
    pub(crate) fn set_match(&mut self, g: &Game) {
        self.live.fixture = Some((LEAGUES[g.l].0.into(), g.title()));
        self.live.teams = if g.b.name.is_empty() {
            None
        } else {
            Some(std::sync::Arc::new([g.a.clone(), g.b.clone()]))
        };
    }

    pub(super) fn match_intro(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        let c = r.center();
        let scale = (r.width() / 800.).min(r.height() / 470.).clamp(0.43, 1.3);
        let accent = self.accent();
        let elapsed = self.started.elapsed().as_secs_f32();
        let phase = (elapsed * 0.65).fract();
        let rise = 1. - (1. - (elapsed / 0.35).min(1.)).powi(3);
        // Low contrast light pools behind each crest, drawn as a single mesh.
        let mut mesh = Mesh::default();
        const N: u32 = 32;
        for j in 0..=N {
            for i in 0..=N {
                let pos = r.min + r.size() * vec2(i as f32, j as f32) / N as f32;
                let d = (pos - c) / scale;
                let glow = (-((d.x.abs() - 190.).powi(2) + d.y.powi(2)) / 48000.).exp();
                let rgb = |base: f32, tint: u8| (base + glow * tint as f32 * 0.115) as u8;
                mesh.colored_vertex(
                    pos,
                    Color32::from_rgb(
                        rgb(6., accent.r()),
                        rgb(9., accent.g()),
                        rgb(14., accent.b()),
                    ),
                );
                if j > 0 && i > 0 {
                    let k = j * (N + 1) + i;
                    mesh.add_triangle(k - N - 2, k - N - 1, k);
                    mesh.add_triangle(k - N - 2, k, k - 1);
                }
            }
        }
        p.add(Shape::mesh(mesh));
        let (league, title) = self
            .live
            .fixture
            .as_ref()
            .map(|(l, t)| (l.as_str(), t.as_str()))
            .unwrap_or(("SportsHub", self.playing.as_str()));
        let middle = c - vec2(0., 14. * scale);
        let label = if self.live.retries > 0 {
            "RECONNECTING".into()
        } else {
            league.to_uppercase()
        };
        caption(
            p,
            c - vec2(0., 145. * scale),
            &label,
            r.width() * 0.62,
            (14. * scale).max(11.),
            accent,
        );
        if let Some(teams) = self.live.teams.as_ref() {
            let teams = teams.clone();
            for (team, dir) in teams.iter().zip([-1., 1.]) {
                let center = middle + vec2(dir * (202. + 18. * (1. - rise)) * scale, 0.);
                let size = 110. * scale;
                let pixels = physical_size(size, ui.ctx().pixels_per_point());
                let ready = self
                    .logos
                    .get(&(team.logo.clone(), pixels))
                    .is_some_and(Option::is_some);
                if !ready {
                    self.preload(&team.logo, pixels);
                    let small = physical_size(poster::CREST, ui.ctx().pixels_per_point());
                    if let Some(Some((texture, _, _))) = self.logos.get(&(team.logo.clone(), small))
                    {
                        let dim = texture.size_vec2();
                        p.image(
                            texture.id(),
                            Rect::from_center_size(center, dim * (size / dim.max_elem())),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    } else {
                        let initials: String = team
                            .name
                            .split_whitespace()
                            .filter_map(|w| w.chars().next())
                            .take(2)
                            .collect();
                        p.circle_filled(center, size / 2., accent.gamma_multiply(0.10));
                        caption(p, center, &initials, size, 36. * scale, accent);
                    }
                } else {
                    self.logo(ui, team, center, size);
                }
                let width = (r.width() * 0.45).min(360. * scale);
                let name = if width < 200.
                    && teams.iter().any(|t| t.name.chars().count() > 15)
                    && teams.iter().all(|t| !t.code.is_empty())
                {
                    &team.code
                } else {
                    &team.name
                };
                caption(
                    p,
                    center + vec2(0., 96. * scale),
                    name,
                    width,
                    (22. * scale).max(12.),
                    Color32::WHITE,
                );
            }
            caption(
                p,
                middle,
                "VS",
                80. * scale,
                (17. * scale).max(11.),
                Color32::WHITE,
            );
        } else {
            style::logo(
                ui,
                Rect::from_center_size(middle, Vec2::splat(68. * scale)),
                self.mark,
            );
            caption(
                p,
                c + vec2(0., 80. * scale),
                title,
                r.width() * 0.8,
                (22. * scale).max(13.),
                Color32::WHITE,
            );
        }
        if self.live.retries > 0 || self.live.index > 0 {
            caption(
                p,
                pos2(c.x, r.bottom() - 32.),
                if self.live.retries > 0 {
                    "Reconnecting…"
                } else {
                    "Trying another source…"
                },
                r.width() - 24.,
                14.,
                Color32::WHITE,
            );
        }
        // A travelling arc indicates activity without suggesting a measured percentage.
        let radius = if self.live.teams.is_some() { 34. } else { 50. } * scale;
        p.circle_stroke(
            middle,
            radius,
            Stroke::new(2_f32, accent.gamma_multiply(0.18)),
        );
        let tau = std::f32::consts::TAU;
        let sweep = 0.13 + 0.25 * (1. - (phase * tau).cos());
        let arc = (0..=48)
            .map(|i| middle + Vec2::angled(tau * (phase + sweep * (i as f32 / 48. - 0.5))) * radius)
            .collect();
        p.add(Shape::line(arc, Stroke::new(2.4_f32, accent)));
        ui.ctx().request_repaint_after(Duration::from_millis(20));
    }
}

#[test]
fn loading_yields_to_failure() {
    let mut live = Live::default();
    assert!(live.loading());
    live.progress = Some(0.);
    assert!(live.loading());
    live.exhausted = true;
    assert!(!live.loading());
}
