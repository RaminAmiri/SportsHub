use super::*;

const PAPER: [u32; 5] = [0x1b1e24, 0x222418, 0x211811, 0x222534, 0x101012];
const BASE: [u32; 5] = [0x101216, 0x11130c, 0x100c09, 0x10121e, 0x000000];
const ACCENT: [u32; 5] = [0x98caff, 0xc5d38d, 0xe8ba90, 0xb9c5ff, 0xff876a];
pub const PALETTES: [(&str, [u32; 4]); 5] = [
    ("Dark", [0x101216, 0x1b1e24, 0x324765, 0x98caff]),
    ("Olive", [0x41431B, 0xAEB784, 0xE3DBBB, 0xF8F3E1]),
    ("Espresso", [0x000000, 0x1F150C, 0x412D15, 0xE1DCC9]),
    ("Slate", [0x404258, 0x474E68, 0x50577A, 0x6B728E]),
    ("OLED", [0x000000, 0x000000, 0x19191D, 0xFD613B]),
];
pub fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
const MARKS: [(&str, &str, &[u8]); 10] = [
    (
        "electric-blue",
        "Electric Blue",
        include_bytes!("../assets/marks/electric-blue.png"),
    ),
    (
        "emerald-rush",
        "Emerald Rush",
        include_bytes!("../assets/marks/emerald-rush.png"),
    ),
    (
        "solar-flare",
        "Solar Flare",
        include_bytes!("../assets/marks/solar-flare.png"),
    ),
    (
        "candy-pop",
        "Candy Pop",
        include_bytes!("../assets/marks/candy-pop.png"),
    ),
    (
        "champagne-gold",
        "Champagne Gold",
        include_bytes!("../assets/marks/champagne-gold.png"),
    ),
    (
        "liquid-chrome",
        "Liquid Chrome",
        include_bytes!("../assets/marks/liquid-chrome.png"),
    ),
    (
        "carbon-stealth",
        "Carbon Stealth",
        include_bytes!("../assets/marks/carbon-stealth.png"),
    ),
    (
        "holo-prism",
        "Holo Prism",
        include_bytes!("../assets/marks/holo-prism.png"),
    ),
    (
        "galaxy-nebula",
        "Galaxy Nebula",
        include_bytes!("../assets/marks/galaxy-nebula.png"),
    ),
    (
        "turbo-racing",
        "Turbo Racing",
        include_bytes!("../assets/marks/turbo-racing.png"),
    ),
];
pub fn mark_index(v: &Value) -> usize {
    MARKS
        .iter()
        .position(|m| Some(m.0) == v["app_logo"].as_str())
        .unwrap_or(2)
}
impl App {
    pub fn mark_name(&self) -> &'static str {
        MARKS[self.mark].0
    }
    pub fn logo_picker(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("App logo");
            ui.colored_label(self.accent(), MARKS[self.mark].1);
        });
        let gap = 7.;
        let width = ui.available_width();
        let w = ((width - gap * 4.) / 5.).floor();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            ui.horizontal_wrapped(|ui| {
                for (i, (_, name, _)) in MARKS.iter().enumerate() {
                    let (r, hit) = ui.allocate_exact_size(vec2(w, w.min(73.)), Sense::click());
                    hit.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::RadioButton,
                            ui.is_enabled(),
                            self.mark == i,
                            *name,
                        )
                    });
                    if ui.is_rect_visible(r) {
                        let t = ui.ctx().animate_bool_with_time(
                            hit.id.with("hover"),
                            hit.hovered(),
                            motion(ui, 0.16),
                        );
                        ui.painter().rect_filled(
                            r,
                            11,
                            Color32::from_black_alpha(76)
                                .lerp_to_gamma(self.accent().gamma_multiply(0.19), t),
                        );
                        logo(
                            ui,
                            Rect::from_center_size(
                                r.center(),
                                Vec2::splat(r.height() * (0.86 + 0.09 * t)),
                            ),
                            i,
                        );
                        if r.width() < 94. {
                            let selected = self.mark == i;
                            let stroke = if selected {
                                Stroke::new(2_f32, self.accent())
                            } else {
                                Stroke::new(
                                    1_f32,
                                    Color32::from_gray(if hit.hovered() || hit.has_focus() {
                                        157
                                    } else {
                                        61
                                    }),
                                )
                            };
                            ui.painter().rect_stroke(r, 11, stroke, StrokeKind::Inside);
                        } else {
                            choice_mark(ui, &hit, r, self.mark == i, self.accent());
                        }
                    }
                    if hit
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(*name)
                        .clicked()
                        && self.mark != i
                    {
                        self.mark = i;
                        self.save_config();
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Icon(Some(shared_icon(i))));
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
    }
}
pub fn logo(ui: &Ui, r: Rect, index: usize) {
    let texture = logo_texture(ui.ctx(), index);
    Image::new((texture.id(), r.size())).paint_at(ui, r);
}
pub(super) fn logo_texture(ctx: &Context, index: usize) -> TextureHandle {
    let id = Id::new(("app-mark", index));
    ctx.data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = shared_icon(index);
            let t = ctx.load_texture(
                "SportsHub",
                ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        })
}
pub fn shared_icon(index: usize) -> std::sync::Arc<IconData> {
    static ICONS: [std::sync::OnceLock<std::sync::Arc<IconData>>; MARKS.len()] =
        [const { std::sync::OnceLock::new() }; MARKS.len()];
    ICONS[index]
        .get_or_init(|| std::sync::Arc::new(icon(index)))
        .clone()
}
fn icon(index: usize) -> IconData {
    let im = image::load_from_memory(MARKS[index].2)
        .unwrap()
        .into_rgba8();
    IconData {
        width: im.width(),
        height: im.height(),
        rgba: im.into_raw(),
    }
}
pub fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 * (1. - f) + y as f32 * f) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}
impl App {
    pub fn light(&self) -> bool {
        false
    }
    pub fn ink(&self) -> Color32 {
        rgb(0xf8f5f6)
    }
    pub fn paper(&self) -> Color32 {
        self.theme_colors
            .map(|p| p[0])
            .unwrap_or_else(|| rgb(PAPER[self.theme]))
    }
    pub fn accent(&self) -> Color32 {
        self.theme_colors
            .map(|p| p[1])
            .unwrap_or_else(|| self.ambient.accent(rgb(ACCENT[self.theme])))
    }
    pub fn base(&self) -> Color32 {
        rgb(BASE[self.theme])
    }
    pub fn configure(&mut self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::new("motion-factor"), self.ambient.duration(1.)));
        let cinema = !self.playing.is_empty() && !self.live.in_pip();
        let id = if cinema { 5 } else { self.theme };
        let old = self.theme_colors.take();
        let goal = [self.paper(), self.accent()];
        let colors = std::array::from_fn(|i| {
            let mut c = goal[i].to_array();
            for (k, v) in c[..3].iter_mut().enumerate() {
                *v = ctx
                    .animate_value_with_time(Id::new(("theme", i, k)), *v as f32, 0.3)
                    .round() as u8;
            }
            Color32::from_rgb(c[0], c[1], c[2])
        });
        self.theme_colors = Some(colors);
        if self.active_theme == Some(id) && old == Some(colors) {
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
        v.window_corner_radius = CornerRadius::same(14);
        v.window_stroke = Stroke::new(1f32, Color32::from_white_alpha(22));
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
            state.corner_radius = CornerRadius::same(7);
        }
        ctx.set_visuals(v);
    }
    pub fn themes(&mut self, ui: &mut Ui) {
        ui.strong("Colour theme");
        let gap = 8.;
        let width = ui.available_width();
        let cols = if width >= 500. { 5 } else { 3 };
        let w = ((width + gap) / cols as f32 - gap).floor();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            ui.horizontal_wrapped(|ui| {
                for (i, (name, _)) in PALETTES.iter().enumerate() {
                    let (r, hit) = ui.allocate_exact_size(vec2(w, 89.), Sense::click());
                    let p = ui.painter();
                    let a = rgb(ACCENT[i]);
                    let card = rgb(PAPER[i]);
                    p.rect_filled(r, 11, rgb(BASE[i]));
                    let point = |x, y| r.min + vec2(x, y);
                    p.rect_filled(
                        Rect::from_min_size(point(9., 10.), vec2(w - 18., 28.)),
                        5,
                        card,
                    );
                    p.rect_filled(
                        Rect::from_min_size(point(15., 17.), vec2(w * 0.32, 3.)),
                        2,
                        self.ink(),
                    );
                    p.rect_filled(
                        Rect::from_min_size(point(15., 25.), vec2(w * 0.22, 6.)),
                        3,
                        a,
                    );
                    p.circle_filled(point(w - 24., 24.), 8., mix(card, a, 0.48));
                    for n in 0..3 {
                        let cw = (w - 24.) / 3.;
                        p.rect_filled(
                            Rect::from_min_size(
                                point(9. + n as f32 * (cw + 3.), 42.),
                                vec2(cw, 13.),
                            ),
                            3,
                            mix(card, a, 0.10),
                        );
                    }
                    p.text(
                        point(9., 71.),
                        Align2::LEFT_CENTER,
                        *name,
                        FontId::proportional(13.),
                        self.ink(),
                    );
                    choice_mark(ui, &hit, r, self.theme == i, a);
                    if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.theme = i;
                        self.save_config();
                    }
                }
            });
        });
    }
}
pub fn motion(ui: &Ui, time: f32) -> f32 {
    time * ui.data(|d| d.get_temp::<f32>(Id::new("motion-factor")).unwrap_or(1.))
}
pub fn choice_mark(ui: &Ui, hit: &Response, r: Rect, active: bool, accent: Color32) {
    let t = ui
        .ctx()
        .animate_bool_with_time(hit.id.with("selected"), active, motion(ui, 0.19));
    let p = ui.painter();
    let idle = Color32::from_gray(if hit.hovered() || hit.has_focus() {
        157
    } else {
        61
    });
    p.rect_stroke(
        r,
        11,
        Stroke::new(1_f32 + t, mix(idle, accent, t)),
        StrokeKind::Inside,
    );
    if t > 0.01 {
        let c = r.right_bottom() - vec2(16., 17.);
        p.circle_filled(c, 7. * t, accent);
        p.add(Shape::line(
            vec![
                c + vec2(-3., 0.) * t,
                c + vec2(-1., 2.) * t,
                c + vec2(3., -2.) * t,
            ],
            Stroke::new(1.6 * t, Color32::BLACK),
        ));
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
        assert_eq!(mark_index(&Value::Null), 2);
        assert_eq!(mark_index(&json!({"app_logo":"unknown"})), 2);
        for (i, entry) in MARKS.iter().enumerate() {
            assert_eq!(mark_index(&json!({"app_logo":entry.0})), i);
            let icon = shared_icon(i);
            assert_eq!((icon.width, icon.height), (256, 256));
            assert!(icon.rgba.chunks_exact(4).any(|p| p[3] > 100));
            assert!(MARKS[..i].iter().all(|m| m.2 != entry.2));
        }
        assert_eq!(
            MARKS[mark_index(&Value::Null)].2,
            include_bytes!("../assets/SportsHub.png")
        );
        let a = shared_icon(0);
        let b = shared_icon(0);
        assert!(std::sync::Arc::ptr_eq(&a, &b));
        assert_eq!(a.width, 256);
        assert_eq!(a.rgba.len(), 256 * 256 * 4);
    }
}

