use super::*;
mod advanced;
mod cinema;
mod intro;

pub(super) const QUALITY: [&str; 5] = ["Auto", "4K", "FHD", "HD", "SD"];
pub(super) const LANG: [&str; 9] = [
    "Auto",
    "English",
    "French",
    "Spanish",
    "German",
    "Italian",
    "Portuguese",
    "Arabic",
    "Persian",
];
const CODES: [&str; 9] = [
    "",
    "eng,en",
    "fra,fre,fr",
    "spa,es",
    "deu,ger,de",
    "ita,it",
    "por,pt",
    "ara,ar",
    "fas,per,fa",
];
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Preferences {
    pub retry: bool,
    pub fallback: bool,
    pub remember: bool,
    pub quality: usize,
    pub audio: usize,
    pub sub: usize,
    pub frame: usize,
    pub stats: bool,
}
impl Preferences {
    pub fn load(v: &Value) -> Self {
        let index = |name: &str, count: usize| {
            v[name].as_u64().filter(|n| *n < count as u64).unwrap_or(0) as usize
        };
        Self {
            retry: v["retry"].as_bool().unwrap_or(true),
            fallback: v["fallback"].as_bool().unwrap_or(true),
            remember: v["remember"].as_bool().unwrap_or(false),
            stats: v["stats"].as_bool().unwrap_or(false),
            quality: index("quality", QUALITY.len()),
            audio: index("audio", LANG.len()),
            sub: index("sub", LANG.len()),
            frame: index("frame", 3),
        }
    }
    pub fn saved(self) -> Value {
        json!({"retry":self.retry,"fallback":self.fallback,"remember":self.remember,"stats":self.stats,"quality":self.quality,"audio":self.audio,"sub":self.sub,"frame":self.frame})
    }
    fn prioritize(self, queue: &mut [Channel], saved: Option<&String>) {
        if self.quality == 0 && (!self.remember || saved.is_none()) {
            return;
        }
        let key = variant(&queue[0].name).0;
        if key.is_empty() {
            return;
        }
        queue.sort_by_key(|c| {
            let (group, tier) = variant(&c.name);
            if group != key {
                return 4;
            }
            let remembered = self.remember && saved == Some(&c.name);
            if self.quality != 0 && QUALITY[self.quality] == tier {
                if remembered {
                    0
                } else {
                    1
                }
            } else if remembered {
                2
            } else {
                3
            }
        });
    }
}
fn framing(r: Rect, size: Vec2, mode: usize) -> Rect {
    let ratio = r.size() / size;
    let draw = match mode {
        1 => size * ratio.x.max(ratio.y),
        2 => r.size(),
        _ => size * ratio.x.min(ratio.y),
    };
    Rect::from_center_size(r.center(), draw)
}
#[derive(Default)]
pub(super) struct Live {
    queue: Vec<Channel>,
    index: usize,
    recorded: bool,
    source_size: Option<(Instant, usize)>,
    stats: Option<(Instant, String)>,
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
    fn recover(&mut self, retry: bool, fallback: bool) -> bool {
        if retry && self.retries == 0 {
            self.retries = 1;
            return true;
        }
        if fallback && self.index + 1 < self.queue.len() {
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
        let mut queue = candidates(&self.channels, &self.stations, i, hits);
        if !hits.is_empty() {
            let key = variant(&queue[0].name).0;
            self.stream
                .prioritize(&mut queue, self.successful.get(&key));
        }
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
        self.live.recorded = false;
        self.live.stats = None;
        self.live.source_size = None;
        self.live.pending_width = None;
        p.send(&["set", "alang", CODES[self.stream.audio]]);
        p.send(&["set", "slang", CODES[self.stream.sub]]);
        p.send(&["set", "aid", "auto"]);
        p.send(&[
            "set",
            "sid",
            if self.stream.sub == 0 { "no" } else { "auto" },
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
            if self.paused
                || self.live.exhausted
                || (!self.live.tools.pip && ctx.input(|i| i.viewport().minimized == Some(true)))
            {
                200
            } else {
                16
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
        let timeout = if self.stream.fallback
            && self.live.progress.is_none()
            && self.live.index + 1 < self.live.queue.len()
        {
            9
        } else {
            15
        };
        if self.live.failed_load
            || (!self.paused
                && ((elapsed >= 2 && p.flag("idle-active") == Some(true)) || elapsed >= timeout))
        {
            if self.live.recover(self.stream.retry, self.stream.fallback) {
                self.tune()
            } else {
                p.send(&["stop"]);
            }
            return;
        }

        if self.stream.remember
            && !self.live.recorded
            && self.live.texture.is_some()
            && self
                .live
                .healthy_since
                .is_some_and(|time| time.elapsed().as_secs() >= 5)
        {
            let name = &self.live.queue[self.live.index].name;
            let key = variant(name).0;
            if !key.is_empty() {
                if self.successful.len() >= 256 {
                    self.successful.clear();
                }
                self.successful.insert(key, name.clone());
            }
            self.live.recorded = true;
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
        // Recheck adaptive streams once a second. Let the GPU upscale small frames.
        if self
            .live
            .source_size
            .is_none_or(|(time, _)| time.elapsed().as_secs() >= 1)
        {
            let cap = match (p.number("dwidth"), p.number("dheight")) {
                (Some(w), Some(h)) if w > 0. && h > 0. => source_cap(w as f32, h as f32),
                _ => 1920,
            };
            self.live.source_size = Some((Instant::now(), cap));
        }
        let width = width.min(self.live.source_size.map_or(1920, |(_, cap)| cap));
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
            let rect = framing(r, size, self.stream.frame);
            ui.painter_at(r).image(
                t.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        if self.stream.stats && !self.live.exhausted {
            if self
                .live
                .stats
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed().as_secs() >= 1)
            {
                if let Some(p) = self.player.as_ref() {
                    let number = |name: &str, scale: f64| {
                        p.number(name)
                            .filter(|v| v.is_finite())
                            .map(|v| format!("{:.0}", v * scale))
                            .unwrap_or_else(|| "–".into())
                    };
                    let info = format!(
                        "{} × {}    {} fps    {} kb/s    {} dropped",
                        number("width", 1.),
                        number("height", 1.),
                        number("container-fps", 1.),
                        number("video-bitrate", 0.001),
                        number("frame-drop-count", 1.)
                    );
                    self.live.stats = Some((Instant::now(), info));
                }
            }
            if let Some((_, text)) = &self.live.stats {
                let p = ui.painter_at(r);
                let g = p.layout(
                    text.clone(),
                    FontId::proportional(13.),
                    Color32::WHITE,
                    (r.width() - 48.).max(100.),
                );
                let origin = r.min + vec2(24., 76.);
                p.rect_filled(
                    Rect::from_min_size(origin, g.size()).expand(7.),
                    7,
                    Color32::from_black_alpha(185),
                );
                p.galley(origin, g, Color32::WHITE);
            }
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
    fn preferences_and_recovery() {
        let mut cfg = Preferences::load(&json!({"sub":150,"frame":9,"quality":3}));
        assert_eq!((cfg.sub, cfg.frame), (0, 0));
        assert_eq!(Preferences::load(&cfg.saved()), cfg);
        let mut queue = ["Sky SD", "Other HD", "Sky HD"].map(|name| Channel {
            name: name.into(),
            ..Default::default()
        });
        cfg.prioritize(&mut queue, None);
        assert_eq!(queue[0].name, "Sky HD");
        cfg.remember = true;
        cfg.quality = 0;
        cfg.prioritize(&mut queue, Some(&"Sky SD".to_string()));
        assert_eq!(queue[0].name, "Sky SD");
        let mut live = Live {
            queue: queue.to_vec(),
            ..Default::default()
        };
        assert!(live.recover(false, true));
        assert_eq!(live.index, 1);
        assert!(!live.recover(false, false));
        assert!(live.exhausted);
    }
    #[test]
    fn fit_fill_and_stretch() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.));
        let size = vec2(16., 9.);
        assert_eq!(framing(r, size, 0).height(), 225.);
        assert!(framing(r, size, 1).width() > 400.);
        assert_eq!(framing(r, size, 2), r);
    }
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
            assert!(live.recover(true, true));
            assert_eq!(live.index, i)
        }
        assert!(!live.recover(true, true));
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

fn source_cap(w: f32, h: f32) -> usize {
    let span = w.max(h * 16. / 9.);
    frame_width(Vec2::splat(span))
}
#[test]
fn retain_native_detail() {
    assert_eq!(source_cap(320., 180.), 320);
    assert_eq!(source_cap(640., 480.), 864);
    assert_eq!(source_cap(1280., 720.), 1280);
    assert_eq!(source_cap(3840., 2160.), 1920);
}
