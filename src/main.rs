#![windows_subsystem = "windows"]
mod provider;
use provider::Source;
mod data;
mod player;
mod selection;
mod sports;
mod storage;
mod style;

use chrono::{Duration as Days, Local, NaiveDate};
use data::*;
use eframe::egui::*;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::mpsc::{channel, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
const M: Color32 = Color32::from_rgb(141, 244, 214);
const BG: Color32 = Color32::from_rgb(9, 17, 26);
fn standings_cols(l: usize) -> &'static [(&'static str, &'static str)] {
    match LEAGUES[l].1 {
        "hockey/nhl" => &[
            ("gamesPlayed", "GP"),
            ("wins", "W"),
            ("losses", "L"),
            ("otLosses", "OTL"),
            ("points", "PTS"),
        ],
        "football/nfl" => &[
            ("wins", "W"),
            ("losses", "L"),
            ("ties", "T"),
            ("winPercent", "PCT"),
        ],
        path if path.starts_with("soccer/") => &[
            ("gamesPlayed", "GP"),
            ("wins", "W"),
            ("ties", "D"),
            ("losses", "L"),
            ("pointDifferential", "GD"),
            ("points", "PTS"),
        ],
        _ => &[
            ("wins", "W"),
            ("losses", "L"),
            ("winPercent", "PCT"),
            ("gamesBehind", "GB"),
            ("streak", "STRK"),
        ],
    }
}
fn decode_logo(bytes: &[u8], pixels: u32) -> Option<(ColorImage, bool)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > 2048 || h > 2048 {
        return None;
    }
    let mut source = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    let (mut light, mut count) = (0u64, 0u64);
    // Filter premultiplied colors so transparent borders do not bleed into outlines.
    for (x, y, p) in source.enumerate_pixels_mut() {
        let a = p[3] as u16;
        if a > 12 {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        if a > 128 {
            light += 3 * p[0] as u64 + 6 * p[1] as u64 + p[2] as u64;
            count += 1;
        }
        for c in &mut p.0[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let crop = image::imageops::crop_imm(&source, x0, y0, x1 - x0 + 1, y1 - y0 + 1);
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let dark = count > 0 && light < 780 * count;
    let target = if dark { pixels * 9 / 10 } else { pixels };
    let dim = |v: u32| ((v * target + w.max(h) / 2) / w.max(h)).max(1);
    let mut out = image::imageops::resize(
        &*crop,
        dim(w),
        dim(h),
        image::imageops::FilterType::Lanczos3,
    );
    for p in out.pixels_mut() {
        let a = p[3];
        for c in &mut p.0[..3] {
            *c = (*c).min(a);
        }
    }
    Some((
        ColorImage::from_rgba_premultiplied([out.width() as usize, out.height() as usize], &out),
        dark,
    ))
}
fn physical_size(points: f32, scale: f32) -> u32 {
    (points * scale).round().clamp(1., 320.) as u32
}
fn league_art(tx: &Sender<Msg>, l: usize, v: &Value) {
    if let Some(url) = best_logo(&v["leagues"][0]) {
        let _ = tx.send(Msg::LeagueArt(l, url.into()));
    }
}
fn today() -> NaiveDate {
    Local::now().date_naive()
}
fn dir() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("profile")
}
fn key(l: usize, t: &Team) -> String {
    format!("{l}:{}", t.id)
}
fn read_json(p: PathBuf) -> Value {
    fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
fn cache(url: &str) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    dir().join(format!("{:x}.cache", h.finish()))
}
enum Msg {
    LeagueArt(usize, String),

    Cached(Source, Vec<Channel>),
    Upgrade(String),
    CacheSize(u64),
    Scores(u64, Vec<Game>),
    Done(u64, usize),
    Table(usize, Value),
    Stats(String, Value),
    Profile(String, Value, Vec<Game>),
    Account(Source, String),
    Channels(Source, Vec<Channel>, String),
    Logo((String, u32), Option<(ColorImage, bool)>),
}
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Watch,
    Settings,
}
mod front;
mod glass;
mod live;
use live::Live;
struct App {
    selection: selection::Selection,
    theme: usize,
    active_theme: Option<usize>,
    diagnostics: bool,
    first_frame: Option<u128>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    games: Vec<Game>,
    stats: Value,
    summary_request: Option<(String, Instant)>,
    tab: sports::Tab,
    profile: Option<sports::Profile>,
    started: Instant,
    table: Value,
    league: usize,
    filter: Option<usize>,
    page: Page,

