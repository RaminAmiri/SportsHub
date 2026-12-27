#![windows_subsystem = "windows"]
mod provider;
use provider::Source;
mod data;
mod player;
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
const FAINT: Color32 = Color32::from_rgb(166, 186, 199);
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
    Logo(String, Vec<u8>),
}
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Table,
    Guide,
    Teams,
    Settings,
}
mod glass;
mod live;
use live::Live;
struct App {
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
    prev: Vec<Page>,
    next: Vec<Page>,
    date: NaiveDate,
    fav: HashSet<String>,
    pins: HashMap<String, String>,
    logos: HashMap<String, std::sync::Arc<[u8]>>,
    waiting: HashSet<String>,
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
    reminders: HashMap<String, (i64, String)>,
    notice: String,
}
impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(13., 8.);
            s.spacing.item_spacing = vec2(9., 9.);
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(15.));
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
            page: Page::Home,
            prev: vec![],
            next: vec![],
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
            reminders: serde_json::from_value(p["reminders"].clone()).unwrap_or_default(),
            notice: String::new(),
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
        app.request_scores(false);
        app.sources();
        app
    }
    fn save_config(&mut self) {
        let mut v = json!({"theme":self.theme,"hide":self.hide,"teams":self.fav,"pins":self.pins,"reminders":self.reminders});
        if !dir().join("sources.bin").exists() && self.source.configured() {
            let old = read_json(dir().join("preferences.json"));
            if old["playlist"].is_string() {
                v["playlist"] = old["playlist"].clone();
                v["xml"] = old["xml"].clone();
            }
        }
        if storage::save(&dir(), &v).is_err() {
            self.notice = "Unable to write portable profile".into()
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
        let mut jobs = vec![];
        let mut active = HashSet::new();
        for d in 0..3 {
            for l in 0..LEAGUES.len() {
                if self.filter.is_none_or(|f| f == l) {
                    let date = self.date + Days::days(d);
                    let url = board(l, date);
                    if date == today() {
                        active.insert(url.clone());
                    }
                    jobs.push((l, url))
                }
            }
        }
        for id in &self.fav {
            if let Some(job) = schedule(id) {
                jobs.push(job)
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
                        && !active.contains(url)
                        && fs::metadata(cache(url))
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age.as_secs() < 900)
                    {
                        recent.insert(url.clone());
                    }
                    cached.extend(parse(&v, *l));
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
                            tx.send(Msg::Scores(n, parse(&v, l))).is_ok()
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
    fn merge(&mut self, items: Vec<Game>) {
        for g in items {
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
            self.preload(&url)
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
    fn go(&mut self, page: Page) {
        if self.page != page {
            self.prev.push(self.page);
            self.page = page;
            self.next.clear();
            self.search.clear();
        }
        if page == Page::Table {
            self.load_table()
        }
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
                Msg::Scores(n, v) if n == self.seq => self.merge(v),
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
                    self.feedback = s.clone();
                    self.notice = s;
                }
                Msg::Logo(url, b) => {
                    self.waiting.remove(&url);
                    if self.logos.len() >= 384 {
                        self.logos.clear();
                    }
                    self.logos.insert(url, b.into());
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
        if self.last.elapsed().as_secs() > 90 && !self.busy {
            self.logos.retain(|_, b| !b.is_empty());
            self.request_scores(false)
        }
        let now = Local::now().timestamp();
        let count = self.reminders.len();
        self.reminders.retain(|_, (ts, name)| {
            if *ts <= now {
                if now - *ts < 600 {
                    self.notice = format!("Starting soon · {name}");
                    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                        UserAttentionType::Informational,
                    ));
                }
                false
            } else {
                true
            }
        });
        if count != self.reminders.len() {
            self.save_config()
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
        if let Some(b) = self.logos.get(url) {
            if !b.is_empty() {
                Image::from_bytes(format!("bytes://{}.png", url), b.clone()).paint_at(ui, rect);
                return;
            }
        } else {
            self.preload(url)
        }
        ui.painter()
            .circle_filled(pos, size * 0.4, Color32::from_white_alpha(22));
    }
    fn preload(&mut self, url: &String) {
        if url.starts_with("https://")
            && !self.logos.contains_key(url)
            && self.waiting.len() < 8
            && self.waiting.insert(url.clone())
        {
            let tx = self.tx.clone();
            let url = url.clone();
            thread::spawn(move || {
                let path = cache(&url);
                let b = fs::read(&path)
                    .ok()
                    .filter(|bytes| image::guess_format(bytes).is_ok())
                    .or_else(|| {
                        fetch(&url, 2_000_000).filter(|bytes| image::guess_format(bytes).is_ok())
                    })
                    .unwrap_or_default();
                if !b.is_empty() && fs::metadata(&path).map_or(true, |m| m.len() != b.len() as u64)
                {
                    let _ = storage::atomic(&path, &b);
                }
                let _ = tx.send(Msg::Logo(url, b));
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

    fn poster(&mut self, ui: &mut Ui, g: &Game, w: f32, h: f32, detail: bool) {
        let (rect, r) = ui.allocate_exact_size(
            vec2(w, h),
            if detail {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        if !ui.is_rect_visible(rect) {
            return;
        }
        let hover = r.hovered() && !detail;
        let time = ui.input(|i| i.time);
        let since = ui.data_mut(|d| {
            let k = r.id.with("time");
            if hover {
                *d.get_temp_mut_or_insert_with(k, || time)
            } else {
                d.remove::<f64>(k);
                time
            }
        });
        let big = hover && time - since > 2.;
        if hover {
            ui.ctx().request_repaint_after(Duration::from_millis(80))
        }
        let zoom = ui
            .ctx()
            .animate_bool_with_time(r.id.with("zoom"), big, 0.22);
        let boxr = rect.shrink(if detail { 0. } else { 4. * (1. - zoom) });
        let c = boxr.center();
        let painter = ui.painter().clone();
        let p = &painter;
        p.rect_filled(boxr, 18, Color32::from_rgb(22, 34, 48));
        let mut mesh = Mesh::default();
        for i in 0..=128u32 {
            let t = i as f32 / 128.;
            let x = boxr.left() + t * boxr.width();
            let d = (18. - (x - boxr.left()).min(boxr.right() - x)).clamp(0., 18.);
            let dy = 18. - (324. - d * d).sqrt();
            for (y, lit) in [(boxr.top() + dy, 1.12), (boxr.bottom() - dy, 0.57)] {
                let mut rgb = [0; 3];
                for j in 0..3 {
                    rgb[j] =
                        (lit * (21.
                            + (g.a.color[j] as f32 * (1. - t) + g.b.color[j] as f32 * t)
                                * 0.69
                                * (0.22 + (t - 0.5).abs() * 1.56))) as u8;
                }
                mesh.colored_vertex(pos2(x, y), Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            }
            if i > 0 {
                let n = i * 2;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n, n - 1, n + 1);
            }
        }
        p.add(Shape::mesh(mesh));
        for (side, team) in [(-1., &g.a), (1., &g.b)] {
            if let Some(bytes) = self.logos.get(&team.logo).filter(|b| !b.is_empty()) {
                let image = Image::from_bytes(format!("bytes://{}.png", team.logo), bytes.clone())
                    .tint(Color32::from_white_alpha(if detail { 5 } else { 3 }));
                let mut art = ui.new_child(UiBuilder::new().max_rect(boxr));
                art.set_clip_rect(ui.clip_rect().intersect(boxr.shrink(5.)));
                image.paint_at(
                    &art,
                    Rect::from_center_size(c + vec2(side * w * 0.36, 0.), Vec2::splat(h * 1.3)),
                );
            }
        }
        p.rect_stroke(
            boxr,
            18,
            Stroke::new(
                1.0f32,
                if hover {
                    M
                } else {
                    Color32::from_white_alpha(38)
                },
            ),
            StrokeKind::Inside,
        );
        let text = |x, y, s: &str, size, col| {
            p.text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size),
                col,
            );
        };
        let top = boxr.top() + 21.;
        text(
            c.x,
            top,
            &format!(
                "{}   ·   {}",
                LEAGUES[g.l].0,
                if g.state == 1 {
                    "LIVE".to_owned()
                } else {
                    g.start.format("%a, %b %d").to_string()
                }
            ),
            14.,
            if g.state == 1 { Color32::LIGHT_RED } else { M },
        );
        let size = if detail { (w * 0.14).min(98.) } else { 51. };
        for (i, t) in [&g.a, &g.b].iter().enumerate() {
            let x = c.x + w * if i == 0 { -0.31 } else { 0.31 };
            self.logo(ui, t, pos2(x, c.y - 5.), size);
            let label = if detail && w > 510. {
                t.name.as_str()
            } else {
                &t.code
            };
            text(
                x,
                c.y + size / 2. + 12.,
                label,
                if detail { 16. } else { 14. },
                Color32::WHITE,
            );
            if detail && !self.hide {
                text(x, c.y + size / 2. + 35., &t.record, 13., FAINT)
            }
        }
        text(
            c.x,
            c.y - 6.,
            &g.score(self.hide),
            if detail { 32. } else { 22. },
            Color32::WHITE,
        );
        if !self.hide && g.state != 0 {
            text(c.x, c.y + 19., &g.status, 12., FAINT)
        }
        if detail {
            text(
                c.x,
                boxr.bottom() - 18.,
                &g.start
                    .format("%A, %B %d, %Y   ·   %H:%M local")
                    .to_string(),
                14.,
                Color32::WHITE,
            );
        }
        if big {
            r.clone().on_hover_text(format!(
                "{}\n{}    {}\n{}",
                g.title(),
                g.start.format("%a %d %b, %H:%M"),
                LEAGUES[g.l].0,
                g.venue
            ));
        }
        if !detail {
            let hold = r.is_pointer_button_down_on()
                && ui.input(|i| {
                    i.pointer
                        .press_start_time()
                        .is_some_and(|s| i.time - s > 0.55)
                        && !i.pointer.is_decidedly_dragging()
                });
            if r.is_pointer_button_down_on() {
                ui.ctx().request_repaint();
            }
            if hold || r.secondary_clicked() {
                self.open(g, true)
            } else if r.clicked() {
                self.open(g, false)
            }
        }
    }
    fn filters(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("league-select")
                .selected_text(self.filter.map(|l| LEAGUES[l].0).unwrap_or("All leagues"))
                .width(132.)
                .show_ui(ui, |ui| {
                    let mut chosen = self.filter;
                    ui.selectable_value(&mut chosen, None, "All leagues");
                    for (l, (name, _)) in LEAGUES.iter().enumerate() {
                        ui.selectable_value(&mut chosen, Some(l), *name);
                    }
                    if chosen != self.filter {
                        self.filter = chosen;
                        self.refresh()
                    }
                });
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
            if ui
                .button(if self.hide {
                    "Show scores"
                } else {
                    "Hide scores"
                })
                .clicked()
            {
                self.hide = !self.hide;
                self.save_config()
            }
            if ui.available_width() > 155. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.busy {
                        ui.spinner();
                    } else {
                        ui.small(&self.status);
                    }
                });
            }
        });
    }
    fn home(&mut self, ui: &mut Ui) {
        let compact = ui.available_height() < 430. || ui.available_width() < 560.;
        if !compact {
            self.filters(ui);
        }
        let games: Vec<_> = self
            .games
            .iter()
            .filter(|g| {
                self.filter.is_none_or(|l| g.l == l)
                    && (self.page != Page::Teams || self.favorite(g))
            })
            .cloned()
            .collect();
        let mut featured: Vec<_> = games
            .iter()
            .filter(|g| {
                self.favorite(g)
                    && sportshub::fixture_rank(
                        g.state,
                        g.start.timestamp_millis(),
                        Local::now().timestamp_millis(),
                        1,
                    ) >= 0
            })
            .collect();
        featured.sort_by_key(|g| g.state != 1);
        {
            let scroll = ScrollArea::vertical().id_salt((
                "feed",
                self.date,
                self.filter,
                self.page == Page::Teams,
            ));
            if self.start.elapsed().as_millis() < 320 {
                scroll.vertical_scroll_offset(0.)
            } else {
                scroll
            }
        }
        .auto_shrink(false)
        .show(ui, |ui| {
            if self.page == Page::Teams && self.fav.is_empty() {
                ui.heading("Follow a team from Standings to see its upcoming games.");
            }
            if compact {
                self.filters(ui);
            }
            self.spotlight(ui, &games);
            let mut count = 0;
            for (k, name) in ["Live now", "Scheduled", "Tomorrow", "In two days", "Final"]
                .iter()
                .enumerate()
            {
                let row: Vec<_> = games
                    .iter()
                    .filter(|g| {
                        let d = (g.day() - self.date).num_days();
                        match k {
                            0 => g.state == 1 && (d == 0 || self.date == today()),
                            1 => g.state == 0 && d == 0,
                            2 => g.state == 0 && d == 1,
                            3 => g.state == 0 && d == 2,
                            _ => d == 0 && g.state == 2,
                        }
                    })
                    .collect();
                if row.is_empty() {
                    continue;
                }
                count += row.len();
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    ui.heading(*name);
                    ui.colored_label(self.accent(), row.len().to_string());
                });
                let viewport = ui.available_width();
                let card_width = ((viewport + 9.) / ((viewport / 264.).floor().clamp(1., 6.)) - 9.)
                    .clamp(248., 350.);
                ScrollArea::horizontal().id_salt(k).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for g in row {
                            self.poster(ui, g, card_width, card_width * 0.55, false)
                        }
                    });
                });
            }
            if count == 0 && !self.busy && featured.is_empty() {
                ui.add_space(35.);
                ui.heading("No matches available");
                ui.label("Try another date or league, or refresh the schedule.");
            }
            if self.page == Page::Teams {
                for g in featured.iter().skip(1).take(25) {
                    if ui
                        .button(format!(
                            "{}    {}",
                            g.start.format("%a %d %b %H:%M"),
                            g.title()
                        ))
                        .clicked()
                    {
                        self.open(g, false)
                    }
                }
            }
        });
    }
    fn tables(&mut self, ui: &mut Ui) {
        ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (l, (name, _)) in LEAGUES.iter().enumerate() {
                    if ui.selectable_label(self.league == l, *name).clicked() {
                        self.league = l;
                        self.load_table()
                    }
                }
            });
        });
        if self.table.is_null() {
            ui.spinner();
            return;
        }
        let mut selected_team = None;
        let mut follow = None;
        ScrollArea::both()
            .id_salt(("standings", self.league))
            .show(ui, |ui| {
                let mut count = 0;
                for group in list(&self.table["children"]).chain(std::iter::once(&self.table)) {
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
                            if ui
                                .add_sized([210., 28.], Button::new(&t.name).truncate())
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
    fn settings(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui,|ui|{
            self.themes(ui);
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui|{
                ui.heading("IPTV connection");
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    ui.hyperlink_to("© 2026 @Ramiirio","https://x.com/Ramiirio");
                });
            });
            ui.label("Choose a source for live channels and the TV guide.");
            ui.add_space(6.);
            glass::glass().fill(self.paper().gamma_multiply(0.87)).inner_margin(if ui.available_width()<500.{12}else{22}).show(ui,|ui|{
                ui.set_width(ui.available_width().min(780.));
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
                    if ui.add(Button::new(RichText::new("Connect & save").strong().color(self.paper())).fill(self.ink()).corner_radius(16)).clicked(){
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
            ui.heading(format!("SportsHub  v{}",env!("CARGO_PKG_VERSION")));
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

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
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
        if std::env::args().any(|a| a == "--team-test") && self.profile.is_none() {
            if let Some(g) = self.games.iter().find(|g| g.l == 0).cloned() {
                self.team_profile(g.l, g.a);
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--lineup-test") && self.dialog.is_none() {
            if let Some(g) = self
                .games
                .iter()
                .find(|g| g.state != 0 && g.l == 0)
                .cloned()
            {
                self.dialog = Some((g, false));
                self.tab = sports::Tab::Lineups;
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
        if !cinema || !self.live.fullscreen {
            TopBottomPanel::top("chrome")
                .frame(Frame::NONE.inner_margin(9))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("‹").on_hover_text("Back").clicked() {
                            if !self.playing.is_empty() && !self.live.collapsed {
                                self.live.collapsed = true;
                                if self.live.fullscreen {
                                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                                    self.live.fullscreen = false;
                                }
                            } else if self.dialog.take().is_none() {
                                if let Some(p) = self.prev.pop() {
                                    self.next.push(self.page);
                                    self.page = p
                                }
                            }
                        }
                        if ui.button("›").on_hover_text("Forward").clicked() {
                            if let Some(p) = self.next.pop() {
                                self.prev.push(self.page);
                                self.page = p
                            }
                        }
                        if ui
                            .button("⟳")
                            .on_hover_text("Refresh schedules and guide")
                            .clicked()
                        {
                            self.refresh();
                            self.sources();
                            if self.page == Page::Table {
                                self.load_table()
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for i in 0..3 {
                                let (r, s) = ui.allocate_exact_size(vec2(18., 26.), Sense::click());
                                ui.painter().circle_filled(
                                    r.center(),
                                    6.,
                                    [
                                        Color32::from_rgb(248, 93, 93),
                                        Color32::from_rgb(255, 191, 45),
                                        Color32::from_rgb(53, 203, 112),
                                    ][i],
                                );
                                if s.clicked() {
                                    ctx.send_viewport_cmd(match i {
                                        0 => ViewportCommand::Close,
                                        1 => ViewportCommand::Minimized(true),
                                        _ => ViewportCommand::Maximized(
                                            !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                                        ),
                                    })
                                }
                            }
                            let drag = ui.allocate_response(
                                vec2(ui.available_width(), 27.),
                                Sense::click_and_drag(),
                            );
                            if drag.drag_started() {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
                            }
                            if drag.double_clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Maximized(
                                    !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                                ))
                            }
                        });
                    });
                });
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
        if !cinema && (!self.playing.is_empty() || !self.notice.is_empty()) {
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
                        24
                    }),
            )
            .show(ctx, |ui| {
                if !self.playing.is_empty() && !self.live.collapsed {
                    self.video(ui);
                    self.overlay(ui);
                    return;
                }
                self.navigation(ui);
                let t = ctx.animate_value_with_time(
                    Id::new("switch-page"),
                    self.page as u8 as f32,
                    0.2,
                );
                let delta = (t - self.page as u8 as f32).abs().min(1.);
                ui.add_space(3. + 9. * delta);
                ui.set_opacity(1. - 0.38 * delta);
                match self.page {
                    Page::Home | Page::Teams => self.home(ui),
                    Page::Table => self.tables(ui),
                    Page::Guide => self.channel_list(ui, None),
                    Page::Settings => self.settings(ui),
                }
            });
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
                        self.logos.values().filter(|b| !b.is_empty()).count(),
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
                        .min_scrolled_height((ctx.screen_rect().height() - 95.).clamp(100., 490.))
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
                                self.poster(ui, &g, w, 265., true);
                                glass::glass().fill(self.ink().gamma_multiply(0.07)).show(
                                    ui,
                                    |ui| {
                                        ui.set_width(w - 26.);
                                        ui.horizontal_wrapped(|ui| {
                                            if g.state == 0 {
                                                let minutes =
                                                    (g.start - Local::now()).num_minutes();
                                                if minutes > 0 {
                                                    ui.strong(if minutes >= 1440 {
                                                        format!(
                                                            "Starts in {}d {}h",
                                                            minutes / 1440,
                                                            minutes % 1440 / 60
                                                        )
                                                    } else {
                                                        format!(
                                                            "Starts in {}h {}m",
                                                            minutes / 60,
                                                            minutes % 60
                                                        )
                                                    });
                                                }
                                            } else {
                                                ui.strong(if g.state == 1 {
                                                    "Live now"
                                                } else {
                                                    "Final"
                                                });
                                            }
                                            if !g.venue.is_empty() {
                                                ui.colored_label(self.accent(), &g.venue);
                                            }
                                        });
                                    },
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for t in [&g.a, &g.b] {
                                        let k = key(g.l, t);
                                        if ui
                                            .selectable_label(
                                                self.fav.contains(&k),
                                                format!("★ {}", t.code),
                                            )
                                            .clicked()
                                        {
                                            self.follow(k)
                                        }
                                    }
                                    if g.state == 0 {
                                        if ui
                                            .button(if self.reminders.contains_key(&g.id) {
                                                "Cancel reminder"
                                            } else {
                                                "Remind me · 5 min"
                                            })
                                            .clicked()
                                        {
                                            if self.reminders.remove(&g.id).is_none() {
                                                self.reminders.insert(
                                                    g.id.clone(),
                                                    (g.start.timestamp() - 300, g.title()),
                                                );
                                            }
                                            self.save_config()
                                        }
                                    }
                                    if !menu && ui.button("Channels").clicked() {
                                        self.dialog = Some((g.clone(), true))
                                    }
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
