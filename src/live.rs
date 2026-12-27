use super::*;
mod advanced;
mod cinema;

#[derive(Default)]
pub(super) struct Live {
    queue: Vec<Channel>,
    index: usize,
    retries: u8,
    progress: Option<f64>,
    texture: Option<TextureHandle>,
    pub collapsed: bool,
    pub(super) fullscreen: bool,
    exhausted: bool,
    pub(super) hud: Option<f64>,
    tools: advanced::Controls,
}

fn candidates(channels: &[Channel], i: usize, hits: &[usize]) -> Vec<Channel> {
    let mut result = vec![channels[i].clone()];
    let key = variant(&channels[i].name).0;
    let mut seen = HashSet::from([channels[i].url.clone()]);
    let mut add = |c: &Channel| {
        if seen.insert(c.url.clone()) {
            result.push(c.clone());
        }
    };
    for c in channels {
        if !key.is_empty() && variant(&c.name).0 == key {
            add(c)
        }
    }
    for &j in hits.iter().take(10) {
        add(&channels[j])
    }
    result
}

impl Live {
    fn recover(&mut self) -> bool {
        if self.retries == 0 {
            self.retries = 1;
            return true;
        }
        if self.index + 1 < self.queue.len() {
            self.index += 1;
            self.retries = 0;
            return true;
        }
        self.exhausted = true;
        false
    }
}
impl App {
    pub(super) fn play(&mut self, i: usize, hits: &[usize]) {
        let queue = candidates(&self.channels, i, hits);
        self.live = Live {
            queue,
            ..Default::default()
        };
        self.tune()
    }
    fn tune(&mut self) {
        if self.player.is_none() {
            self.player = player::Player::new()
        }
        let c = &self.live.queue[self.live.index];
        let Some(p) = &self.player else {
            self.feedback = "Player unavailable. Check libmpv-2.dll beside SportsHub.".into();
            return;
        };
        self.playing = c.name.clone();
        p.send(&[
            "set",
            "mute",
            if self.live.tools.audio == 0 {
                "no"
            } else {
                "yes"
            },
        ]);

        self.live.texture = None;
        self.live.hud = None;
        self.live.progress = None;
        self.started = Instant::now();
        self.paused = false;
        self.live.exhausted = !p.send(&["loadfile", &c.url, "replace"]);
        p.send(&["set", "pause", "no"]);
    }
    pub(super) fn stop_video(&mut self) {
        if let Some(p) = &self.player {
            p.send(&["stop"]);
        }
        self.playing.clear();
        self.live = Live::default();
    }
    pub(super) fn monitor(&mut self, ctx: &Context) {
        self.shortcuts(ctx);
        if self.live.fullscreen
            && !self.live.tools.controls
            && !self.live.tools.picker
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.live.fullscreen = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if self.playing.is_empty() {
            return;
        }
        self.update_tiles(ctx);
        let Some(p) = &mut self.player else { return };
        ctx.request_repaint_after(Duration::from_millis(
            if self.live.tools.extra.is_empty() && (self.paused || self.live.exhausted) {
                200
            } else if self.live.collapsed && !self.live.tools.pip {
                100
            } else {
                33
            },
        ));
        if self.live.exhausted {
            return;
        }
        self.paused = p.flag("pause") == Some(true);
        let pos = p.seconds();
        let unchanged = pos == self.live.progress;
        if self.paused || (pos.is_some() && pos != self.live.progress) {
            self.started = Instant::now();
            self.live.progress = pos;
        }
        let elapsed = self.started.elapsed().as_secs();
        if (elapsed >= 2 && p.flag("idle-active") == Some(true)) || elapsed >= 15 {
            if self.live.recover() {
                self.tune()
            } else {
                p.send(&["stop"]);
            }
            return;
        }

        let width =
            ((ctx.screen_rect().width() * ctx.pixels_per_point()) as usize).clamp(320, 1920) / 32
                * 32;
        let width = if self.live.tools.pip {
            768
        } else if self.live.collapsed {
            160
        } else if !self.live.tools.extra.is_empty() {
            width.min(960)
        } else {
            width
        };
        if (self.paused || unchanged && pos.is_some())
            && self
                .live
                .texture
                .as_ref()
                .is_some_and(|t| t.size()[0] == width)
        {
            return;
        }
        if let Some(frame) = p.frame(width, width * 9 / 16) {
            if let Some(tex) = &mut self.live.texture {
                tex.set(frame, TextureOptions::LINEAR)
            } else {
                self.live.texture = Some(ctx.load_texture("live", frame, TextureOptions::LINEAR))
            }
        }
    }
    pub(super) fn video(&mut self, ui: &mut Ui) {
        if !self.live.tools.extra.is_empty() {
            self.grid_video(ui);
            return;
        }
        let r = ui.available_rect_before_wrap();
        ui.painter().rect_filled(r, 12., Color32::BLACK);
        if let Some(t) = &self.live.texture {
            let size = t.size_vec2();
            let rect = Rect::from_center_size(
                r.center(),
                size * (r.width() / size.x).min(r.height() / size.y),
            );
            ui.painter().image(
                t.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        if self.live.exhausted || self.live.progress.is_none() {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                if self.live.exhausted {
                    "Stream unavailable · Retry or choose another source"
                } else if self.live.retries > 0 {
                    "Reconnecting…"
                } else {
                    "Connecting…"
                },
                FontId::proportional(18.),
                M,
            );
        }
    }
    pub(super) fn island(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("island")
            .frame(Frame::NONE.inner_margin(10))
            .show(ctx, |ui| {
                if ui.available_width() < 580. {
                    ui.horizontal(|ui| {
                        if ui.button("Expand").clicked() {
                            self.live.collapsed = false;
                            self.live.tools.pip = false;
                        }
                        if ui
                            .button(front::symbol(if self.paused { 0xe768 } else { 0xe769 }))
                            .on_hover_text(if self.paused { "Play" } else { "Pause" })
                            .clicked()
                        {
                            if let Some(p) = &self.player {
                                p.send(&["cycle", "pause"]);
                            }
                        }
                        if ui
                            .button(front::symbol(0xe71a))
                            .on_hover_text("Stop")
                            .clicked()
                        {
                            self.stop_video();
                        }
                        ui.add(Label::new(&self.playing).truncate());
                    });
                    return;
                }
                let compact = self.live.collapsed;
                let w = ui
                    .available_width()
                    .min(if compact { 1500. } else { 1080. });
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - w) / 2.).max(0.));
                    Frame::NONE
                        .fill(self.paper())
                        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(3)))
                        .corner_radius(12)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                            ui.visuals_mut().widgets.inactive.weak_bg_fill =
                                Color32::from_white_alpha(3);
                            ui.visuals_mut().widgets.hovered.weak_bg_fill =
                                Color32::from_white_alpha(40);
                            ui.set_width((w - 30.).max(100.));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().interact_size.y = 30.;
                                if compact {
                                    if let Some(t) = &self.live.texture {
                                        ui.image((t.id(), vec2(64., 36.)));
                                    }
                                }

                                if ui
                                    .button(front::symbol(if compact { 0xe740 } else { 0xe73f }))
                                    .on_hover_text(if compact { "Expand" } else { "Browse" })
                                    .clicked()
                                {
                                    if self.live.fullscreen {
                                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                                        self.live.fullscreen = false;
                                    }
                                    self.live.collapsed = !compact;
                                    self.live.tools.pip = false;
                                }
                                ui.add_sized(
                                    [w * 0.23, 30.],
                                    Label::new(
                                        RichText::new(&self.playing).strong().color(self.accent()),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&self.playing);
                                if self.live.exhausted {
                                    if ui.button("Retry").clicked() {
                                        self.live.retries = 0;
                                        self.tune()
                                    }
                                } else if let Some(p) = &self.player {
                                    if ui
                                        .button(front::symbol(if self.paused {
                                            0xe768
                                        } else {
                                            0xe769
                                        }))
                                        .on_hover_text(if self.paused { "Play" } else { "Pause" })
                                        .clicked()
                                    {
                                        p.send(&["cycle", "pause"]);
                                    }
                                    if let Some(sound) = self.active_player() {
                                        let muted = sound.flag("mute") == Some(true);
                                        if ui
                                            .button(front::symbol(if muted {
                                                0xe74f
                                            } else {
                                                0xe767
                                            }))
                                            .on_hover_text(if muted { "Unmute" } else { "Mute" })
                                            .clicked()
                                        {
                                            sound.send(&["cycle", "mute"]);
                                        }
                                        if w > 760. {
                                            let mut volume =
                                                sound.number("volume").unwrap_or(100.) as f32;
                                            ui.spacing_mut().slider_width = 90.;
                                            if ui
                                                .add(
                                                    Slider::new(&mut volume, 0.0..=100.)
                                                        .show_value(false),
                                                )
                                                .changed()
                                            {
                                                sound.send(&[
                                                    "set",
                                                    "volume",
                                                    &volume.round().to_string(),
                                                ]);
                                            }
                                        }
                                    }
                                }
                                if w > 850. {
                                    ui.add_space((w * 0.77 - 610.).max(0.));
                                }
                                let mut choice = self.live.index;
                                let tier = variant(&self.playing).1;
                                ComboBox::from_id_salt("variants")
                                    .selected_text(if tier == "Auto" { "Sources" } else { tier })
                                    .width(80.)
                                    .show_ui(ui, |ui| {
                                        for (j, c) in self.live.queue.iter().enumerate() {
                                            ui.selectable_value(&mut choice, j, &c.name);
                                        }
                                    });
                                if choice != self.live.index {
                                    self.live.index = choice;
                                    self.live.retries = 0;
                                    self.tune()
                                }
                                if !compact
                                    && ui
                                        .button(if self.live.fullscreen {
                                            "Window"
                                        } else {
                                            "Fullscreen"
                                        })
                                        .clicked()
                                {
                                    self.live.fullscreen = !self.live.fullscreen;
                                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                                        self.live.fullscreen,
                                    ));
                                }
                                if ui
                                    .button(front::symbol(0xe8a7))
                                    .on_hover_text("Picture in picture (P)")
                                    .clicked()
                                {
                                    self.toggle_pip(ctx);
                                }
                                if ui
                                    .button(front::symbol(0xe9e9))
                                    .on_hover_text("Controls")
                                    .clicked()
                                {
                                    self.live.tools.controls = !self.live.tools.controls;
                                }
                                if ui
                                    .button(front::symbol(0xe71a))
                                    .on_hover_text("Stop")
                                    .clicked()
                                {
                                    if self.live.fullscreen {
                                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                                    }
                                    self.stop_video()
                                }
                            });
                        });
                });
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_order() {
        let list = ["Sky HD", "Sky SD", "Other", "Sky HD"].map(|name| Channel {
            name: name.into(),
            url: name.into(),
            ..Default::default()
        });
        let queue = candidates(&list, 0, &[2, 0]);
        assert_eq!(
            queue.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Sky HD", "Sky SD", "Other"]
        );
        let mut live = Live {
            queue,
            ..Default::default()
        };
        for i in [0, 1, 1, 2, 2] {
            assert!(live.recover());
            assert_eq!(live.index, i)
        }
        assert!(!live.recover());
        assert!(live.exhausted);
    }
}