    show_table: bool,
    show_channels: bool,
    date: NaiveDate,
    fav: HashSet<String>,
    pins: HashMap<String, String>,
    logos: HashMap<(String, u32), Option<(TextureHandle, bool)>>,
    waiting: HashSet<(String, u32)>,
    channels: Vec<Channel>,
    source: Source,
    draft: Source,
    feedback: String,
    reveal: bool,
    search: String,
    hide: bool,
    dialog: Option<(Game, bool)>,
    player: Option<player::Player>,
    live: Live,
    account: String,
    playing: String,
    paused: bool,
    status: String,
    busy: bool,
    seq: u64,
    start: Instant,
    last: Instant,
    loading: bool,
    next_sync: Instant,
    guide_tick: Instant,
    sync_failures: u32,
    guide_status: String,
    upgrade: String,
    cache_size: u64,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    leagues: HashMap<usize, String>,
}
impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = FontDefinitions::default();
        for (family, name) in [
            ("Body", "segoeui.ttf"),
            ("Display", "segoeuib.ttf"),
            ("Icons", "segmdl2.ttf"),
        ] {
            let mut faces = fonts.families[&FontFamily::Proportional].clone();
            if let Some(bytes) = std::env::var_os("WINDIR")
                .and_then(|root| fs::read(PathBuf::from(root).join("Fonts").join(name)).ok())
            {
                fonts
                    .font_data
                    .insert(name.into(), FontData::from_owned(bytes).into());
                faces.insert(0, name.into());
            }
            fonts.families.insert(
                if family == "Body" {
                    FontFamily::Proportional
                } else {
                    FontFamily::Name(family.into())
                },
                faces,
            );
        }
        ctx.set_fonts(fonts);

        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(11., 6.);
            s.spacing.item_spacing = vec2(8., 7.);
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            s.text_styles.insert(
                TextStyle::Heading,
                FontId::new(22., FontFamily::Name("Display".into())),
            );
        });
        let _ = fs::create_dir_all(dir());
        let p = storage::preferences(&dir());
        let (tx, rx) = channel();
        let source = fs::read(dir().join("sources.bin"))
            .ok()
            .and_then(Source::restore)
            .unwrap_or_else(|| Source {
                xtream: p["playlist"].as_str().unwrap_or("").is_empty(),
                m3u: p["playlist"].as_str().unwrap_or("").into(),
                guide: p["xml"].as_str().unwrap_or("").into(),
                ..Default::default()
            });
        let mut app = Self {
            selection: selection::Selection::load(&p),
            theme: p["theme"].as_u64().unwrap_or(0).min(4) as usize,
            active_theme: None,
            diagnostics: std::env::args().any(|a| a == "--startup-check"),
            first_frame: None,
            tx,
            rx,
            games: vec![],
            stats: Value::Null,
            summary_request: None,
            tab: Default::default(),
            profile: None,
            started: Instant::now(),
            table: Value::Null,
            league: 0,
            filter: None,
            page: Page::Watch,

            show_table: false,
            show_channels: false,
            date: today(),
            fav: serde_json::from_value(p["teams"].clone()).unwrap_or_default(),
            pins: serde_json::from_value(p["pins"].clone()).unwrap_or_default(),
            logos: HashMap::new(),
            waiting: HashSet::new(),
            channels: vec![],
            draft: source.clone(),
            source,
            feedback: String::new(),
            reveal: false,
            search: String::new(),
            hide: p["hide"].as_bool().unwrap_or(false),
            dialog: None,
            player: None,
            live: Live::default(),
            account: String::new(),
            playing: String::new(),
            paused: false,
            status: String::new(),
            busy: false,
            seq: 0,
            start: Instant::now(),
            last: Instant::now(),
            loading: false,
            next_sync: Instant::now() + Duration::from_secs(10800),
            guide_tick: Instant::now(),
            sync_failures: 0,
            guide_status: String::new(),
            upgrade: String::new(),
            cache_size: 0,
            generation: Default::default(),
            leagues: FOOTBALL
                .iter()
                .filter(|r| !r.3.is_empty())
                .map(|r| (r.0, r.3.to_owned()))
                .collect(),
        };
        #[cfg(debug_assertions)]
        if let Some(theme) =
            std::env::args().find_map(|s| s.strip_prefix("--theme=")?.parse::<usize>().ok())
        {
            app.theme = theme.min(4);
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--settings") {
            app.page = Page::Settings;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--grid-test" || a == "--pip-test" || a == "--cinema-test")
        {
            app.channels = ["test.y4m", "blue.ts", "green.ts", "yellow.ts"]
                .into_iter()
                .map(|f| Channel {
                    name: f.into(),
                    url: format!("http://127.0.0.1:18347/{f}"),
                    ..Default::default()
                })
                .collect();
            if std::env::args().any(|a| a == "--cinema-test") {
                app.channels[0].name = "SportsHub  •  Test broadcast".into();
                app.play(0, &[]);
                return app;
            }
            app.play(0, &[]);
            if std::env::args().any(|a| a == "--pip-test") {
                app.demo_pip(ctx)
            } else {
                for i in 1..app.channels.len() {
                    app.demo_tile(app.channels[i].clone())
                }
            }
            return app;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--fallback-test") {
            app.channels = ["missing.ts", "test.y4m"]
                .into_iter()
                .zip(["Test HD", "Test SD"])
                .map(|(file, name)| Channel {
                    name: name.into(),
                    url: format!("http://127.0.0.1:18347/{file}"),
                    ..Default::default()
                })
                .collect();
            app.play(0, &[]);
            return app;
        }
        let tx = app.tx.clone();
        let source = app.source.clone();
        thread::spawn(move || {
            if source.configured() {
                if let Some(c) = fs::read(dir().join("guide.bin"))
                    .ok()
                    .and_then(|b| storage::restore(&source, b))
                {
                    let _ = tx.send(Msg::Cached(source, c));
                }
            }
            let _ = tx.send(Msg::CacheSize(storage::trim(&dir(), 128 * 1024 * 1024)));
        });
        #[cfg(debug_assertions)]
        if let Some((l, d)) = std::env::args().find_map(|a| {
            let (l, d) = a.strip_prefix("--board-test=")?.split_once(',')?;
            Some((
                l.parse::<usize>().ok()?,
                NaiveDate::parse_from_str(d, "%Y%m%d").ok()?,
            ))
        }) {
            app.page = Page::Watch;
            app.filter = Some(l);
            app.date = d;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--league-test") {
            app.selection.tab = true;
            #[cfg(debug_assertions)]
            if std::env::args().any(|a| a == "--europe-test") {
                app.selection.region = "Europe".into();
            }
            app.page = Page::Settings;
        }
        app.request_scores(false);
        app.sources();
        app
    }
    fn save_config(&mut self) {
        let mut v = json!({"competitions":self.selection.saved(),"theme":self.theme,"hide":self.hide,"teams":self.fav,"pins":self.pins});
        if !dir().join("sources.bin").exists() && self.source.configured() {
            let old = read_json(dir().join("preferences.json"));
            if old["playlist"].is_string() {
                v["playlist"] = old["playlist"].clone();
                v["xml"] = old["xml"].clone();
            }
        }
        if storage::save(&dir(), &v).is_err() {
            self.feedback = "Unable to write portable profile".into()
        }
    }
    fn refresh(&mut self) {
        self.request_scores(true)
    }
    fn request_scores(&mut self, force: bool) {
        self.seq += 1;
        let n = self.seq;
        self.busy = true;
        self.last = Instant::now();
        let enabled = std::sync::Arc::new(self.selection.enabled.clone());
        let mut jobs = vec![];
        let mut active = HashSet::new();
        let bulk =
            self.filter.is_none() && FOOTBALL.iter().filter(|r| enabled.contains(&r.0)).count() > 1;
        for d in 0..3 {
            let date = self.date + Days::days(d);
            if bulk {
                let url=format!("https://site.api.espn.com/apis/site/v2/sports/soccer/all/scoreboard?dates={}&limit=1000",date.format("%Y%m%d"));
                if date == today() {
                    active.insert(url.clone());
                }
                jobs.push((None, url));
            }
            for (l, (_, path)) in LEAGUES.iter().enumerate() {
                if !enabled.contains(&l)
                    || self.filter.is_some_and(|id| id != l)
                    || (bulk && path.starts_with("soccer/"))
                {
                    continue;
                }
                let url = board(l, date);
                if date == today() {
                    active.insert(url.clone());
                }
                jobs.push((Some(l), url))
            }
        }
        for id in &self.fav {
            if let Some((l, url)) = schedule(id) {
                if enabled.contains(&l) && self.filter.is_none_or(|f| l == f) {
                    jobs.push((Some(l), url));
                }
            }
        }
        let generation = self.generation.clone();
        use std::sync::atomic::Ordering;
        generation.store(n, Ordering::Relaxed);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut cached = vec![];
            let mut recent = HashSet::new();
            for (l, url) in &jobs {
                if generation.load(Ordering::Relaxed) != n {
                    return;
                }
                let v = read_json(cache(url));
                if v["events"].is_array() {
                    if !force
                        && (!active.contains(url)
                            || v["events"].as_array().is_some_and(Vec::is_empty))
                        && fs::metadata(cache(url))
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age.as_secs() < 900)
                    {
                        recent.insert(url.clone());
                    }
                    if let Some(l) = l {
                        league_art(&tx, *l, &v);
                    }
                    cached.extend(selection::unpack(&v, *l, &enabled));
                }
            }
            if !cached.is_empty() {
                let _ = tx.send(Msg::Scores(n, cached));
            }
            jobs.retain(|(_, url)| !recent.contains(url));
            let mut bad = 0;
            for chunk in jobs.chunks(6) {
                if generation.load(Ordering::Relaxed) != n {
                    return;
                }
                let tasks: Vec<_> = chunk
                    .iter()
                    .cloned()
                    .map(|(l, url)| {
                        let enabled = enabled.clone();
                        let tx = tx.clone();
                        let generation = generation.clone();
                        thread::spawn(move || {
                            let Some(v) = data::json(&url) else {
                                return false;
                            };
                            if generation.load(Ordering::Relaxed) != n || !v["events"].is_array() {
                                return false;
                            }
                            let _ = storage::atomic(&cache(&url), v.to_string().as_bytes());
                            if let Some(id) = l {
                                league_art(&tx, id, &v);
                            }
                            tx.send(Msg::Scores(n, selection::unpack(&v, l, &enabled)))
                                .is_ok()
                        })
                    })
                    .collect();
                for t in tasks {
                    if !t.join().unwrap_or(false) {
                        bad += 1
                    }
                }
            }
            let _ = tx.send(Msg::Done(n, bad));
        });
    }
    fn merge(&mut self, items: Vec<Game>, ctx: &Context) {
        for g in items {
            if !self.selection.enabled.contains(&g.l) {
                continue;
            }
            if let Some(old) = self.games.iter_mut().find(|x| x.id == g.id && x.l == g.l) {
                if old.state <= g.state {
                    *old = g
                }
            } else {
                self.games.push(g)
            }
        }
        self.games.sort_by_key(|g| g.start);
        let mut priority: Vec<_> = self
            .games
            .iter()
            .filter(|g| g.day() == self.date || self.favorite(g))
            .collect();
        priority.sort_by_key(|g| (!self.favorite(g), g.state != 1, g.state == 2));
        let urls: Vec<_> = priority
            .iter()
            .take(4)
            .flat_map(|g| [g.a.logo.clone(), g.b.logo.clone()])
            .collect();
        for url in urls {
            self.preload(&url, physical_size(48., ctx.pixels_per_point()))
        }
    }
    fn sources(&mut self) {
        if self.source.configured() {
            self.connect(self.source.clone())
        }
    }
    fn connect(&mut self, source: Source) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.feedback = "Connecting to your provider…".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (c, s) = source.load().unwrap_or_else(|e| (vec![], e.into()));
            let ok = !c.is_empty();
            if ok && !s.contains("Guide unavailable") {
                if let Some(b) = storage::snapshot(&source, &c) {
                    let _ = storage::atomic(&dir().join("guide.bin"), &b);
                }
            }
            let _ = tx.send(Msg::Channels(source.clone(), c, s));
            if ok {
                let label = source.account();
                let _ = tx.send(Msg::Account(source, label));
            }
        });
    }
    fn load_table(&mut self) {
        let l = self.league;
        let url = standings(l);
        self.table = read_json(cache(&url));
        let tx = self.tx.clone();
        thread::spawn(move || {
            let v = data::json(&url).unwrap_or(Value::Null);
            if !v.is_null() {
                let _ = storage::atomic(&cache(&url), v.to_string().as_bytes());
            }
            let _ = tx.send(Msg::Table(l, v));
        });
    }
    fn follow(&mut self, k: String) {
        if !self.fav.remove(&k) {
            self.fav.insert(k);
        }
        self.save_config();
        self.refresh()
    }
    fn poll(&mut self, ctx: &Context) {
        self.monitor(ctx);
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::LeagueArt(l, url) => {
                    self.leagues.insert(l, url);
                }

                Msg::Profile(id, info, games) => {
                    if let Some(p) = self
                        .profile
                        .as_mut()
                        .filter(|p| key(p.league, &p.team) == id)
                    {
                        p.info = info;
                        p.games = games;
                    }
                }
                Msg::Stats(id, v) => {
                    if self
                        .dialog
                        .as_ref()
                        .is_some_and(|(g, _)| format!("{}:{}", g.l, g.id) == id)
                    {
                        if self.stats.is_null() || v.get("header").is_some() {
                            self.stats = v
                        }
                    }
                }
                Msg::Scores(n, v) if n == self.seq => self.merge(v, ctx),
                Msg::Done(n, bad) if n == self.seq => {
                    self.busy = false;
                    self.status = if bad == 0 {
                        format!("Updated {}", Local::now().format("%H:%M"))
                    } else {
                        format!("{} feeds unavailable · showing saved scores", bad)
                    }
                }
                Msg::Table(l, v) if l == self.league => {
                    if !v.is_null() {
                        self.table = v
                    } else if self.table.is_null() {
                        self.table = json!({})
                    }
                }
                Msg::Account(source, label) => {
                    if source == self.source {
                        self.account = label
                    }
                }
                Msg::CacheSize(bytes) => self.cache_size = bytes,
                Msg::Upgrade(label) => self.upgrade = label,
                Msg::Cached(src, channels) => {
                    if src == self.source && self.channels.is_empty() {
                        self.channels = channels;
                        self.guide_status = "Saved guide · refreshing".into();
                    }
                }
                Msg::Channels(source, mut c, mut s) => {
                    let retry = c.is_empty() || s.contains("Guide unavailable");
                    if retry && source == self.source && !self.channels.is_empty() {
                        let prior: HashMap<_, _> = self
                            .channels
                            .iter()
                            .map(|ch| (ch.id.as_str(), ch))
                            .collect();
                        for ch in &mut c {
                            if let Some(old) = prior.get(ch.id.as_str()) {
                                ch.programs = old.programs.clone()
                            }
                        }
                        advance(&mut c, Local::now().timestamp());
                        s.push_str(" · Keeping saved listings");
                    }
                    if !c.is_empty() || source == self.source {
                        self.sync_failures = if retry {
                            (self.sync_failures + 1).min(6)
                        } else {
                            0
                        };
                        let delay = if retry {
                            30u64 << (self.sync_failures - 1)
                        } else {
                            10800
                        };
                        self.next_sync = Instant::now() + Duration::from_secs(delay);
                        self.guide_status = if retry {
                            format!("Retry scheduled in {} seconds", delay)
                        } else {
                            format!(
                                "Last sync {} · automatic refresh every 3 hours",
                                Local::now().format("%H:%M")
                            )
                        };
                    }

                    self.loading = false;
                    if !c.is_empty() {
                        let file = dir().join("sources.bin");
                        if source != self.source || !file.exists() {
                            let tmp = file.with_extension("tmp");
                            let saved = source.seal().is_some_and(|bytes| {
                                fs::write(&tmp, bytes)
                                    .and_then(|_| fs::rename(&tmp, &file))
                                    .is_ok()
                            });
                            if !saved {
                                s.push_str(
                                    " · Login could not be saved. Connected for this session only.",
                                )
                            }
                            self.stop_video();
                            self.account.clear();
                            self.source = source;
                            if saved {
                                self.save_config()
                            }
                        }
                        self.channels = c;
                    }
                    self.feedback = s;
                }
                Msg::Logo(url, b) => {
                    self.waiting.remove(&url);
                    if self.logos.len() >= 384 {
                        for old in self.logos.keys().take(64).cloned().collect::<Vec<_>>() {
                            self.logos.remove(&old);
                        }
                    }
                    self.logos.insert(
                        url,
                        b.map(|(img, dark)| {
                            (ctx.load_texture("crest", img, TextureOptions::LINEAR), dark)
                        }),
                    );
                }
                _ => {}
            }
        }
        if self.guide_tick.elapsed().as_secs() >= 15 {
            advance(&mut self.channels, Local::now().timestamp());
            self.guide_tick = Instant::now();
        }
        if self.source.configured() && !self.loading && Instant::now() >= self.next_sync {
            self.sources()
        }
        if self.last.elapsed().as_secs() > 90 && !self.busy && !self.selection.dirty {
            self.logos.retain(|_, b| b.is_some());
            self.request_scores(false)
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.busy || self.loading || !self.waiting.is_empty() {
                100
            } else {
                800
            },
        ));
    }
    fn logo(&mut self, ui: &Ui, t: &Team, pos: Pos2, size: f32) {
        self.artwork(ui, &t.logo, Rect::from_center_size(pos, Vec2::splat(size)))
    }
    fn artwork(&mut self, ui: &Ui, url: &String, rect: Rect) {
        let pos = rect.center();
        let size = rect.height();
        if !url.starts_with("https://") {
            return;
        }
        let scale = ui.ctx().pixels_per_point();
        let pixels = physical_size(size, scale);
        if let Some(Some((texture, dark))) = self.logos.get(&(url.clone(), pixels)) {
            let v = texture.size_vec2();
            let origin = (pos * scale - v * 0.5).round();
            let actual = Rect::from_min_size(origin / scale, v / scale);
            if *dark {
                ui.painter()
                    .circle_filled(actual.center(), size * 0.535, Color32::from_gray(237));
            }
            ui.painter().image(
                texture.id(),
                actual,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            self.preload(url, pixels);
        }
    }
    fn preload(&mut self, url: &String, pixels: u32) {
        let key = (url.clone(), pixels);
        if url.starts_with("https://")
            && !self.logos.contains_key(&key)
            && self.waiting.len() < 8
            && self.waiting.insert(key.clone())
        {
            let tx = self.tx.clone();
            let url = url.clone();
            thread::spawn(move || {
                let path = cache(&url);
                let b = fs::read(&path)
                    .ok()
                    .and_then(|bytes| decode_logo(&bytes, pixels))
                    .or_else(|| {
                        let bytes = fetch(&url, 2_000_000)?;
                        let image = decode_logo(&bytes, pixels)?;
                        let _ = storage::atomic(&path, &bytes);
                        Some(image)
                    });
                let _ = tx.send(Msg::Logo(key, b));
            });
        }
    }
    fn favorite(&self, g: &Game) -> bool {
        self.fav.contains(&key(g.l, &g.a)) || self.fav.contains(&key(g.l, &g.b))
    }
    fn matches(&self, g: &Game) -> Vec<usize> {
        let mut hits: Vec<_> = self
            .channels
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let q = if self.pins.get(&g.id) == Some(&c.name) {
                    200
                } else {
                    quality(c, g)
                };
                (q > 0).then_some((q, i))
            })
            .collect();
        hits.sort_by_key(|x| -x.0);
        hits.into_iter().map(|x| x.1).collect()
    }
    fn open(&mut self, g: &Game, menu: bool) {
        self.search.clear();
        let hits = self.matches(g);
        if !menu && g.action(!hits.is_empty()) == 2 {
            self.play(hits[0], &hits);
            return;
        }
        self.stats = Value::Null;
        self.summary_request = None;
        self.tab = Default::default();
        self.dialog = Some((g.clone(), menu || g.action(false) != 0));
    }

    fn fixture_row(&mut self, ui: &mut Ui, g: &Game) {
        let w = ui.available_width();
        let narrow = w < 540.;
        let (r, _) = ui.allocate_exact_size(vec2(w, 96.), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter().clone();
        p.rect_filled(r, 7, self.paper());
        let logo_size = if narrow { 32. } else { 60. };
        let badge = if narrow { 24. } else { 34. };
        let league = if narrow {
            r.left_top() + vec2(18., 16.)
        } else {
            r.left_center() + vec2(26., 0.)
        };
        if let Some(url) = self.leagues.get(&g.l).cloned() {
            self.artwork(ui, &url, Rect::from_center_size(league, Vec2::splat(badge)));
        }
        let label = LEAGUES[g.l].0;
        let font = FontId::proportional(13.);
        let limit = if narrow {
            w - 142.
        } else {
            (w * 0.17).min(164.)
        };
        let galley = p.layout(label.into(), font, Color32::from_gray(185), limit.max(78.));
        p.galley(
            league + vec2(badge / 2. + 7., -galley.size().y / 2.),
            galley,
            Color32::WHITE,
        );
        let live = g.state == 1;
        let status = if live {
            if self.hide || g.status.is_empty() {
                "Live".into()
            } else {
                g.status.clone()
            }
        } else if g.state == 2 {
            "Final".into()
        } else {
            g.start.format("%a %d %b").to_string()
        };
        let score = g.score(self.hide);
        let left = if narrow {
            r.left() + 12.
        } else {
            r.left() + limit + 68.
        };
        let x = if narrow {
            r.right() - 57.
        } else {
            (left + r.right()) / 2.
        };
        let half = if score.len() > 10 { 74. } else { 53. };
        let y = r.center().y;
        let color = if live { self.accent() } else { Color32::WHITE };
        p.text(
            pos2(x, if narrow { y + 13. } else { y - 10. }),
            Align2::CENTER_CENTER,
            &score,
            FontId::new(
                if score.len() > 10 { 14. } else { 19. },
                FontFamily::Name("Display".into()),
            ),
            color,
        );
        let status_pos = if narrow {
            pos2(x, r.top() + 16.)
        } else {
            pos2(x, y + 15.)
        };
        p.with_clip_rect(
            ui.clip_rect()
                .intersect(Rect::from_center_size(status_pos, vec2(half * 2., 24.))),
        )
        .text(
            status_pos,
            Align2::CENTER_CENTER,
            status,
            FontId::proportional(12.),
            Color32::from_gray(183),
        );
        for (i, t) in [&g.a, &g.b].iter().enumerate() {
            let dir = if i == 0 { -1. } else { 1. };
            let at = if narrow {
                pos2(left + 15., r.top() + 45. + i as f32 * 33.)
            } else {
                pos2(x + dir * (half + logo_size / 2.), y)
            };
            self.logo(ui, t, at, logo_size);
            let anchor = if narrow {
                at + vec2(23., 0.)
            } else {
                at + vec2(dir * (logo_size / 2. + 10.), 0.)
            };
            let align = if narrow || i == 1 {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            };
            let span = if narrow {
                x - 53. - anchor.x
            } else {
                x - left - half - logo_size - 16.
            };
            let font = FontId::proportional(17.);
            let name = if p
                .layout_no_wrap(t.name.clone(), font.clone(), Color32::WHITE)
                .size()
                .x
                <= span
                || t.code.is_empty()
            {
                &t.name
            } else {
                &t.code
            };
            let clip = align.anchor_size(anchor, vec2(span.max(16.), 24.));
            p.with_clip_rect(clip.intersect(ui.clip_rect())).text(
                anchor,
                align,
                name,
                font,
                Color32::WHITE,
            );
        }
    }
    fn poster(&mut self, ui: &mut Ui, g: &Game, w: f32) {
        let (r, hit) = ui.allocate_exact_size(vec2(w, 136.), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter_at(r);
        let accent = self.accent();
        let muted = Color32::from_gray(190);
        let live = g.state == 1;
        p.rect_filled(r, 12, self.paper());
        if hit.hovered() {
            p.rect_filled(r, 12, Color32::from_white_alpha(12));
        }
        p.rect_stroke(
            r,
            12,
            Stroke::new(
                1_f32,
                if hit.hovered() {
                    accent
                } else {
                    Color32::from_white_alpha(20)
                },
            ),
            StrokeKind::Inside,
        );
        let x = r.center().x;
        let y = r.top();
        let text = |pos: Pos2, align: Align2, s: &str, size: f32, width: f32, color: Color32| {
            let font = FontId::proportional(size);
            let gal = p.layout_no_wrap(s.into(), font.clone(), color);
            let gal = if gal.size().x > width {
                let mut job =
                    eframe::egui::text::LayoutJob::simple_singleline(s.into(), font, color);
                job.wrap.max_width = width;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                p.layout_job(job)
            } else {
                gal
            };
            p.galley(align.anchor_size(pos, gal.size()).min, gal, color);
        };
        let mut left = r.left() + 12.;
        if let Some(url) = self.leagues.get(&g.l).cloned() {
            self.artwork(
                ui,
                &url,
                Rect::from_center_size(pos2(left + 9., y + 18.), Vec2::splat(18.)),
            );
            left += 24.;
        }
        let tag = match g.state {
            1 => "LIVE".to_owned(),
            2 => "Final".to_owned(),
            _ => g.start.format("%a %d %b").to_string(),
        };
        text(
            pos2(left, y + 18.),
            Align2::LEFT_CENTER,
            LEAGUES[g.l].0,
            12.,
            r.right() - left - 92.,
            muted,
        );
        text(
            pos2(r.right() - 12., y + 18.),
            Align2::RIGHT_CENTER,
            &tag,
            12.,
            80.,
            if live {
                Color32::from_rgb(255, 100, 100)
            } else {
                muted
            },
        );
        for (t, dir) in [(&g.a, -1.), (&g.b, 1.)] {
            let cx = x + dir * w * 0.325;
            let center = pos2(cx, y + 68.);
            let pixels = physical_size(48., ui.ctx().pixels_per_point());
            if !matches!(self.logos.get(&(t.logo.clone(), pixels)), Some(Some(_))) {
                let initials: String = t
                    .name
                    .split_whitespace()
                    .filter_map(|word| word.chars().next())
                    .take(2)
                    .collect();
                p.circle_filled(center, 22., Color32::from_white_alpha(16));
                text(center, Align2::CENTER_CENTER, &initials, 15., 40., muted);
            }
            self.logo(ui, t, center, 48.);
            let name = if t.code.is_empty() || t.name.chars().count() < 13 {
                &t.name
            } else {
                &t.code
            };
            text(
                pos2(cx, y + 112.),
                Align2::CENTER_CENTER,
                name,
                13.,
                w * 0.34,
                Color32::WHITE,
            );
        }
        let score = g.score(self.hide);
        let size = (w * 0.65 / score.chars().count().max(1) as f32).clamp(11., 22.);
        text(
            pos2(x, y + 66.),
            Align2::CENTER_CENTER,
            &score,
            size,
            w * 0.65 - 52.,
            if live { accent } else { Color32::WHITE },
        );
        if live && !self.hide {
            text(
                pos2(x, y + 89.),
                Align2::CENTER_CENTER,
                &g.status,
                11.,
                w * 0.65 - 48.,
                muted,
            );
        }
        {
            let held = hit.is_pointer_button_down_on()
                && ui.input(|i| {
                    i.pointer
                        .press_start_time()
                        .is_some_and(|s| i.time - s > 0.55)
                        && !i.pointer.is_decidedly_dragging()
                });
            if hit.is_pointer_button_down_on() {
                ui.ctx().request_repaint();
            }
            if held || hit.secondary_clicked() {
                self.open(g, true)
            } else if hit.clicked() {
                self.open(g, false)
            }
            hit.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(g.title());
        }
    }
    fn filters(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("‹").clicked() {
                self.date -= Days::days(1);
                self.refresh()
            }
            ui.strong(self.date.format("%a, %d %b").to_string());
            if ui.button("›").clicked() {
                self.date += Days::days(1);
                self.refresh()
            }
            if self.date != today() && ui.button("Today").clicked() {
                self.date = today();
                self.refresh()
            }
            if self.source.configured() && ui.button("Channels").clicked() {
                self.search.clear();
                self.show_channels = true;
            }
            if self.busy {
                ui.spinner();
            } else if self.status.contains("unavailable") {
                ui.weak("!").on_hover_text(&self.status);
            }
        });
    }
    fn shelf(&mut self, ui: &mut Ui, name: &str, league: Option<usize>, row: Vec<&Game>) {
        if row.is_empty() {
            return;
        }
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(name);
            ui.weak(row.len().to_string());
            if let Some(l) = league.filter(|l| !individual(*l)) {
                if ui.small_button("Standings").clicked() {
                    self.league = l;
                    self.show_table = true;
                    self.load_table();
                }
            }
        });
        let w = (ui.available_width() - 8.).clamp(222., 280.);
        ScrollArea::horizontal()
            .id_salt(("posters", self.date, name, league))
            .max_height(144.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    for g in row {
                        self.poster(ui, g, w);
                    }
                });
                ui.add_space(6.);
            });
    }
    fn home(&mut self, ui: &mut Ui) {
        self.filters(ui);
        if self.selection.enabled.is_empty() {
            ui.label("No sports selected.");
            if ui.button("Choose sports and leagues").clicked() {
                self.page = Page::Settings;
                self.selection.tab = true;
            }
            return;
        }
        let date = self.date;
        let now = today();
        let games: Vec<_> = self
            .games
            .iter()
            .filter(|g| {
                self.selection.enabled.contains(&g.l)
                    && (g.day() == date || (date == now && g.state == 1))
            })
            .cloned()
            .collect();
        ScrollArea::vertical()
            .id_salt(("feed", date))
            .auto_shrink(false)
            .show(ui, |ui| {
                if games.is_empty() && !self.busy {
                    ui.label(if self.status.contains("unavailable") {
                        "Schedule unavailable. Try Refresh in Settings."
                    } else {
                        "No matches for this date."
                    });
                }
                self.shelf(
                    ui,
                    "My teams",
                    None,
                    games.iter().filter(|g| self.favorite(g)).collect(),
                );
                if date == now {
                    self.shelf(
                        ui,
                        "Live now",
                        None,
                        games.iter().filter(|g| g.state == 1).collect(),
                    );
                    self.shelf(
                        ui,
                        "Later today",
                        None,
                        games.iter().filter(|g| g.state == 0).collect(),
                    );
                }
                let mut rows = std::collections::BTreeMap::<usize, Vec<&Game>>::new();
                for g in &games {
                    rows.entry(g.l).or_default().push(g);
                }
                for (l, row) in rows {
                    self.shelf(ui, LEAGUES[l].0, Some(l), row);
                }
                ui.add_space(12.);
            });
    }
    fn tables(&mut self, ui: &mut Ui) {
        if self.table.is_null() {
            ui.spinner();
            return;
        }
        let table = std::mem::take(&mut self.table);
        let mut selected_team = None;
        let mut follow = None;
        ScrollArea::both()
            .id_salt(("standings", self.league))
            .show(ui, |ui| {
                let mut count = 0;
                for group in list(&table["children"]).chain(std::iter::once(&table)) {
                    let rows = &group["standings"]["entries"];
                    if !rows.is_array() {
                        continue;
                    }
                    ui.heading(group["name"].as_str().unwrap_or("Teams"));
                    ui.horizontal(|ui| {
                        ui.add_sized([284., 24.], Label::new("Rank     /     Team"));
                        for (_, name) in standings_cols(self.league) {
                            ui.add_sized(
                                [55., 24.],
                                Label::new(RichText::new(*name).color(self.accent())),
                            );
                        }
                    });
                    for (i, row) in list(rows).enumerate() {
                        let t = team(row);
                        let k = key(self.league, &t);
                        count += 1;
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(
                                    self.fav.contains(&k),
                                    if self.fav.contains(&k) { "★" } else { "☆" },
                                )
                                .clicked()
                            {
                                follow = Some(k)
                            }
                            ui.label(format!("{:2}", i + 1));
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(25.), Sense::hover());
                            if ui.is_rect_visible(r) {
                                self.logo(ui, &t, r.center(), 25.);
                            }
                            if ui
                                .add_sized([177., 28.], Button::new(&t.name).truncate())
                                .clicked()
                            {
                                selected_team = Some(t.clone())
                            }
                            for stat in standings_cols(self.league) {
                                let n = list(&row["stats"])
                                    .find(|x| x["name"] == stat.0)
                                    .and_then(|x| x["displayValue"].as_str())
                                    .unwrap_or("–");
                                ui.add_sized([55., 26.], Label::new(n));
                            }
                        });
                    }
                }
                if count == 0 {
                    ui.label("Standings unavailable for this league.");
                }
            });
        if let Some(t) = selected_team {
            self.team_profile(self.league, t)
        }
        if let Some(k) = follow {
            self.follow(k)
        }
        self.table = table;
    }
    fn channel_list(&mut self, ui: &mut Ui, game: Option<&Game>) {
        if self.channels.is_empty() {
            ui.label("Connect Xtream Codes or M3U in Settings to watch live TV.");
            return;
        }
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text("Search channels and programs")
                .desired_width(f32::INFINITY),
        );
        let q = self.search.to_lowercase();
        let hits = game.map(|g| self.matches(g)).unwrap_or_default();
        let mut ids = hits.clone();
        ids.extend((0..self.channels.len()).filter(|i| !hits.contains(i)));
        ids.retain(|&i| {
            let c = &self.channels[i];
            q.is_empty()
                || format!("{} {} {}", c.name, c.group, c.now)
                    .to_lowercase()
                    .contains(&q)
        });
        ScrollArea::vertical()
            .max_height(if game.is_some() { 240. } else { f32::INFINITY })
            .show_rows(ui, 37., ids.len(), |ui, range| {
                for n in range {
                    let i = ids[n];
                    let c = &self.channels[i];
                    let label = format!(
                        "{}   {}      {}",
                        if hits.contains(&i) { "★" } else { "▶" },
                        c.name,
                        c.now
                    );
                    if ui
                        .add_sized([ui.available_width(), 36.], Button::new(label).truncate())
                        .clicked()
                    {
                        if let Some(g) = game {
                            self.pins.insert(g.id.clone(), c.name.clone());
                            self.save_config()
                        }
                        self.play(i, &hits)
                    }
                }
            });
    }
    fn general_settings(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(!self.busy && !self.loading,Button::new("Refresh")).on_hover_text("Reload matches, channels and guide").clicked(){
                    self.selection.dirty=false;
                    self.refresh();
                    self.sources();
                }
                if self.busy || self.loading {ui.spinner();}
                ui.weak(&self.status);
            });
            if ui.checkbox(&mut self.hide,"Hide scores").changed(){self.save_config()}
 ui.collapsing("Appearance",|ui|self.themes(ui));
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui|{
                ui.strong("IPTV connection");
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    ui.hyperlink_to("© 2026 @Ramiirio","https://x.com/Ramiirio");
                });
            });

            ui.add_space(6.);
            glass::glass().fill(self.paper().gamma_multiply(0.87)).inner_margin(if ui.available_width()<500.{12}else{22}).show(ui,|ui|{
                ui.set_width(ui.available_width().min(850.));
                ui.add_enabled_ui(!self.loading,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        ui.selectable_value(&mut self.draft.xtream,true,"Xtream Codes");
                        ui.selectable_value(&mut self.draft.xtream,false,"M3U playlist");
                    });
                    ui.separator();
                    let field=|ui:&mut Ui,label:&str,s:&mut String,hint:&str,secret:bool|{
                        ui.strong(label);
                        ui.add(TextEdit::singleline(s).hint_text(hint).password(secret).desired_width(f32::INFINITY).margin(vec2(10.,8.)));
                    };
                    let d=&mut self.draft;
                    if d.xtream{
                        field(ui,"Server URL",&mut d.server,"https://provider.example:8443",false);
                        if d.server.trim().starts_with("http://"){ui.colored_label(Color32::from_rgb(206,79,52),"HTTP sends your login without encryption. Use HTTPS if available.");}
                        if ui.available_width()<430.{
 field(ui,"Username",&mut d.username,"Provider username",false);
 field(ui,"Password",&mut d.password,"Provider password",!self.reveal);
 }else{ui.columns(2,|cols|{
                            field(&mut cols[0],"Username",&mut d.username,"Provider username",false);
                            field(&mut cols[1],"Password",&mut d.password,"Provider password",!self.reveal);
                        });}
                        ui.horizontal_wrapped(|ui|{
                            ui.label("Stream format");
                            ui.selectable_value(&mut d.hls,false,"MPEG-TS");
                            ui.selectable_value(&mut d.hls,true,"HLS");
                        });
                        field(ui,"Custom XMLTV guide (optional)",&mut d.custom,"Leave blank for your provider’s automatic guide",!self.reveal);
                    }else{
                        field(ui,"M3U playlist URL or file path",&mut d.m3u,"https://… or local .m3u file",!self.reveal);
                        field(ui,"XMLTV guide (optional)",&mut d.guide,"https://… or local .xml file",!self.reveal);
                    }
                    ui.checkbox(&mut self.reveal,"Show password and private URLs");
                    ui.small("Saved sources are protected by your Windows account. Only one source is active at a time.");
                    if ui.add(Button::new(RichText::new("Connect & save").strong().color(self.paper())).fill(self.accent()).corner_radius(7)).clicked(){
                        self.reveal=false;self.connect(self.draft.clone());
                    }
                });
                if self.loading{ui.spinner();}
                if !self.feedback.is_empty(){ui.colored_label(self.accent(),&self.feedback);}
            });
            if self.source.configured(){
                ui.small(&self.guide_status);ui.label(&self.account);if ui.button("Reconnect").clicked(){self.sources()}
 ui.label(format!("Active source   ·   {}   ·   {} channels",if self.source.xtream{"Xtream Codes"}else{"M3U playlist"},self.channels.len()));
            }
            ui.separator();
            ui.small(format!("SportsHub  v{}",env!("CARGO_PKG_VERSION")));
            ui.horizontal_wrapped(|ui|{
            if ui.button("Check for updates").clicked(){self.upgrade="Checking releases…".into();let tx=self.tx.clone();thread::spawn(move||{let _=tx.send(Msg::Upgrade(storage::check_release()));});}
            ui.hyperlink_to("Releases","https://github.com/RaminAmiri/SportsHub/releases");
            if ui.button("Clear sports cache").clicked(){let tx=self.tx.clone();self.logos.clear();thread::spawn(move||{let _=tx.send(Msg::CacheSize(storage::trim(&dir(),0)));});}
            ui.small(format!("Last cache scan   {:.1} MB",self.cache_size as f64/1048576.));
            });
            ui.label(&self.upgrade);
        });
    }
}

