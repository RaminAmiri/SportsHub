use super::*;

fn label(p: &Painter, at: Pos2, value: &str, size: f32, width: f32, bold: bool, color: Color32) {
    let family = if bold {
        FontFamily::Name("Display".into())
    } else {
        FontFamily::Proportional
    };
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        value.into(),
        FontId::new(size, family),
        color,
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = if bold { 2 } else { 1 };
    job.wrap.break_anywhere = false;
    job.halign = Align::Center;
    let gal = p.layout_job(job);
    p.galley(at - vec2(0., gal.size().y * 0.5), gal, color);
}

impl App {
    pub(super) fn update_watch(&mut self) {
        if let Some((g, _)) = self.dialog.clone() {
            self.open(&g);
        }
    }
    pub(super) fn matchday(&mut self, ui: &mut Ui, g: &Game, watch: bool) {
        let screen = ui.ctx().screen_rect();
        let w = (screen.width() - 32.).min(920.);
        let h = (screen.height() - 32.).min(if w < 580. { 420. } else { 500. });
        ui.set_width(w);
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let p = ui.painter_at(r);
        let point = |x: f32, y: f32| r.min + vec2(w * x, h * y);
        let accent = self.accent();
        let white = Color32::WHITE;
        let muted = Color32::from_gray(206);
        let scale = (w / 810.).clamp(0.72, 1.1).min((h / 454.).max(0.62));
        p.rect_filled(r, 12, self.base());
        // A soft wash behind each badge fades to the dark centre.
        for x in [0.12, 0.88] {
            let mut mesh = Mesh::default();
            let tint = |a| Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a);
            mesh.colored_vertex(point(x, 0.41), tint(22));
            for i in 0..=64u32 {
                let angle = i as f32 * std::f32::consts::TAU / 64.;
                mesh.colored_vertex(
                    point(x + angle.cos() * 0.41, 0.41 + angle.sin() * 0.405),
                    tint(0),
                );
                if i > 0 {
                    mesh.add_triangle(0, i, i + 1);
                }
            }
            p.add(Shape::mesh(mesh));
        }
        if let Some(url) = self.leagues.get(&g.l).cloned() {
            let px = 320;
            if let Some(Some((tex, _))) = self.logos.get(&(url.clone(), px)) {
                let v = tex.size_vec2();
                let sz = v * (h * 0.68).min(w * 0.66) / v.max_elem();
                p.image(
                    tex.id(),
                    Rect::from_center_size(point(0.5, 0.465), sz),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::from_white_alpha(6),
                );
            } else {
                self.preload(&url, px);
            }
        }
        p.rect_stroke(
            r,
            12,
            Stroke::new(1_f32, Color32::from_white_alpha(40)),
            StrokeKind::Inside,
        );
        let close = Rect::from_center_size(r.right_top() + vec2(-25., 25.), Vec2::splat(32.));
        let hit = ui.interact(close, ui.id().with("close-match"), Sense::click());
        p.circle_filled(
            close.center(),
            15.,
            Color32::from_white_alpha(if hit.hovered() { 42 } else { 15 }),
        );
        for d in [-1., 1.] {
            let v = vec2(5., 5. * d);
            p.line_segment(
                [close.center() - v, close.center() + v],
                Stroke::new(1.6_f32, white),
            );
        }
        if hit
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Close")
            .clicked()
        {
            self.dialog = None;
        }
        let league = LEAGUES[g.l].0.to_uppercase();
        label(
            &p,
            point(0.5, 0.106),
            &league,
            18. * scale,
            w - 104.,
            true,
            accent,
        );
        let cy = if watch { 0.401 } else { 0.43 };
        let logo = (w * 0.19).min(h * 0.292);
        for (x, t) in [(0.206, &g.a), (0.794, &g.b)] {
            let center = point(x, cy);
            let px = physical_size(logo, ui.ctx().pixels_per_point());
            if !matches!(self.logos.get(&(t.logo.clone(), px)), Some(Some(_))) {
                p.circle_filled(center, logo * 0.48, Color32::from_white_alpha(14));
                let code: String = t
                    .name
                    .split_whitespace()
                    .filter_map(|s| s.chars().next())
                    .take(3)
                    .collect();
                label(&p, center, &code, logo * 0.33, logo, true, white);
            }
            self.logo(ui, t, center, logo);
            if !self.hide && !t.record.is_empty() {
                ui.interact(
                    Rect::from_center_size(center, Vec2::splat(logo)),
                    ui.id().with(x.to_bits()),
                    Sense::hover(),
                )
                .on_hover_text(format!("{}  ·  {}", t.name, t.record));
            }
            label(
                &p,
                point(x, cy + (logo * 0.5 + 34. * scale) / h),
                &t.name,
                22. * scale,
                w * 0.35,
                true,
                white,
            );
        }
        let score = g.score(self.hide);
        let sz = (w * 0.47 / score.chars().count().max(1) as f32).min(68. * scale);
        label(&p, point(0.5, cy), &score, sz, w * 0.34, true, white);
        let state = match g.state {
            1 => "LIVE",
            2 => "FINAL",
            _ => "LOCAL TIME",
        };
        label(
            &p,
            point(0.5, cy - 0.135),
            state,
            14. * scale,
            w * 0.33,
            true,
            if g.state == 1 {
                style::rgb(0xff6767)
            } else {
                accent
            },
        );
        if g.state == 1 && !self.hide {
            label(
                &p,
                point(0.5, cy + 0.125),
                &g.status,
                15. * scale,
                w * 0.32,
                false,
                muted,
            );
        }
        let y = if watch { 0.77 } else { 0.83 };
        let date = g.start.format("%A, %d %B %Y").to_string();
        label(&p, point(0.5, y), &date, 19. * scale, w * 0.92, true, white);
        if !g.venue.is_empty() {
            label(
                &p,
                point(0.5, y + 0.068),
                &g.venue,
                16. * scale,
                w * 0.92,
                false,
                muted,
            );
        }
        if watch {
            let btn =
                Rect::from_center_size(point(0.5, 0.93), vec2(160. * scale, (h * 0.096).min(42.)));
            if ui
                .put(
                    btn,
                    Button::new(RichText::new("Watch").strong().color(self.base()))
                        .fill(accent)
                        .corner_radius(24),
                )
                .clicked()
            {
                let hits = self.matches(g);
                if let Some(&id) = hits.first() {
                    self.play(id, &hits);
                }
            }
        }
    }
}
