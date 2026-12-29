use super::*;
mod advanced;
mod cinema;
mod intro;

#[derive(Default)]
pub(super) struct Live {
    queue: Vec<Channel>,
    index: usize,
    retries: u8,
    healthy_since: Option<Instant>,
    failed_load: bool,
    pending_width: Option<(usize, Instant)>,
    progress: Option<f64>,
    texture: Option<TextureHandle>,
    teams: Option<std::sync::Arc<[Team; 2]>>,
    pub(super) fixture: Option<(String, String)>,
    pub(super) fullscreen: bool,
    exhausted: bool,
    pub(super) startup_error: Option<Instant>,
    pub(super) hud: Option<f64>,
    tools: advanced::Controls,
    volume_hint: Option<(f64, u8)>,
}

fn candidates(
    channels: &[Channel],
    stations: &[Station],
    i: usize,
    hits: &[usize],
) -> Vec<Channel> {
    let mut result = vec![channels[i].clone()];
    let key = variant(&channels[i].name).0;
    let mut seen = HashSet::from([channels[i].url.clone()]);
    let mut add = |c: &Channel| {
        if seen.insert(c.url.clone()) {
            result.push(c.clone());
        }
    };
    for (j, c) in channels.iter().enumerate() {
        if !key.is_empty()
            && stations
                .get(j)
                .map_or_else(|| variant(&c.name).0 == key, |s| s.variant == key)
        {
            add(c)
        }
    }
    for &j in hits.iter().take(10) {
        if let Some(c) = channels.get(j) {
            add(c)
        }
    }
    result
}

impl Live {
    pub(super) fn in_pip(&self) -> bool {
        self.tools.pip
    }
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
        let queue = candidates(&self.channels, &self.stations, i, hits);
        self.live = Live {
            queue,
            ..Default::default()
        };
        self.tune()
    }
    fn tune(&mut self) {
        if self.player.is_none() {
            self.player = player::Player::new();
            if self.playback.remember {
                if let Some(p) = &self.player {
                    p.send(&["set", "volume", &self.playback.volume.to_string()]);
                }
            }
        }
        let c = &self.live.queue[self.live.index];
        let Some(p) = &self.player else {
            self.live.startup_error = Some(Instant::now());
            self.feedback = "Player unavailable. Check libmpv-2.dll beside SportsHub.".into();
            return;
        };
        self.playing = c.name.clone();
        p.configure_buffer(self.buffer_seconds);
        p.send(&[
            "set",
            "hwdec",
            if self.hardware { "auto-copy" } else { "no" },
        ]);
        self.live.texture = None;
        self.live.hud = None;
        self.live.progress = None;
        self.started = Instant::now();
        self.paused = false;
        self.live.exhausted = false;
        self.live.healthy_since = None;
        self.live.failed_load = !p.send(&["loadfile", &c.url, "replace"]);
        p.send(&["set", "pause", "no"]);
    }
    pub(super) fn remember_volume(&mut self) {
        if self.playback.remember && !self.playing.is_empty() {
            if let Some(v) = self.player.as_ref().and_then(|p| p.number("volume")) {
                let value = v.round().clamp(0., 100.) as u8;
                if value != self.playback.volume {
                    self.playback.volume = value;
                    self.save_config();
                }
            }
        }
    }
    pub(super) fn stop_video(&mut self) {
        self.remember_volume();
        if let Some(p) = &self.player {
            p.send(&["stop"]);
        }
        self.playing.clear();
        self.paused = false;
        self.live = Live::default();
    }
    pub(super) fn monitor(&mut self, ctx: &Context) {
        self.shortcuts(ctx);
        if self.live.fullscreen
            && !self.live.tools.controls
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.live.fullscreen = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if self.playing.is_empty() {
            return;
        }

        let Some(p) = &mut self.player else { return };
        ctx.request_repaint_after(Duration::from_millis(
            if self.paused || self.live.exhausted {
                200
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
        if self.paused || unchanged && self.started.elapsed().as_secs() > 2 {
            self.live.healthy_since = None;
        } else if !unchanged
            && pos.is_some()
            && self
                .live
                .healthy_since
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                >= 30
        {
            self.live.retries = 0;
        }
        let elapsed = self.started.elapsed().as_secs();
        let timeout = if self.live.progress.is_none() && self.live.index + 1 < self.live.queue.len()
        {
            9
        } else {
            15
        };
        if self.live.failed_load
            || (!self.paused
                && ((elapsed >= 2 && p.flag("idle-active") == Some(true)) || elapsed >= timeout))
        {
            if self.live.recover() {
                self.tune()
            } else {
                p.send(&["stop"]);
            }
            return;
        }

        // Skip the video copy while the opening graphic covers the player.
        if self.live.progress.is_none() && !self.live.tools.pip {
            return;
        }
        if !self.live.tools.pip && ctx.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        let width = if self.live.tools.pip {
            768
        } else {
            frame_width(ctx.screen_rect().size() * ctx.pixels_per_point())
        };
        // Scale the last stable texture while dragging. Reallocate once the size settles.
        let width = if let Some(t) = &self.live.texture {
            let old = t.size()[0];
            if width == old {
                self.live.pending_width = None;
                old
            } else {
                if self.live.pending_width.map(|v| v.0) != Some(width) {
                    self.live.pending_width = Some((width, Instant::now()));
                }
                if self
                    .live
                    .pending_width
                    .is_some_and(|v| v.1.elapsed().as_millis() >= 140)
                {
                    width
                } else {
                    old
                }
            }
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
        let r = ui.available_rect_before_wrap();
        ui.painter().rect_filled(r, 12., Color32::BLACK);
        if self.live.loading() {
            self.match_intro(ui, r);
            return;
        }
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
        if self.live.exhausted {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "Stream unavailable · Retry or choose another source",
                FontId::proportional(18.),
                M,
            );
        }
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
        let queue = candidates(&list, &Station::index(&list), 0, &[2, 0, 99]);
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

// Round up to a complete 32-pixel block to retain detail at fractional DPI.
fn frame_width(size: Vec2) -> usize {
    ((size.x.min(size.y * 16. / 9.).clamp(320., 1920.) / 32.).ceil() as usize) * 32
}
#[test]
fn bounded_frame_size() {
    assert_eq!(frame_width(vec2(1920., 540.)), 960);
    assert_eq!(frame_width(vec2(3840., 2160.)), 1920);
    assert_eq!(frame_width(vec2(1., 1.)), 320);
    assert_eq!(frame_width(vec2(961., 900.)), 992);
}