// Reserve the full button height before horizontal layouts place their first label.
pub const FIELD_MARGIN: Vec2 = vec2(10., 7.);
pub fn form_spacing(ui: &mut Ui) {
    let height = ui.text_style_height(&TextStyle::Button) + 2. * FIELD_MARGIN.y;
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = height;
    spacing.button_padding = FIELD_MARGIN;
    spacing.item_spacing = vec2(10., 8.);
}

// Symmetric travel lets a switch reverse smoothly even mid-animation.
pub fn spring(t: f32) -> f32 {
    t - 0.24 * (std::f32::consts::TAU * t).sin()
}
// Reserve the background before laying out children, then use their final bounds.
pub fn glass(ui: &mut Ui, margin: Margin, body: impl FnOnce(&mut Ui)) {
    let p = ui.painter().clone();
    let layer = p.add(Shape::Noop);
    let hit = Frame::NONE.inner_margin(margin).show(ui, body).response;
    let r = hit.rect;
    if !ui.is_rect_visible(r) || r.width() < 34. || r.height() < 34. {
        return;
    }
    let hover = ui.ctx().animate_bool_with_time(
        hit.id.with("glass"),
        hit.contains_pointer(),
        motion(ui, 0.2),
    );
    let accent = ui.visuals().hyperlink_color;
    let mut shapes = Vec::with_capacity(4);
    if let Some(frost) = ambient::frost_shape(ui, r, hover) {
        shapes.push(frost);
    }
    shapes.push(Shape::rect_filled(r, 16, Color32::from_black_alpha(48)));
    shapes.push(Shape::rect_filled(
        r,
        16,
        Color32::from_white_alpha(3 + (hover * 3.) as u8),
    ));
    shapes.push(Shape::rect_stroke(
        r,
        16,
        Stroke::new(
            1_f32,
            Color32::from_white_alpha(12).lerp_to_gamma(accent.gamma_multiply(0.36), hover),
        ),
        StrokeKind::Inside,
    ));
    p.set(layer, Shape::Vec(shapes));
}
pub fn glass_controls(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.extreme_bg_color = Color32::from_black_alpha(75);
    let accent = v.hyperlink_color;
    for (state, fill, stroke) in [
        (
            &mut v.widgets.inactive,
            Color32::from_white_alpha(6),
            Color32::from_white_alpha(14),
        ),
        (
            &mut v.widgets.hovered,
            accent.gamma_multiply(0.12),
            accent.gamma_multiply(0.38),
        ),
        (
            &mut v.widgets.active,
            accent.gamma_multiply(0.20),
            accent.gamma_multiply(0.52),
        ),
    ] {
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1_f32, stroke);
    }
}
pub fn switch(ui: &mut Ui, value: &mut bool, label: &str, wide: bool) -> Response {
    let font = TextStyle::Body.resolve(ui.style());
    let max = ui.available_width().max(38.);
    let text = ui.painter().layout(
        label.to_owned(),
        font,
        ui.visuals().text_color(),
        (max - 54.).max(1.),
    );
    let width = if wide {
        max
    } else if label.is_empty() {
        38.
    } else {
        (text.size().x + 50.).min(max)
    };
    let height = ui.spacing().interact_size.y.max(text.size().y + 8.);
    let (r, mut hit) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if hit.clicked() {
        *value = !*value;
        hit.mark_changed();
    }
    hit.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
    let t = ui
        .ctx()
        .animate_bool_with_time(hit.id, *value, motion(ui, 0.30));
    if ui.is_rect_visible(r) {
        let p = ui.painter();
        let accent = ui.visuals().hyperlink_color;
        let hot = ui.ctx().animate_bool_with_time(
            hit.id.with("switch-hover"),
            hit.hovered(),
            motion(ui, 0.17),
        );
        if wide && hot > 0. {
            p.rect_filled(r, 8, accent.gamma_multiply(0.085 * hot));
        }
        let center = if wide {
            r.right_center() - vec2(22., 0.)
        } else {
            r.left_center() + vec2(19., 0.)
        };
        let track = Rect::from_center_size(center, vec2(38., 22.));
        let edge = Color32::from_white_alpha(31)
            .lerp_to_gamma(accent.gamma_multiply(0.84), t.max(hot * 0.56));
        p.rect_filled(track, 11, Color32::from_black_alpha(54));
        p.rect_filled(
            track,
            11,
            Color32::from_white_alpha(9).lerp_to_gamma(accent.gamma_multiply(0.76), t),
        );
        p.rect_stroke(track, 11, Stroke::new(1_f32, edge), StrokeKind::Inside);
        if hit.has_focus() {
            p.rect_stroke(
                track.expand(2.),
                13,
                Stroke::new(1_f32, accent),
                StrokeKind::Outside,
            );
        }
        let thumb = center + vec2(16. * (spring(t) - 0.5), 0.);
        let stretch = 8. * t * (1. - t) + hot * 0.65;
        let knob = Rect::from_center_size(thumb, vec2(16. + 2. * stretch, 16.));
        p.rect_filled(
            knob.translate(vec2(0., 1.)).expand(0.5),
            9,
            Color32::from_black_alpha(45),
        );
        p.rect_filled(knob, 8, mix(Color32::WHITE, rgb(0x15171b), t));
        p.galley(
            pos2(
                r.left() + if wide { 6. } else { 48. },
                r.center().y - text.size().y / 2.,
            ),
            text,
            Color32::WHITE,
        );
    }
    hit
}
#[test]
fn switch_travel() {
    assert_eq!(spring(0.), 0.);
    assert!((spring(1.) - 1.).abs() < 0.001);
    assert!(spring(0.12) < 0. && spring(0.88) > 1.);
}

