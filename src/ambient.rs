use super::*;

const BLENDS: [(&str, [u32; 3]); 8] = [
    ("Aurora", [0x00ccb5, 0x3578ff, 0x9957ff]),
    ("Sunset", [0xff9736, 0xff426d, 0x9542e8]),
    ("Lagoon", [0x028edd, 0x00d2d6, 0x52dd85]),
    ("Orchid", [0xf252be, 0x8244ff, 0x485de8]),
    ("Ember", [0xff492d, 0xea8e16, 0xc02d51]),
    ("Midnight", [0x313f9c, 0x1c1751, 0x7351aa]),
    ("Graphite", [0x666b72, 0x27282c, 0x777980]),
    ("Ocean", [0x004acf, 0x085c89, 0x12cacc]),
];
const SPEEDS: [(&str, f32); 4] = [
    ("Still", 0.),
    ("Slow", 0.21),
    ("Flow", 0.39),
    ("Fast", 0.66),
];
#[derive(Clone, PartialEq)]
pub(super) struct Ambient {
    scale: usize,
    density: usize,
    rotation: usize,
    transparency: u8,
    tint: Option<[u8; 3]>,
    motion: usize,
    enabled: bool,
    adaptive: bool,
    choice: usize,
    custom: [[u8; 3]; 3],
    level: u8,
    saturation: u8,
    grain: bool,
    speed: usize,
}
fn colors(index: usize) -> [[u8; 3]; 3] {
    BLENDS[index]
        .1
        .map(|v| style::rgb(v).to_array()[..3].try_into().unwrap())
}
impl Ambient {
    pub(super) fn load(v: &Value, oled: bool) -> Self {
        let index = |key: &str, default: u64, max: usize| {
            v[key].as_u64().unwrap_or(default).min(max as u64) as usize
        };
        Self {
            scale: index("scale", 1, 3),
            density: index("density", 1, 2),
            rotation: index("rotation", 2, 4),
            transparency: index("transparency", 50, 100) as u8,
            motion: index("motion", 1, 2),
            tint: serde_json::from_value(v["accent"].clone()).ok(),
            adaptive: v["adaptive"].as_bool().unwrap_or(false),
            enabled: v["enabled"].as_bool().unwrap_or(!oled),
            // Legacy profiles stored Custom as index 5.
            choice: if v["palette_version"].is_null() && v["blend"] == 5 {
                BLENDS.len()
            } else {
                index("blend", 0, BLENDS.len())
            },
            saturation: index("saturation", 100, 150) as u8,
            grain: v["grain"].as_bool().unwrap_or(false),
            speed: index("speed", 1, SPEEDS.len() - 1),
            level: index("level", 44, 100) as u8,
            custom: serde_json::from_value(v["custom"].clone()).unwrap_or_else(|_| colors(0)),
        }
    }
    pub(super) fn saved(&self) -> Value {
        json!({"scale":self.scale,"density":self.density,"rotation":self.rotation,"transparency":self.transparency,"motion":self.motion,"accent":self.tint,"palette_version":2,"grain":self.grain,"saturation":self.saturation,"adaptive":self.adaptive,"enabled":self.enabled,"blend":self.choice,"speed":self.speed,"level":self.level,"custom":self.custom})
    }
    pub(super) fn scale(&self) -> f32 {
        [0.9, 1., 1.1, 1.25][self.scale]
    }
    pub(super) fn width(&self) -> f32 {
        [240., 278., 316.][self.density]
    }
    pub(super) fn interval(&self) -> f64 {
        [f64::INFINITY, 5., 6., 8., 12.][self.rotation]
    }
    pub(super) fn opacity(&self, n: u8) -> u8 {
        (n as i16 + 2 * (50 - self.transparency as i16)).clamp(24, 245) as u8
    }
    pub(super) fn accent(&self, default: Color32) -> Color32 {
        self.tint.map_or(default, |[r, g, b]| {
            let c = Color32::from_rgb(r, g, b);
            if 0.21 * r as f32 + 0.72 * g as f32 + 0.07 * (b as f32) < 128. {
                style::mix(c, Color32::WHITE, 0.52)
            } else {
                c
            }
        })
    }
    pub(super) fn duration(&self, t: f32) -> f32 {
        t * [0.01, 1., 1.35][self.motion]
    }
    fn palette(&self) -> [[u8; 3]; 3] {
        if self.choice == BLENDS.len() {
            self.custom
        } else {
            colors(self.choice)
        }
    }
    pub(super) fn paint(
        &self,
        ctx: &Context,
        base: Color32,
        phase: &mut f32,
        teams: Option<[u32; 2]>,
    ) {
        let painter = ctx.layer_painter(LayerId::background());
        let rect = ctx.screen_rect();
        let mut background = [base.r(), base.g(), base.b()];
        if self.speed != 0 {
            for (i, c) in background.iter_mut().enumerate() {
                *c = ctx.animate_value_with_time(Id::new(("theme-base", i)), *c as f32, 0.32) as u8;
            }
        }
        let base = Color32::from_rgb(background[0], background[1], background[2]);
        if !self.enabled || self.level == 0 {
            ctx.data_mut(|d| d.remove::<Backdrop>(Id::new("field")));
            painter.rect_filled(rect, 0, base);
            return;
        }
        let speed = SPEEDS[self.speed].1;
        if speed > 0. && ctx.input(|i| i.focused && i.viewport().minimized != Some(true)) {
            *phase = (*phase + ctx.input(|i| i.unstable_dt.min(0.1)) * speed)
                % (std::f32::consts::TAU * 100.);
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        let mut palette = self.palette();
        if self.adaptive {
            if let Some([a, b]) = teams {
                let rgb = |v| {
                    let c = style::rgb(v);
                    [c.r(), c.g(), c.b()]
                };
                palette = [rgb(a), [32, 36, 54], rgb(b)];
            }
        }
        for rgb in &mut palette {
            let [r, g, b] = rgb.map(f32::from);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            *rgb = rgb.map(|c| (luma + (c as f32 - luma) * self.saturation as f32 / 100.) as u8);
        }
        for (i, channel) in palette.iter_mut().flatten().enumerate() {
            *channel = ctx.animate_value_with_time(
                Id::new(("wash", i)),
                *channel as f32,
                if speed == 0. {
                    0.
                } else if self.adaptive && teams.is_some() {
                    2.3
                } else {
                    0.35
                },
            ) as u8;
        }
        let strength = ctx.animate_value_with_time(
            Id::new("ambient-strength"),
            self.level as f32 * 0.0038,
            if speed == 0. { 0. } else { 0.18 },
        );
        let id = Id::new("field");
        let key = (palette, base, *phase, strength);
        let cached = ctx
            .data(|d| d.get_temp::<Backdrop>(id))
            .filter(|b| b.0 == rect && b.2 == key);
        if let Some(bg) = cached {
            painter.add(Shape::Mesh(bg.1));
        } else {
            let shape = field(rect, palette, base, *phase, strength, 36);
            if let Shape::Mesh(grid) = &shape {
                ctx.data_mut(|d| d.insert_temp(id, Backdrop(rect, grid.clone(), key)));
            }
            painter.add(shape);
        }
        if self.grain {
            let id = Id::new("ambient-grain");
            let tile = ctx
                .data(|d| d.get_temp::<TextureHandle>(id))
                .unwrap_or_else(|| {
                    let mut seed = 731u32;
                    let mut img = ColorImage::new([128, 128], Color32::TRANSPARENT);
                    for pixel in &mut img.pixels {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        *pixel = if seed >> 31 == 0 {
                            Color32::from_black_alpha(10)
                        } else {
                            Color32::from_white_alpha(4)
                        };
                    }
                    let tile = ctx.load_texture(
                        "film-grain",
                        img,
                        TextureOptions {
                            wrap_mode: TextureWrapMode::Repeat,
                            ..TextureOptions::NEAREST
                        },
                    );
                    ctx.data_mut(|d| d.insert_temp(id, tile.clone()));
                    tile
                });
            painter.image(
                tile.id(),
                rect,
                Rect::from_min_size(Pos2::ZERO, rect.size() * ctx.pixels_per_point() / 128.),
                Color32::WHITE,
            );
        }
    }
}
// Three broad moving washes. Vertex colours are interpolated by the renderer.
fn field(rect: Rect, palette: [[u8; 3]; 3], base: Color32, t: f32, strength: f32, n: u32) -> Shape {
    let centers = [
        vec2(
            0.14 + 0.19 * (t * 0.8).sin(),
            0.25 + 0.22 * (t * 1.13).cos(),
        ),
        vec2(
            0.53 + 0.25 * (t * 0.73 + 0.3).sin(),
            0.89 - 0.19 * (t * 0.96).cos(),
        ),
        vec2(
            0.91 - 0.16 * (t * 1.07).sin(),
            0.31 + 0.24 * (t * 0.68).sin(),
        ),
    ];
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(((n + 1) * (n + 1)) as usize);
    mesh.indices.reserve((6 * n * n) as usize);
    for j in 0..=n {
        for i in 0..=n {
            let uv = vec2(i as f32, j as f32) / n as f32;
            // Curve the moving colour boundaries while keeping the mesh fixed.
            let warped = uv
                + vec2(
                    0.09 * (uv.y * 5. + t * 0.48).sin(),
                    0.08 * (uv.x * 6. - t * 0.57).cos(),
                );
            let weights = centers.map(|c| {
                let d = warped - c;
                let v = (1. - (d.x * d.x * 2.25 + d.y * d.y * 1.6)).max(0.);
                v * v
                    * v
                    * strength
                    * if n == 10 {
                        1.
                    } else {
                        0.25 + 1.5 * (uv.x - 0.5).abs().max((uv.y - 0.5).abs())
                    }
            });
            let channel = |k: usize| {
                (base.to_array()[k] as f32
                    + weights[0] * palette[0][k] as f32
                    + weights[1] * palette[1][k] as f32
                    + weights[2] * palette[2][k] as f32)
                    .min(if n == 10 { 255. } else { 112. }) as u8
            };
            mesh.colored_vertex(
                rect.min + rect.size() * uv,
                Color32::from_rgb(channel(0), channel(1), channel(2)),
            );
            if i > 0 && j > 0 {
                let k = j * (n + 1) + i;
                mesh.add_triangle(k - n - 2, k - n - 1, k);
                mesh.add_triangle(k - n - 2, k, k - 1);
            }
        }
    }
    Shape::mesh(mesh)
}
impl App {
    fn appearance_panel(&mut self, ui: &mut Ui, content: impl FnOnce(&mut Self, &mut Ui)) {
        style::glass(ui, Margin::same(14), |ui| {
            ui.set_width(ui.available_width());
            style::glass_controls(ui);
            content(self, ui);
        });
    }
    pub(super) fn appearance(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let palette = |app: &mut Self, ui: &mut Ui| {
            app.themes(ui);
            ui.add_space(6.);
            app.logo_picker(ui);
        };
        let preview = |app: &mut Self, ui: &mut Ui| app.appearance_preview(ui);
        if width >= 900. {
            let left = (width * 0.59).min(720.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(left, 0.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left);
                    self.appearance_panel(ui, palette);
                    self.appearance_panel(ui, Self::ambient_settings);
                });
                ui.add_space(6.);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    self.appearance_panel(ui, preview);
                    self.appearance_panel(ui, Self::display_options);
                });
            });
        } else {
            self.appearance_panel(ui, palette);
            self.appearance_panel(ui, preview);
            self.appearance_panel(ui, Self::ambient_settings);
            self.appearance_panel(ui, Self::display_options);
        }
    }
    fn appearance_preview(&self, ui: &mut Ui) {
        ui.strong("Live preview");
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.58).clamp(186., 268.)), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 14, self.paper());
        let screen = r.shrink(6.);
        let a = &self.ambient;
        if let Some(bg) = ui.data(|d| d.get_temp::<Backdrop>(Id::new("field"))) {
            let (palette, base, time, strength) = bg.2;
            p.add(field(screen, palette, base, time, strength, 20));
        } else {
            p.rect_filled(screen, 7, self.base());
        }
        let col = self.accent();
        let center = r.center().x;
        let text = |x, y, label: &str, size, color| {
            p.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(size),
                color,
            )
        };
        let top = r.top();
        text(center, top + 20., "Matches", 12., self.ink());
        p.hline(
            center - 22. ..=center + 22.,
            top + 29.,
            Stroke::new(1.5_f32, col),
        );
        let hero = Rect::from_min_max(screen.min + vec2(9., 29.), screen.max - vec2(9., 57.));
        p.rect_filled(hero, 10, Color32::from_black_alpha(96));
        let y = hero.center().y;
        for (side, name) in [(-1., "BOS"), (1., "NYK")] {
            let x = center + side * hero.width() * 0.32;
            p.circle_filled(
                pos2(x, y),
                20.,
                if side < 0. {
                    style::rgb(0x147856)
                } else {
                    style::rgb(0x225cb0)
                },
            );
            text(x, y, name, 12., Color32::WHITE);
        }
        text(
            center,
            y - 14.,
            if self.hide { "LIVE" } else { "86 – 79" },
            20.,
            self.ink(),
        );
        p.rect_filled(
            Rect::from_center_size(pos2(center, y + 14.), vec2(82., 23.)),
            12,
            col,
        );
        text(center, y + 14., "Watch live", 12., Color32::BLACK);
        let cw = (hero.width() - 10.) / 3. * a.width() / 278.;
        let cards = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
            hero.left_bottom(),
            screen.max - vec2(9., 0.),
        )));
        for (i, label) in [
            "MIA   ·   ORL",
            "LAL   ·   PHX",
            "DET   ·   CLE",
            "ATL   ·   IND",
        ]
        .iter()
        .enumerate()
        {
            let card = Rect::from_min_size(
                hero.left_bottom() + vec2(i as f32 * (cw + 5.), 7.),
                vec2(cw, 40.),
            );
            cards.rect_filled(card, 8, Color32::from_black_alpha(a.opacity(105)));
            cards.rect_stroke(
                card,
                8,
                Stroke::new(1_f32, Color32::from_gray(82)),
                StrokeKind::Inside,
            );
            cards.text(
                card.center(),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional((cw / 8.).min(12.)),
                self.ink(),
            );
        }
    }
    fn display_options(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let a = &mut self.ambient;
        let old = a.clone();
        ui.add_space(6.);
        ui.strong("Interface");
        segments(ui, "Scale", &mut a.scale, &["90%", "100%", "110%", "125%"]);
        segments(
            ui,
            "Match card size",
            &mut a.density,
            &["Compact", "Standard", "Spacious"],
        );
        segments(
            ui,
            "Banner rotation",
            &mut a.rotation,
            &["Manual", "5s", "6s", "8s", "12s"],
        );
        segments(
            ui,
            "Interface motion",
            &mut a.motion,
            &["Reduced", "Normal", "Smooth"],
        );
        range(ui, "Transparency", &mut a.transparency, 100);
        ui.horizontal(|ui| {
            let mut custom = a.tint.is_some();
            if style::switch(ui, &mut custom, "Custom accent", false).changed() {
                a.tint = custom.then_some([accent.r(), accent.g(), accent.b()]);
            }
            if let Some(color) = &mut a.tint {
                ui.color_edit_button_srgb(color);
            }
        });
        self.commit_appearance(ui, old);
    }
    fn ambient_settings(&mut self, ui: &mut Ui) {
        let old = self.ambient.clone();
        let ink = self.ink();
        let accent = self.accent();
        let base = self.base();
        let paper = Color32::from_black_alpha(64);
        let a = &mut self.ambient;
        ui.horizontal(|ui| {
            ui.strong("Ambient background");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                style::switch(ui, &mut a.enabled, "", false);
            });
        });
        if a.enabled {
            style::switch(ui, &mut a.adaptive, "Use team colours", true);
            if a.adaptive {
                ui.weak("The preview shows your fallback when team colours are unavailable.");
            }

            let gap = ui.spacing().item_spacing.x;
            let available = ui.available_width();
            let cols = if available >= 990. {
                9.
            } else if available >= 350. {
                3.
            } else {
                2.
            };
            let width = ((available + gap) / cols - gap).floor();
            ui.horizontal_wrapped(|ui| {
                for i in 0..=BLENDS.len() {
                    let custom = i == BLENDS.len();
                    let name = if custom { "Custom" } else { BLENDS[i].0 };
                    let palette = if custom { a.custom } else { colors(i) };
                    let (r, response) = ui.allocate_exact_size(vec2(width, 84.), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r, 13, paper);
                    let swatch =
                        Rect::from_min_max(r.min + vec2(7., 7.), r.right_top() + vec2(-7., 48.));
                    let time = if response.hovered() && a.speed > 0 {
                        self.phase
                    } else {
                        0.
                    };
                    if ui.is_rect_visible(r) {
                        p.add(field(swatch, palette, base, time, 0.78, 10));
                    }
                    p.text(
                        r.left_bottom() + vec2(10., -18.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(14.),
                        ink,
                    );
                    style::choice_mark(ui, &response, r, a.choice == i, accent);
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        a.choice = i;
                    }
                }
            });
            if a.choice == BLENDS.len() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Custom colours");
                    for (index, col) in a.custom.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.color_edit_button_srgb(col);
                        });
                    }
                });
            }
            ui.add_space(4.);
            segments(ui, "Background motion", &mut a.speed, &SPEEDS.map(|s| s.0));
            range(ui, "Brightness", &mut a.level, 100);
            range(ui, "Saturation", &mut a.saturation, 150);
            style::switch(ui, &mut a.grain, "Fine grain", true);
            if ui.button("Reset lighting").clicked() {
                *a = Ambient {
                    scale: a.scale,
                    density: a.density,
                    rotation: a.rotation,
                    motion: a.motion,
                    tint: a.tint,
                    transparency: a.transparency,
                    ..Ambient::load(&Value::Null, false)
                };
            }
        }
        self.commit_appearance(ui, old);
    }
    fn commit_appearance(&mut self, ui: &Ui, old: Ambient) {
        let a = &self.ambient;
        // Preview slider and picker changes continuously, commit once on release.
        let pending = Id::new("ambient-edited");
        if *a != old {
            ui.data_mut(|d| d.insert_temp(pending, true));
            ui.ctx().request_repaint();
        }
        if !ui.input(|i| i.pointer.any_down())
            && ui
                .data_mut(|d| d.remove_temp::<bool>(pending))
                .unwrap_or_default()
        {
            self.save_config();
        }
    }
}
fn segments(ui: &mut Ui, name: &str, value: &mut usize, labels: &[&str]) {
    ui.label(name);
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let w = bar.width() / labels.len() as f32;
    let id = ui.id().with(name);
    let at = ui
        .ctx()
        .animate_value_with_time(id, *value as f32, style::motion(ui, 0.22));
    let p = ui.painter();
    p.rect_filled(bar, 10, ui.visuals().panel_fill);
    p.rect_filled(
        Rect::from_min_size(bar.min + vec2(at * w, 0.), vec2(w, 34.)).shrink(3.),
        8,
        style::mix(ui.visuals().panel_fill, ui.visuals().hyperlink_color, 0.26),
    );
    for (i, name) in labels.iter().enumerate() {
        let r = Rect::from_min_size(bar.min + vec2(i as f32 * w, 0.), vec2(w, 34.));
        let hit = ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| {
            WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), *value == i, *name)
        });
        if hit.clicked() {
            *value = i;
        }
        if hit.has_focus() {
            p.rect_stroke(
                r,
                8,
                Stroke::new(1_f32, ui.visuals().hyperlink_color),
                StrokeKind::Inside,
            );
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(13.),
            if i == *value || hit.hovered() {
                Color32::WHITE
            } else {
                Color32::from_gray(187)
            },
        );
    }
}
fn range(ui: &mut Ui, name: &str, n: &mut u8, max: u8) {
    ui.horizontal(|ui| {
        ui.add_sized([96., 32.], Label::new(name).halign(Align::Min));
        ui.spacing_mut().slider_width = (ui.available_width() - 64.).max(65.);
        ui.spacing_mut().interact_size.y = 19.;
        ui.add(
            Slider::new(n, 0..=max)
                .show_value(false)
                .trailing_fill(true),
        );
        ui.label(format!("{}%", n));
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_motion_changes_colours() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let sample = |t| {
            let Shape::Mesh(m) = field(r, colors(1), Color32::BLACK, t, 0.25, 36) else {
                unreachable!()
            };
            m.vertices.iter().map(|v| v.color).collect::<Vec<_>>()
        };
        assert_eq!(sample(0.), sample(0.));
        assert_ne!(sample(0.), sample(1.));
    }
    #[test]
    fn legacy_custom_palette_survives_upgrade() {
        let v = json!({"blend":5,"custom":[[1,2,3],[4,5,6],[7,8,9]]});
        let mut a = Ambient::load(&v, false);
        assert_eq!(a.palette()[0], [1, 2, 3]);
        for i in 0..BLENDS.len() {
            a.choice = i;
            assert_eq!(Ambient::load(&a.saved(), false).palette(), colors(i));
        }
    }
    #[test]
    fn display_defaults() {
        let a = Ambient::load(&Value::Null, false);
        assert_eq!(
            (a.width(), a.scale(), a.interval(), a.opacity(84)),
            (278., 1., 6., 84)
        );
        let b = Ambient::load(
            &json!({"rotation":999,"density":22,"scale":55,"motion":92}),
            false,
        );
        assert_eq!((b.width(), b.scale(), b.interval()), (316., 1.25, 12.));
    }
    #[test]
    fn ambient_preferences() {
        let mut a = Ambient::load(&Value::Null, false);
        assert!(a.enabled);
        assert!(!Ambient::load(&Value::Null, true).enabled);
        a.adaptive = true;
        a.choice = BLENDS.len();
        a.saturation = 132;
        a.grain = true;
        a.custom[0] = [255, 133, 2];
        a.speed = 0;
        a.level = 64;
        a.scale = 3;
        a.density = 2;
        a.rotation = 0;
        a.tint = Some([15, 20, 136]);
        a.transparency = 22;
        a.motion = 2;
        assert!(a.interval().is_infinite());
        assert!(a == Ambient::load(&a.saved(), true));
        let invalid = Ambient::load(
            &json!({"level":300,"blend":200,"speed":200,"custom":[[9]]}),
            false,
        );
        assert_eq!(invalid.level, 100);
        assert_eq!(invalid.palette(), colors(0));
        assert_eq!(invalid.speed, 3);
    }
}

// Share the coarse background grid. Sampling it avoids a GPU readback on every frame.
#[derive(Clone)]
struct Backdrop(
    Rect,
    std::sync::Arc<Mesh>,
    ([[u8; 3]; 3], Color32, f32, f32),
);
impl Backdrop {
    fn at(&self, p: Pos2) -> Color32 {
        let uv = (p - self.0.min) / self.0.size() * 36.;
        let x = uv.x.clamp(0., 35.999);
        let y = uv.y.clamp(0., 35.999);
        let j = y as usize * 37 + x as usize;
        let c = |i: usize| self.1.vertices[i].color;
        let mix = |a: Color32, b: Color32, t: f32| a.lerp_to_gamma(b, t);
        mix(
            mix(c(j), c(j + 1), x.fract()),
            mix(c(j + 37), c(j + 38), x.fract()),
            y.fract(),
        )
    }
}
fn backdrop(ui: &Ui) -> Option<Backdrop> {
    ui.ctx().data(|d| d.get_temp(Id::new("field")))
}
pub(super) fn sample(ui: &Ui, p: Pos2) -> Option<Color32> {
    backdrop(ui).map(|b| b.at(p))
}
pub(super) fn frost(ui: &Ui, r: Rect, lift: f32) {
    if let Some(shape) = frost_shape(ui, r, lift) {
        ui.painter().add(shape);
    }
}
pub(super) fn frost_shape(ui: &Ui, r: Rect, lift: f32) -> Option<Shape> {
    let bg = backdrop(ui)?;
    let mut m = Mesh::default();
    // Refract the rim inward and blur the underlying light with a weighted cross kernel.
    for j in 0..=8 {
        let y = r.top() + r.height() * j as f32 / 8.;
        let inset = if j == 0 || j == 8 { 16. } else { 0. };
        for i in 0..=10 {
            let pt = pos2(
                r.left() + inset + (r.width() - 2. * inset) * i as f32 / 10.,
                y,
            );
            let uv = (pt - r.center()) / (0.5 * r.size());
            let q = pt - uv * (uv.x.abs().max(uv.y.abs()).powi(6) * (9. + lift * 6.));
            let mut rgb = [0u16; 3];
            for (d, weight) in [
                (Vec2::ZERO, 4),
                (vec2(24., 0.), 1),
                (vec2(-24., 0.), 1),
                (vec2(0., 24.), 1),
                (vec2(0., -24.), 1),
            ] {
                for (sum, c) in rgb.iter_mut().zip(bg.at(q + d).to_array()) {
                    *sum += c as u16 * weight;
                }
            }
            let [a, b, c] = rgb.map(|v| (v / 8) as u8);
            m.colored_vertex(pt, Color32::from_rgb(a, b, c));
            let k = j * 11 + i;
            if i > 0 && j > 0 {
                m.add_triangle(k - 12, k - 11, k);
                m.add_triangle(k - 12, k, k - 1);
            }
        }
    }
    Some(Shape::mesh(m))
}
