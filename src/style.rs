use super::*;

pub const PALETTES: [(&str, [u32; 4]); 5] = [
    ("Sunrise", [0xF8F2E9, 0xFFCEB2, 0xFF914D, 0xF1F436]),
    ("Olive", [0x41431B, 0xAEB784, 0xE3DBBB, 0xF8F3E1]),
    ("Espresso", [0x000000, 0x1F150C, 0x412D15, 0xE1DCC9]),
    ("Slate", [0x404258, 0x474E68, 0x50577A, 0x6B728E]),
    ("OLED", [0x000000, 0x000000, 0x19191D, 0xFD613B]),
];
pub fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub fn logo(ui: &Ui, r: Rect) {
    Image::from_bytes(
        "bytes://SportsHub.png",
        include_bytes!("../assets/SportsHub.png").as_slice(),
    )
    .paint_at(ui, r);
}
pub fn shared_icon() -> std::sync::Arc<IconData> {
    static ICON: std::sync::OnceLock<std::sync::Arc<IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| std::sync::Arc::new(icon())).clone()
}
pub fn icon() -> IconData {
    let im = image::load_from_memory(include_bytes!("../assets/SportsHub.png"))
        .unwrap()
        .into_rgba8();
    IconData {
        width: im.width(),
        height: im.height(),
        rgba: im.into_raw(),
    }
}
fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 * (1. - f) + y as f32 * f) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}
impl App {
    pub fn colors(&self) -> [Color32; 4] {
        PALETTES[self.theme].1.map(rgb)
    }
    pub fn light(&self) -> bool {
        self.page != Page::Home && self.theme < 2
    }
    pub fn ink(&self) -> Color32 {
        if self.light() {
            if self.theme == 1 {
                rgb(0x41431B)
            } else {
                rgb(0x201D1C)
            }
        } else {
            rgb(0xFAF9F7)
        }
    }
    pub fn paper(&self) -> Color32 {
        if self.page == Page::Home {
            return rgb(0x161811);
        }
        match self.theme {
            0 => rgb(0xFFF8F1),
            1 => rgb(0xF8F3E1),
            2 => rgb(0x1f150c),
            3 => rgb(0x404258),
            _ => rgb(0x101012),
        }
    }
    pub fn accent(&self) -> Color32 {
        if self.page == Page::Home {
            return rgb(0xC9EB11);
        }
        match self.theme {
            0 => rgb(0xA23E10),
            1 => rgb(0x41431B),
            2 => rgb(0xE1DCC9),
            3 => rgb(0xD6DEFF),
            _ => rgb(0xFF876A),
        }
    }
    pub fn configure(&mut self, ctx: &Context) {
        let cinema = !self.playing.is_empty() && !self.live.collapsed;
        let id = if cinema || self.page == Page::Home {
            5
        } else {
            self.theme
        };
        if self.active_theme == Some(id) {
            return;
        }
        self.active_theme = Some(id);
        let light = self.light() && id != 5;
        let mut v = if light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        let ink = if id == 5 { Color32::WHITE } else { self.ink() };
        let panel = if id == 5 { rgb(0x111115) } else { self.paper() };
        v.panel_fill = panel;
        v.window_fill = panel;
        v.extreme_bg_color = mix(panel, ink, 0.07);
        v.override_text_color = Some(ink);
        v.hyperlink_color = if cinema { M } else { self.accent() };
        v.selection.bg_fill = mix(panel, ink, 0.21);
        v.selection.stroke = Stroke::new(1_f32, ink);
        v.window_corner_radius = CornerRadius::same(24);
        v.window_stroke = Stroke::NONE;
        for (state, f) in [
            (&mut v.widgets.inactive, 0.07),
            (&mut v.widgets.hovered, 0.16),
            (&mut v.widgets.active, 0.25),
            (&mut v.widgets.open, 0.17),
        ] {
            state.weak_bg_fill = mix(panel, ink, f);
            state.bg_fill = state.weak_bg_fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.3_f32, ink);
            state.corner_radius = CornerRadius::same(18);
        }
        ctx.set_visuals(v);
    }
    pub fn canvas(&self, ctx: &Context) {
        let [a, b, c, d] = self.colors();
        let (base, left, right) = match self.theme {
            0 => (a, rgb(0xffe6bc), b),
            1 => (d, c, b),
            2 => (a, b, c),
            3 => (a, b, c),
            _ => (a, a, a),
        };
        let p = ctx.layer_painter(LayerId::background());
        let r = ctx.screen_rect();
        let mut mesh = Mesh::default();
        for j in 0..=10u32 {
            for i in 0..=16u32 {
                let x = i as f32 / 16.;
                let y = j as f32 / 10.;
                let tint = mix(
                    mix(base, left, (1. - x).powi(3) * (1. - y)),
                    right,
                    x * x * (1. - y * 0.8),
                );
                mesh.colored_vertex(r.min + vec2(x * r.width(), y * r.height()), tint);
                if i > 0 && j > 0 {
                    let n = j * 17 + i;
                    mesh.add_triangle(n - 18, n - 17, n);
                    mesh.add_triangle(n - 18, n, n - 1);
                }
            }
        }
        p.add(Shape::mesh(mesh));
    }
    pub fn themes(&mut self, ui: &mut Ui) {
        ui.heading("Appearance");
        ui.add_space(3.);
        let width = ((ui.available_width() - 36.) / 5.).clamp(123., 202.);
        ui.horizontal_wrapped(|ui| {
            for (i, (name, palette)) in PALETTES.iter().enumerate() {
                let (r, response) = ui.allocate_exact_size(vec2(width, 83.), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 16, self.paper());
                for (n, col) in palette.iter().enumerate() {
                    let w = (r.width() - 20.) / 4.;
                    p.rect_filled(
                        Rect::from_min_size(
                            r.min + vec2(10. + n as f32 * w, 10.),
                            vec2(w - 2., 32.),
                        ),
                        6,
                        rgb(*col),
                    );
                }
                p.text(
                    r.left_bottom() + vec2(11., -20.),
                    Align2::LEFT_CENTER,
                    *name,
                    FontId::proportional(15.),
                    self.ink(),
                );
                if self.theme == i || response.hovered() {
                    p.rect_stroke(
                        r,
                        16,
                        Stroke::new(if self.theme == i { 2_f32 } else { 1_f32 }, self.ink()),
                        StrokeKind::Inside,
                    );
                }
                if self.theme == i {
                    p.circle_filled(r.right_bottom() - vec2(17., 20.), 4., self.ink());
                }
                if response.clicked() {
                    self.theme = i;
                    self.save_config();
                    ui.ctx().request_repaint();
                }
            }
        });
        ui.add_space(12.);
    }
}
pub fn resize(ctx: &Context) {
    if ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true))
    {
        return;
    }
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.screen_rect();
    let edge = |v: f32, max: f32| {
        if v < 6. {
            -1
        } else if v > max - 6. {
            1
        } else {
            0
        }
    };
    use eframe::egui::ResizeDirection::*;
    let (d, c) = match (edge(pos.x, r.width()), edge(pos.y, r.height())) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(c);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_colors_are_exact() {
        assert_eq!(PALETTES.len(), 5);
        assert_eq!(PALETTES[1].1, [0x41431B, 0xAEB784, 0xE3DBBB, 0xF8F3E1]);
        assert_eq!(PALETTES[2].1, [0, 0x1F150C, 0x412D15, 0xE1DCC9]);
        assert_eq!(PALETTES[3].1, [0x404258, 0x474E68, 0x50577A, 0x6B728E]);
    }
    #[test]
    fn icon_is_cached() {
        let a = shared_icon();
        let b = shared_icon();
        assert!(std::sync::Arc::ptr_eq(&a, &b));
        assert_eq!(a.width, 256);
        assert_eq!(a.rgba.len(), 256 * 256 * 4);
    }
}