// Native Windows modal sizing can block the event loop that presents video.
// Resize from the original screen-space rectangle, keeping the opposite edge fixed.
#[derive(Clone, Copy)]
struct DragSize {
    start: Rect,
    pointer: Pos2,
    edge: Vec2,
}
impl DragSize {
    fn bounds(self, point: Pos2) -> Rect {
        let delta = point - self.pointer;
        let mut r = self.start;
        for (axis, min) in [320., 260.].into_iter().enumerate() {
            if self.edge[axis] < 0. {
                r.min[axis] = (r.min[axis] + delta[axis]).min(r.max[axis] - min);
            }
            if self.edge[axis] > 0. {
                r.max[axis] = (r.max[axis] + delta[axis]).max(r.min[axis] + min);
            }
        }
        r
    }
}
pub fn video_resize(ctx: &Context) {
    let id = Id::new("video-resize");
    let zoom = ctx.zoom_factor();
    let Some(win) = ctx.input(|i| {
        i.viewport().outer_rect.filter(|_| {
            i.viewport().fullscreen != Some(true) && i.viewport().maximized != Some(true)
        })
    }) else {
        return;
    };
    if !ctx.input(|i| i.pointer.primary_down()) {
        ctx.data_mut(|d| d.remove::<DragSize>(id));
    }
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    let point = (win.min + pos.to_vec2()) * zoom;
    let drag = ctx.data(|d| d.get_temp::<DragSize>(id));
    let side = |x: f32, max: f32| {
        if x < 7. {
            -1.
        } else if x > max - 7. {
            1.
        } else {
            0.
        }
    };
    let screen = ctx.screen_rect();
    let e = drag
        .map(|d| d.edge)
        .unwrap_or_else(|| vec2(side(pos.x, screen.width()), side(pos.y, screen.height())));
    if e == Vec2::ZERO {
        return;
    }
    ctx.set_cursor_icon(if e.x == 0. {
        CursorIcon::ResizeVertical
    } else if e.y == 0. {
        CursorIcon::ResizeHorizontal
    } else if e.x == e.y {
        CursorIcon::ResizeNwSe
    } else {
        CursorIcon::ResizeNeSw
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.data_mut(|d| {
            d.insert_temp(
                id,
                DragSize {
                    start: Rect::from_min_max(win.min * zoom, win.max * zoom),
                    pointer: point,
                    edge: e,
                },
            )
        });
    } else if let Some(d) = drag.filter(|_| ctx.input(|i| i.pointer.delta() != Vec2::ZERO)) {
        let target = d.bounds(point);
        if e.x < 0. || e.y < 0. {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target.min / zoom));
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(target.size() / zoom));
    }
}
#[test]
fn resize_anchors_opposite_corner() {
    let d = DragSize {
        start: Rect::from_min_max(pos2(10., 20.), pos2(810., 620.)),
        pointer: pos2(10., 20.),
        edge: vec2(-1., -1.),
    };
    let r = d.bounds(pos2(790., 600.));
    assert_eq!(r.max, d.start.max);
    assert_eq!(r.size(), vec2(320., 260.));
}
