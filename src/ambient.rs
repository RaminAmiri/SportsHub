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
        json!({"palette_version":2,"grain":self.grain,"saturation":self.saturation,"adaptive":self.adaptive,"enabled":self.enabled,"blend":self.choice,"speed":self.speed,"level":self.level,"custom":self.custom})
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
    pub(super) fn ambient_settings(&mut self, ui: &mut Ui) {
        let old = self.ambient.clone();
        let ink = self.ink();
        let accent = self.accent();
        let base = self.base();
        let paper = self.paper();
        let a = &mut self.ambient;
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Ambient background");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                style::switch(ui, &mut a.enabled, "", false);
            });
        });
        if a.enabled {
            style::switch(ui, &mut a.adaptive, "Adaptive ambient", false);
            ui.weak("Use the featured teams’ colours on Matches. Choose a fallback below.");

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
                    p.add(field(swatch, palette, base, 0., 0.78, 10));
                    p.text(
                        r.left_bottom() + vec2(10., -18.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(14.),
                        ink,
                    );
                    if a.choice == i || response.hovered() {
                        p.rect_stroke(
                            r,
                            13,
                            Stroke::new(1.5_f32, if a.choice == i { accent } else { ink }),
                            StrokeKind::Inside,
                        );
                    }
                    if a.choice == i {
                        p.circle_filled(r.right_bottom() - vec2(15., 18.), 3.5, accent);
                    }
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
            ui.horizontal_wrapped(|ui| {
                ui.label("Motion");
                for (index, (name, _)) in SPEEDS.iter().enumerate() {
                    ui.selectable_value(&mut a.speed, index, *name);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Brightness");
                ui.add(Slider::new(&mut a.level, 0..=100).suffix("%"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Saturation");
                ui.add(Slider::new(&mut a.saturation, 0..=150).suffix("%"));
            });
            style::switch(ui, &mut a.grain, "Fine grain", false);
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Reset lighting").clicked() {
                    *a = Ambient::load(&Value::Null, false);
                }
            });
        }
        // Preview slider and picker changes continuously, commit once on release.
        let pending = ui.id().with("ambient-edited");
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
    let Some(bg) = backdrop(ui) else { return };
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
    ui.painter().add(m);
}
