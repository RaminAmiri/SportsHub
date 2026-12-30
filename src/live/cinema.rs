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

    Options,
}
fn button(ui: &mut Ui, icon: Icon, title: &str, side: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let p = ui.painter();
    let c = r.center();
    let main = matches!(icon, Icon::Play | Icon::Pause);
    let lift = ui.ctx().animate_bool_with_time(res.id, res.hovered(), 0.14);
    if main || lift > 0. || matches!(icon, Icon::Back) {
        p.circle_filled(
            c,
            side * (0.45 + 0.04 * lift),
            if main {
                Color32::WHITE
            } else {
                if !matches!(icon, Icon::Back) {
                    Color32::from_white_alpha((24. * lift) as u8)
                } else {
                    Color32::from_black_alpha(135 + (55. * lift) as u8)
                }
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
        if !self.live.fullscreen && !self.live.tools.controls {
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
        let visible = self
            .playback
            .show_controls(now - self.live.hud.unwrap_or(now))
            || self.paused
            || self.live.loading()
            || self.live.exhausted
            || self.live.tools.controls
            || ctx.memory(|m| m.any_popup_open());
        let opacity = ctx.animate_bool_with_time(Id::new("cinema"), visible, 0.22);
        let compact = r.width() < 620.;
        let pad = if compact { 10. } else { 24. };
        let side = if compact { 33. } else { 42. };

        {
            let area = if visible {
                r.shrink2(vec2(9., (r.height() * 0.3).min(88.)))
            } else {
                r.shrink(9.)
            };
            let hit = ui.interact(area, Id::new("video-hit"), Sense::click());
            if self.playback.wheel
                && hit.hovered()
                && !self.live.tools.controls
                && !ctx.memory(|m| m.any_popup_open())
            {
                let delta = ctx.input(|i| {
                    if i.modifiers.is_none() {
                        i.raw_scroll_delta.y
                    } else {
                        0.
                    }
                });
                if delta != 0. {
                    if let Some(p) = &self.player {
                        let vol = (p.number("volume").unwrap_or(100.) + 5. * delta.signum() as f64)
                            .round()
                            .clamp(0., 100.) as u8;
                        p.send(&["set", "volume", &vol.to_string()]);
                        p.send(&["set", "mute", "no"]);
                        self.live.volume_hint = Some((now, vol));
                        self.live.hud = Some(now);
                    }
                }
            }
            if hit.double_clicked() && self.playback.double_full {
                self.display_mode(&ctx, !self.live.fullscreen)
            } else if hit.clicked() && visible && !self.live.loading() {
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
        let pos = r.bottom() - side - if compact { 12. } else { 20. };
        let y = pos - if compact { 12. } else { 18. };
        shade(
            ui,
            Rect::from_min_max(pos2(r.left(), (y - 105.).max(r.top())), r.max),
            false,
        );
        {
            shade(
                ui,
                Rect::from_min_size(r.min, vec2(r.width(), r.height().min(105.))),
                true,
            );
            let mut head = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        r.min + vec2(pad, if compact { 10. } else { 17. }),
                        vec2(r.width() - 2. * pad, side),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if button(&mut head, Icon::Back, "Back · Stop playback", side) {
                self.display_mode(&ctx, false);
                self.stop_video();
                return;
            }
            if self.live.loading() {
                head.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, Icon::Options, "Playback controls", side) {
                        self.live.tools.controls = !self.live.tools.controls;
                    }
                });
                return;
            }
            head.add_space(if compact { 2. } else { 7. });
            let (category, title) = self
                .live
                .fixture
                .as_ref()
                .map(|(league, title)| (league.as_str(), title.as_str()))
                .unwrap_or(("Live TV", self.playing.as_str()));
            let left = head.available_rect_before_wrap().left_center();
            let available = head.available_width();
            let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                title.into(),
                FontId::new(
                    if compact { 15. } else { 20. },
                    FontFamily::Name("Medium".into()),
                ),
                Color32::WHITE,
            );
            job.wrap.max_width = available;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let title = head.painter().layout_job(job);
            head.painter()
                .with_clip_rect(head.available_rect_before_wrap())
                .text(
                    left - vec2(0., side * 0.29),
                    Align2::LEFT_CENTER,
                    category.to_uppercase(),
                    FontId::new(
                        if compact { 10. } else { 12. },
                        FontFamily::Name("Medium".into()),
                    ),
                    self.accent(),
                );
            head.painter().galley(
                left + vec2(0., side * 0.19 - title.size().y * 0.5),
                title,
                Color32::WHITE,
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
        let focus = ctx.animate_bool_with_time(
            seek.id.with("expand"),
            seek.hovered() || seek.dragged(),
            0.13,
        );
        let thickness = 3_f32 + 2. * focus;
        if let Some((start, vol)) = self.live.volume_hint.filter(|(t, _)| now - t < 1.) {
            let fade = ((1. - (now - start)) * 4.).clamp(0., 1.) as f32;
            let c = pos2(r.center().x, y - 42.);
            p.rect_filled(
                Rect::from_center_size(c, vec2(124., 34.)),
                17,
                Color32::from_black_alpha(200).gamma_multiply(fade),
            );
            p.text(
                c,
                Align2::CENTER_CENTER,
                format!("Volume   {vol}%"),
                FontId::proportional(15.),
                Color32::WHITE.gamma_multiply(fade),
            );
        }
        if range.is_some() {
            p.line_segment(
                [track.left_center(), track.right_center()],
                Stroke::new(thickness, Color32::from_white_alpha(90)),
            );
            p.line_segment(
                [track.left_center(), pos2(x, y)],
                Stroke::new(thickness, hot),
            );
            p.circle_filled(pos2(x, y), 5. + 2. * focus, hot);
            if let (Some((lo, hi)), Some(pt)) = (
                range,
                seek.hover_pos().or_else(|| seek.interact_pointer_pos()),
            ) {
                let px = pt.x.clamp(track.left(), track.right());
                let seconds =
                    ((hi - lo) * ((track.right() - px) / track.width()) as f64).round() as u64;
                let label = if seconds == 0 {
                    "LIVE".into()
                } else {
                    format!("−{}:{:02}", seconds / 60, seconds % 60)
                };
                let c = pos2(px.clamp(track.left() + 38., track.right() - 38.), y - 28.);
                p.rect_filled(
                    Rect::from_center_size(c, vec2(76., 28.)),
                    14,
                    Color32::from_black_alpha(215),
                );
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.),
                    Color32::WHITE,
                );
                p.circle_filled(pos2(px, y), 3., Color32::WHITE);
            }
        }
        let wide = r.width() > 640.;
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
                self.live.index = 0;
                self.tune()
            }
        } else if button(
            &mut bar,
            if self.paused { Icon::Play } else { Icon::Pause },
            "Play / Pause",
            side,
        ) {
            if let Some(p) = &self.player {
                p.send(&["cycle", "pause"]);
            }
        }
        if let Some(p) = self.player.as_ref() {
            let mute = p.flag("mute") == Some(true);
            if button(
                &mut bar,
                if mute { Icon::Mute } else { Icon::Sound },
                "Mute",
                side,
            ) {
                p.send(&["cycle", "mute"]);
            }
            if r.width() > 560. {
                let mut vol = p.number("volume").unwrap_or(100.) as f32;
                let (rect, hit) = bar.allocate_exact_size(vec2(98., 30.), Sense::click_and_drag());
                let track = rect.shrink2(vec2(7., 13.));
                if let Some(pt) = hit.interact_pointer_pos() {
                    vol = ((pt.x - track.left()) / track.width()).clamp(0., 1.) * 100.;
                    p.send(&["set", "volume", &vol.round().to_string()]);
                    if mute {
                        p.send(&["set", "mute", "no"]);
                    }
                }
                let thumb = pos2(
                    track.left() + track.width() * (vol / 100.).clamp(0., 1.),
                    track.center().y,
                );
                let paint = bar.painter();
                paint.rect_filled(track, 2, Color32::from_white_alpha(105));
                paint.line_segment(
                    [track.left_center(), thumb],
                    Stroke::new(4_f32, Color32::WHITE),
                );
                paint.circle_filled(
                    thumb,
                    if hit.hovered() || hit.dragged() {
                        7.
                    } else {
                        5.5
                    },
                    Color32::WHITE,
                );
                hit.on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("{vol:.0}%"));
            }
        }
        if bar.available_width() > side * 3. + 120. && !self.live.exhausted {
            let delay = range
                .zip(self.live.progress)
                .map(|((_, hi), now)| (hi - now).max(0.) as u64)
                .unwrap_or(0);
            let behind = delay > 5;
            let label = if behind {
                format!("−{}:{:02}", delay / 60, delay % 60)
            } else {
                "LIVE".into()
            };
            let (badge, response) = bar.allocate_exact_size(vec2(78., 29.), Sense::click());
            let p = bar.painter();
            p.rect_filled(
                badge,
                15,
                Color32::from_black_alpha(if response.hovered() { 210 } else { 140 }),
            );
            p.rect_stroke(
                badge,
                15,
                Stroke::new(1_f32, Color32::from_white_alpha(44)),
                StrokeKind::Inside,
            );
            p.circle_filled(
                badge.left_center() + vec2(15., 0.),
                4.,
                if behind { hot } else { style::rgb(0xff484f) },
            );
            p.text(
                badge.center() + vec2(6., 0.),
                Align2::CENTER_CENTER,
                label,
                FontId::new(12., FontFamily::Name("Medium".into())),
                Color32::WHITE,
            );
            if response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Jump to live   L")
                .clicked()
            {
                if let (Some(p), Some((_, hi))) = (&self.player, range) {
                    p.seek(hi);
                    p.send(&["set", "pause", "no"]);
                }
            }
        }
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, Icon::Full, "Fullscreen", side) {
                self.display_mode(&ctx, !self.live.fullscreen)
            }
            if button(ui, Icon::Pip, "Picture in picture", side) {
                self.toggle_pip(&ctx)
            }
            let (rect, hit) =
                ui.allocate_exact_size(vec2(if wide { 116. } else { side }, side), Sense::click());
            let hover =
                ui.ctx()
                    .animate_bool_with_time(hit.id, hit.hovered(), style::motion(ui, 0.15));
            let paint = ui.painter();
            let bg = Color32::from_black_alpha(148).lerp_to_gamma(hot.gamma_multiply(0.32), hover);
            paint.rect_filled(rect, 14, bg);
            paint.rect_stroke(
                rect,
                14,
                Stroke::new(1_f32, Color32::from_white_alpha(55)),
                StrokeKind::Inside,
            );
            let c = if wide {
                rect.left_center() + vec2(23., 0.)
            } else {
                rect.center()
            };
            for y in [0., 5., 10.] {
                let center = c + vec2(0., y - 5.);
                let mut points = vec![
                    center + vec2(-9., 0.),
                    center + vec2(0., 5.),
                    center + vec2(9., 0.),
                ];
                if y == 0. {
                    points.push(center - vec2(0., 5.));
                    points.push(points[0]);
                }
                paint.add(Shape::line(points, Stroke::new(1.7_f32, Color32::WHITE)));
            }
            if wide {
                paint.text(
                    rect.left_center() + vec2(42., 0.),
                    Align2::LEFT_CENTER,
                    "Streams",
                    FontId::new(14., FontFamily::Name("Medium".into())),
                    Color32::WHITE,
                );
            }
            if hit
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Streams, audio and subtitles")
                .clicked()
            {
                self.live.tools.controls = !self.live.tools.controls;
            }
        });
    }
}