#[cfg(windows)]
fn round_window(ctx: &Context, frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
        fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
            w: i32,
            h: i32,
        ) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get();
    let diameter = ctx.input(|i| {
        let v = i.viewport();
        if v.maximized == Some(true) || v.fullscreen == Some(true) {
            0
        } else {
            (28. * v.native_pixels_per_point.unwrap_or(1.)).round() as i32
        }
    });
    let mut rect = [0; 4];
    // The frame owns the HWND for this call. Windows takes the region only on success.
    unsafe {
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let w = rect[2] - rect[0];
        let h = rect[3] - rect[1];
        let key = Id::new("window-region");
        let state = (hwnd, w, h, diameter);
        if w <= 0 || h <= 0 || ctx.data(|d| d.get_temp(key)) == Some(state) {
            return;
        }
        let region = if diameter == 0 {
            0
        } else {
            let r = CreateRoundRectRgn(0, 0, w + 1, h + 1, diameter, diameter);
            if r == 0 {
                return;
            }
            r
        };
        if SetWindowRgn(hwnd, region, 1) != 0 {
            ctx.data_mut(|d| d.insert_temp(key, state));
        } else if region != 0 {
            DeleteObject(region);
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        round_window(ctx, frame);
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--cinema-test") {
            self.live.hud = None;
        }
        let logical = ctx.screen_rect().size() * ctx.zoom_factor();
        let zoom = (logical.x / 400.).min(logical.y / 420.).clamp(0.73, 1.);
        if (ctx.zoom_factor() - zoom).abs() > 0.015 {
            ctx.set_zoom_factor(zoom);
        }
        self.configure(ctx);
        style::resize(ctx);
        self.poll(ctx);
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--preferences-test") {
            self.page = Page::Settings
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--dock-test") {
            self.live.collapsed = true;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--watch-test") {
            self.page = Page::Watch
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--mini-test") && self.dialog.is_none() {
            if let Some(g) = self.games.iter().find(|g| g.state == 1).cloned() {
                self.dialog = Some((g, false))
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--team-test") && self.profile.is_none() {
            if let Some(g) = self.games.iter().find(|g| g.l == 0).cloned() {
                self.team_profile(g.l, g.a);
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--details-test") && self.dialog.is_none() {
            if let Some(g) = self.games.iter().find(|g| g.state == 0).cloned() {
                self.dialog = Some((g, false))
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--snapshot") && self.start.elapsed().as_secs() > 5 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            {
                for ev in ctx.input(|i| i.events.clone()) {
                    if let Event::Screenshot { image, .. } = ev {
                        let buf: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        let _ = image::save_buffer(
                            "preview.png",
                            &buf,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        );
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }
        if self.profile.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dialog = None
        }
        let cinema = !self.playing.is_empty() && !self.live.collapsed;
        if cinema {
            ctx.layer_painter(LayerId::background()).rect_filled(
                ctx.screen_rect(),
                0,
                Color32::BLACK,
            );
        } else {
            self.canvas(ctx);
        }
        if !cinema {
            self.window_strip(ctx);
        }
        if self.start.elapsed().as_millis() < 320
            || (self.games.is_empty() && self.busy && self.start.elapsed().as_millis() < 850)
        {
            CentralPanel::default().show(ctx, |ui| {
                let painter = ui.painter().clone();
                let p = &painter;
                let c = ui.max_rect().center();
                style::logo(
                    ui,
                    Rect::from_center_size(c - vec2(0., 33.), Vec2::splat(66.)),
                );
                let t = self.start.elapsed().as_secs_f32() * 5.;
                for i in 0..28 {
                    let a = t + i as f32 * 0.13;
                    p.circle_filled(
                        c + vec2(a.cos(), a.sin()) * 48. - vec2(0., 33.),
                        3.,
                        self.accent().gamma_multiply(i as f32 / 28.),
                    );
                }
                p.text(
                    c + vec2(0., 42.),
                    Align2::CENTER_CENTER,
                    "SportsHub",
                    FontId::proportional(37.),
                    self.ink(),
                );
            });
            ctx.request_repaint();
            return;
        }
        if !cinema && !self.playing.is_empty() {
            self.island(ctx);
        }
        self.advanced(ctx);
        CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(if cinema {
                        Color32::BLACK
                    } else {
                        Color32::TRANSPARENT
                    })
                    .inner_margin(if cinema {
                        0
                    } else if ctx.screen_rect().width() < 620. {
                        10
                    } else {
                        14
                    }),
            )
            .show(ctx, |ui| {
                if !self.playing.is_empty() && !self.live.collapsed {
                    self.video(ui);
                    self.overlay(ui);
                    return;
                }
                match self.page {
                    Page::Watch => self.home(ui),
                    Page::Settings => self.settings(ui),
                }
            });
        if !cinema && self.profile.is_none() && (self.show_channels || self.show_table) {
            let standings = self.show_table;
            let mut close = false;
            let modal = Modal::new(Id::new("match-tools")).show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 56.).min(840.));
                ui.set_max_height((ctx.screen_rect().height() - 70.).max(120.));
                ui.horizontal(|ui| {
                    ui.strong(if standings {
                        LEAGUES[self.league].0
                    } else {
                        "Channels"
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("Close").clicked()
                    });
                });
                if standings {
                    self.tables(ui)
                } else {
                    self.channel_list(ui, None)
                }
            });
            if close || modal.should_close() || !self.playing.is_empty() && !self.live.collapsed {
                self.show_channels = false;
                self.show_table = false;
            }
        }
        if self.diagnostics {
            self.first_frame
                .get_or_insert(self.start.elapsed().as_millis());
            if self.start.elapsed().as_secs() >= 8 {
                let _ = fs::write(
                    "startup-check.txt",
                    format!(
                        "dashboard_ms={} games={} loaded_images={} refresh_pending={}",
                        self.first_frame.unwrap_or_default(),
                        self.games.len(),
                        self.logos.values().filter(|b| b.is_some()).count(),
                        self.busy
                    ),
                );
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if self.profile.is_some() {
            self.profile_window(ctx);
            return;
        }
        if let Some((mut g, menu)) = self.dialog.clone() {
            if let Some(latest) = self.games.iter().find(|v| v.id == g.id && v.l == g.l) {
                g = latest.clone();
            }
            let modal = Modal::new(Id::new("fixture"))
                .frame(glass::glass().fill(self.paper()).inner_margin(18))
                .show(ctx, |ui| {
                    let w = (ctx.screen_rect().width() - 52.).min(755.);
                    ui.set_width(w);
                    ScrollArea::vertical()
                        .min_scrolled_height((ctx.screen_rect().height() - 95.).clamp(100., 330.))
                        .max_height(ctx.screen_rect().height() - 75.)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.heading("Match details");
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Close").clicked() {
                                        self.dialog = None;
                                    }
                                });
                            });
                            if self.tab == sports::Tab::Overview {
                                self.fixture_row(ui, &g);
                                glass::glass().fill(self.base()).show(ui, |ui| {
                                    ui.set_width(w - 26.);
                                    ui.horizontal_wrapped(|ui| {
                                        if !menu
                                            && g.action(false) != 0
                                            && ui.button("▶  Watch").clicked()
                                        {
                                            self.open(&g, false);
                                        }
                                        if !menu && ui.button("Channels").clicked() {
                                            self.dialog = Some((g.clone(), true))
                                        }
                                    });
                                });
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(self.accent(), g.title());
                                    ui.strong(g.score(self.hide));
                                });
                            }
                            self.sports_tabs(ui, &g);
                            if menu && self.tab == sports::Tab::Overview {
                                self.channel_list(ui, Some(&g))
                            }
                        });
                });
            if modal.should_close() {
                self.dialog = None
            }
        }
    }
}
fn main() -> eframe::Result {
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--player-test") {
        let mut p = player::Player::new().unwrap();
        let ok = p.send(&["loadfile", "http://127.0.0.1:18347/test.y4m", "replace"]);
        thread::sleep(Duration::from_millis(1600));
        let frame = p.frame(320, 180).unwrap();
        let range = p.range();
        let seek = p.seek(6.);
        thread::sleep(Duration::from_millis(650));
        let _ = p.frame(320, 180);
        let forward = p.seconds();
        let rewind = p.seek(3.);
        thread::sleep(Duration::from_millis(650));
        let _ = p.frame(320, 180);
        let at = p.seconds();
        let live = p.range().is_some_and(|(_, end)| p.seek(end));
        thread::sleep(Duration::from_millis(600));
        let _ = p.frame(320, 180);
        let edge = p.seconds();
        let audio = p.send(&["set", "aid", "2"]);
        let after_switch = p.range();
        let sub = p.send(&["set", "sid", "1"]);
        thread::sleep(Duration::from_millis(400));
        let sid = p.property("sid");
        let selected = p.property("aid");
        let decoder = p.property("hwdec-current");
        let tracks = p.property("track-list/count");
        let red = frame.pixels.iter().any(|v| v.r() > 180 && v.g() < 60);
        let playing = p.flag("idle-active") == Some(false);
        p.send(&["set", "pause", "yes"]);
        let paused = p.flag("pause") == Some(true);
        p.send(&["stop"]);
        fs::write(
            "player-test.txt",
            format!("edge={edge:?} live={live} post_switch={after_switch:?} forward={forward:?} rewind={rewind} sub={sub} sid={:?} audio={audio} selected={selected:?} seek={seek} at={at:?} range={range:?} decoder={decoder:?} tracks={tracks:?} red={red} accepted={ok} playing={playing} pause={paused}",sid),
        )
        .unwrap();
        return Ok(());
    }
    if std::env::args().any(|a| a == "--check") {
        let v = data::json(&board(0, today()));
        let s = format!(
            "fixtures={} mpv={}",
            v.map(|v| parse(&v, 0).len()).unwrap_or_default(),
            player::Player::new().is_some()
        );
        let _ = fs::write("check.txt", s);
        return Ok(());
    }
    eframe::run_native(
        "SportsHub",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_inner_size(
                    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--tiny") {
                        [320., 260.]
                    } else if cfg!(debug_assertions) && std::env::args().any(|a| a == "--small") {
                        [380., 610.]
                    } else {
                        [1250., 790.]
                    },
                )
                .with_icon(style::shared_icon())
                .with_resizable(true)
                .with_min_inner_size([320., 260.])
                .with_decorations(false),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod logo_tests {
    use super::*;
    #[test]
    fn correct_pixel_size() {
        assert_eq!(physical_size(46., 1.5), 69);
        assert_eq!(physical_size(32., 2.), 64);
    }
    #[test]
    fn transparent_padding_and_aspect() {
        let mut img = image::RgbaImage::new(500, 500);
        for y in 200..300 {
            for x in 150..350 {
                img.put_pixel(x, y, image::Rgba([255, 245, 235, 255]));
            }
        }
        let mut data = std::io::Cursor::new(Vec::new());
        img.write_to(&mut data, image::ImageFormat::Png).unwrap();
        let (crest, dark) = decode_logo(data.get_ref(), 64).unwrap();
        assert_eq!(crest.size, [64, 32]);
        assert!(!dark);
    }
}
