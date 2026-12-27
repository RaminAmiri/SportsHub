use super::*;

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
    Sound,
    Mute,
    Pip,
    Full,
    Back,
    Stop,
    Options,
}
fn button(ui: &mut Ui, icon: Icon, title: &str, side: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let p = ui.painter();
    let c = r.center();
    let main = matches!(icon, Icon::Play | Icon::Pause);
    if main || res.hovered() {
        p.circle_filled(
            c,
            side * 0.49,
            if main {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(48)
            },
        );
    }
    let color = if main { Color32::BLACK } else { Color32::WHITE };
    let stroke = Stroke::new(2_f32, color);
    let pt = |x: f32, y: f32| c + vec2(x, y) * side / 40.;
    let line = |x, y, a, b| {
        p.line_segment([pt(x, y), pt(a, b)], stroke);
    };
    match icon {
        Icon::Back => {
            line(-10., 0., 10., 0.);
            line(-10., 0., -2., -8.);
            line(-10., 0., -2., 8.);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![pt(-5., -8.), pt(8., 0.), pt(-5., 8.)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [-4., 4.] {
                p.rect_filled(Rect::from_center_size(pt(x, 0.), vec2(4., 15.)), 1, color);
            }
        }
        Icon::Full => {
            for a in [-1., 1.] {
                for b in [-1., 1.] {
                    line(a * 10., b * 8., a * 4., b * 8.);
                    line(a * 10., b * 8., a * 10., b * 2.);
                }
            }
        }
        Icon::Pip => {
            p.rect_stroke(
                Rect::from_min_max(pt(-11., -8.), pt(11., 8.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            p.rect_filled(Rect::from_min_max(pt(0., -1.), pt(7., 4.)), 1, color);
        }
        Icon::Sound | Icon::Mute => {
            p.add(Shape::convex_polygon(
                vec![
                    pt(-11., -4.),
                    pt(-7., -4.),
                    pt(-1., -9.),
                    pt(-1., 9.),
                    pt(-7., 4.),
                    pt(-11., 4.),
                ],
                color,
                Stroke::NONE,
            ));
            if matches!(icon, Icon::Mute) {
                line(4., -4., 11., 4.);
                line(4., 4., 11., -4.)
            } else {
                for radius in [6., 10.] {
                    p.add(Shape::line(
                        (0..=12)
                            .map(|i| {
                                let a = i as f32 / 6. - 1.;
                                pt(radius * a.cos(), radius * a.sin())
                            })
                            .collect(),
                        stroke,
                    ));
                }
            }
        }
        Icon::Stop => {
            p.rect_filled(
                Rect::from_center_size(c, Vec2::splat(side * 0.36)),
                3,
                color,
            );
        }
        Icon::Options => {
            for y in [-7., 0., 7.] {
                line(-10., y, 10., y);
                p.circle_filled(pt(if y == 0. { 5. } else { -5. }, y), 3., color);
            }
        }
    }
    res.on_hover_text(title)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

fn shade(ui: &Ui, r: Rect, top: bool) {
    let mut m = Mesh::default();
    for (y, v) in [(r.top(), top), (r.bottom(), !top)] {
        for x in [r.left(), r.right()] {
            m.colored_vertex(
                pos2(x, y),
                Color32::from_black_alpha(if v { 225 } else { 0 }),
            );
        }
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    ui.painter().add(Shape::mesh(m));
}
impl App {
    fn display_mode(&mut self, ctx: &Context, full: bool) {
        self.live.fullscreen = full;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(full));
    }
    pub(crate) fn overlay(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let r = ui.max_rect();
        if !self.live.fullscreen && !self.live.tools.controls && !self.live.tools.picker {
            let left = if r.width() < 620. { 49. } else { 72. };
            let header =
                Rect::from_min_max(r.min + vec2(left, 6.), pos2(r.right() - 7., r.top() + 56.));
            let drag = ui.interact(header, Id::new("playback-header"), Sense::click_and_drag());
            if drag.drag_started_by(PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| {
            i.pointer.delta() != Vec2::ZERO || i.pointer.any_down() || !i.keys_down.is_empty()
        }) || self.live.hud.is_none()
        {
            self.live.hud = Some(now)
        }
        let visible = now - self.live.hud.unwrap_or(now) < 2.8
            || self.paused
            || self.live.exhausted
            || self.live.tools.controls
            || ctx.memory(|m| m.any_popup_open());
        let opacity = ctx.animate_bool_with_time(Id::new("cinema"), visible, 0.22);
        let compact = r.width() < 620.;
        let pad = if compact { 10. } else { 24. };
        let side = if compact { 33. } else { 42. };
        let grid = !self.live.tools.extra.is_empty();
        if !grid {
            let area = if visible {
                r.shrink2(vec2(4., (r.height() * 0.3).min(88.)))
            } else {
                r
            };
            let hit = ui.interact(area, Id::new("video-hit"), Sense::click());
            if hit.double_clicked() {
                self.display_mode(&ctx, !self.live.fullscreen)
            } else if hit.clicked() && visible {
                if let Some(p) = &self.player {
                    p.send(&["cycle", "pause"]);
                }
            }
        }
        if opacity < 0.01 {
            if self.live.fullscreen {
                ctx.set_cursor_icon(CursorIcon::None)
            }
            return;
        }
        ui.set_opacity(opacity);
        let pos = r.bottom() - side - 11.;
        let y = pos - 15.;
        shade(
            ui,
            Rect::from_min_max(pos2(r.left(), (y - 105.).max(r.top())), r.max),
            false,
        );
        if !grid {
            shade(
                ui,
                Rect::from_min_size(r.min, vec2(r.width(), r.height().min(105.))),
                true,
            );
            let mut head = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        r.min + vec2(pad, 10.),
                        vec2(r.width() - 2. * pad, side),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if button(&mut head, Icon::Back, "Browse while watching", side) {
                self.display_mode(&ctx, false);
                self.live.collapsed = true;
                self.live.tools.controls = false;
            }
            let (mark, _) = head.allocate_exact_size(Vec2::splat(side * 0.74), Sense::hover());
            style::logo(&head, mark);
            head.add(
                Label::new(
                    RichText::new(&self.playing)
                        .strong()
                        .size(if compact { 16. } else { 22. })
                        .color(Color32::WHITE),
                )
                .truncate(),
            );
        }
        let track = Rect::from_min_max(pos2(r.left() + pad, y - 9.), pos2(r.right() - pad, y + 9.));
        let seek = ui.interact(track, Id::new("scrub"), Sense::click_and_drag());
        let p = ui.painter();
        let range = self.player.as_ref().and_then(|p| p.range());
        let mut ratio = 1.;
        if let Some((lo, hi)) = range {
            ratio = ((self.live.progress.unwrap_or(hi) - lo) / (hi - lo)).clamp(0., 1.) as f32;
            if let Some(pt) = seek.interact_pointer_pos().or_else(|| {
                seek.drag_stopped()
                    .then(|| ctx.pointer_latest_pos())
                    .flatten()
            }) {
                ratio = ((pt.x - track.left()) / track.width()).clamp(0., 1.);
                if seek.drag_stopped() || seek.clicked() {
                    if let Some(player) = &self.player {
                        player.seek(lo + (hi - lo) * ratio as f64);
                    }
                }
            }
            if seek.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        let x = track.left() + ratio * track.width();
        let hot = self.accent();
        p.line_segment(
            [track.left_center(), track.right_center()],
            Stroke::new(4_f32, Color32::from_white_alpha(100)),
        );
        p.line_segment([track.left_center(), pos2(x, y)], Stroke::new(4_f32, hot));
        p.circle_filled(pos2(x, y), if seek.hovered() { 7. } else { 5. }, hot);
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(r.left() + pad, pos),
                    vec2(r.width() - 2. * pad, side),
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = if compact { 2. } else { 8. };
        if self.live.exhausted {
            if bar.button("Retry").clicked() {
                self.live.retries = 0;
                self.tune()
            }
        } else if button(
            &mut bar,
            if self.paused { Icon::Play } else { Icon::Pause },
            "Play / Pause   Space",
            side,
        ) {
            if let Some(p) = &self.player {
                p.send(&["cycle", "pause"]);
            }
        }
        if let Some(p) = self.active_player() {
            let mute = p.flag("mute") == Some(true);
            if button(
                &mut bar,
                if mute { Icon::Mute } else { Icon::Sound },
                "Mute   M",
                side,
            ) {
                p.send(&["cycle", "mute"]);
            }
            if r.width() > 760. {
                let mut vol = p.number("volume").unwrap_or(100.) as f32;
                bar.spacing_mut().slider_width = 82.;
                if bar
                    .add(Slider::new(&mut vol, 0.0..=100.).show_value(false))
                    .changed()
                {
                    p.send(&["set", "volume", &vol.round().to_string()]);
                }
            }
        }
        if r.width() > 405. && !grid {
            if bar
                .add(
                    Button::new(RichText::new("●  LIVE").strong().color(Color32::WHITE))
                        .fill(style::rgb(0xC62D20)),
                )
                .on_hover_text("Jump to live   L")
                .clicked()
            {
                if let Some(p) = &self.player {
                    if let Some((_, hi)) = range {
                        p.seek(hi);
                        p.send(&["set", "pause", "no"]);
                    }
                }
            }
        }
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, Icon::Full, "Fullscreen   F", side) {
                self.display_mode(&ctx, !self.live.fullscreen)
            }
            if button(ui, Icon::Options, "Playback controls", side) {
                self.live.tools.controls = !self.live.tools.controls;
            }
            if button(ui, Icon::Pip, "Picture in picture   P", side) {
                self.toggle_pip(&ctx)
            }
            if button(ui, Icon::Stop, "Stop", side) {
                self.display_mode(&ctx, false);
                self.stop_video();
                return;
            }
            if grid && ui.button("Browse").clicked() {
                self.display_mode(&ctx, false);
                self.live.collapsed = true;
            }
        });
    }
}
