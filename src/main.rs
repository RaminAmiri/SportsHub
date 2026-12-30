#![windows_subsystem = "windows"]
mod provider;
use provider::Source;
mod data;
mod settings;
#[cfg(windows)]
mod tray;
use settings::Section;
mod player;
mod poster;
mod ribbon;
mod selection;
mod sports;
mod storage;
mod style;
mod teams;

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
    Roster(usize, Vec<Team>),
    TeamSearch((&'static str, String), Option<Vec<(usize, Team)>>),

    Cached(Source, Vec<Channel>, Vec<Station>),
    Upgrade(String),
    CacheSize(u64),
    CacheCleared(u64),
    Scores(u64, Vec<Game>),
    Done(u64, usize),

    Profile(String, Value, Vec<Game>),
    Account(Source, String),
    Channels(
        Source,
        Vec<Channel>,
        String,
        Vec<Station>,
        Vec<(bool, String)>,
    ),
    Logo((String, u32), Option<(ColorImage, bool)>),
}
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Watch,
    Teams,
    Settings,
}
mod ambient;
mod channels;
mod front;
mod glass;
mod hero;
mod live;
use live::Live;
struct App {
    hero: hero::Carousel,
    selection: selection::Selection,
    hardware: bool,
    playback: settings::Playback,
    mark: usize,
    theme: usize,
    ambient: ambient::Ambient,
    phase: f32,
    featured_colors: Option<[u32; 2]>,
    active_theme: Option<usize>,
    theme_colors: Option<[Color32; 2]>,
    diagnostics: bool,
    first_frame: Option<u128>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    games: Vec<Game>,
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
    teams: teams::Teams,
    pins: HashMap<String, String>,
    frame_no: u64,
    logo_use: HashMap<(String, u32), u64>,
    logos: HashMap<(String, u32), Option<(TextureHandle, bool, std::sync::Arc<ColorImage>)>>,
    waiting: HashSet<(String, u32)>,
    channels: Vec<Channel>,
    stations: Vec<Station>,
    fights: Vec<Broadcast>,
    source: Source,
    draft: Source,
    guide_rows: [Vec<String>; 2],
    editing: bool,
    guide_edit: Option<usize>,
    saving_source: bool,
    disconnecting: bool,
    guide_results: Vec<(bool, String)>,
    synced_at: Option<Instant>,
    listings: usize,
    feedback: String,
    reveal: bool,
    browser: channels::Browser,
    hide: bool,
    section: Section,
    key_editor: Option<settings::KeyEditor>,
    clearing: bool,
    window_size: Option<[f32; 2]>,
    position: Option<[i32; 2]>,
    restore_position: bool,
    player: Option<player::Player>,
    live: Live,
    account: String,
    playing: String,
    paused: bool,
    status: String,
    busy: bool,
    seq: u64,
    launch: ribbon::Launch,
    start: Instant,
    last: Instant,
    loading: bool,
    next_sync: Instant,
    refresh_minutes: u64,
    buffer_seconds: u64,
    guide_tick: Instant,
    sync_failures: u32,
    guide_status: String,
    tray_enabled: bool,
    tray_active: bool,
    stream: live::Preferences,
    successful: std::collections::HashMap<String, String>,
    auto_check: bool,
    shortcuts_map: [usize; 5],
    upgrade: String,
    last_check: Option<String>,
    cache_size: u64,
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    leagues: HashMap<usize, String>,
}
impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = FontDefinitions::default();
        for (family, name) in [
            ("Body", "Inter"),
            ("Display", "segoeuib.ttf"),
            ("Medium", "Inter Medium"),
            ("Score", "Barlow"),
            ("Icons", "segmdl2.ttf"),
        ] {
            let mut faces = fonts.families[&FontFamily::Proportional].clone();
            let embedded: Option<&'static [u8]> = match family {
                "Body" => Some(include_bytes!("../assets/fonts/Inter-400.ttf")),
                "Medium" => Some(include_bytes!("../assets/fonts/Inter-600.ttf")),
                "Score" => Some(include_bytes!("../assets/fonts/Barlow-SemiBold.ttf")),
                _ => None,
            };
            if let Some(bytes) = embedded {
                fonts
                    .font_data
                    .insert(name.into(), FontData::from_static(bytes).into());
                faces.insert(0, name.into());
            } else if let Some(bytes) = std::env::var_os("WINDIR")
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
                FontId::new(20., FontFamily::Name("Medium".into())),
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
            playback: settings::Playback::load(&p),
            hardware: p["hardware"].as_bool().unwrap_or(true),
            ambient: ambient::Ambient::load(&p["ambient"], p["theme"] == 4),
            phase: 0.,
            featured_colors: None,
            mark: style::mark_index(&p),
            theme: p["theme"].as_u64().unwrap_or(0).min(4) as usize,
            active_theme: None,
            theme_colors: None,
            diagnostics: std::env::args().any(|a| a == "--startup-check"),
            first_frame: None,
            tx,
            rx,
            games: vec![],
            profile: None,
            started: Instant::now(),
            table: Value::Null,
            league: 0,
            filter: None,
            page: Page::Watch,

            show_table: false,
            hero: Default::default(),
            show_channels: false,
            date: today(),
            fav: selection::load_teams(&p),
            teams: teams::Teams::load(&p),
            pins: serde_json::from_value(p["pins"].clone()).unwrap_or_default(),
            frame_no: 0,
            logo_use: HashMap::new(),
            logos: HashMap::new(),
            waiting: HashSet::new(),
            channels: vec![],
            stations: vec![],
            fights: vec![],
            draft: source.clone(),
            guide_rows: [&source.guide, &source.custom]
                .map(|v| v.lines().map(str::to_owned).collect()),
            source,
            editing: false,
            guide_edit: None,
            saving_source: false,
            disconnecting: false,
            guide_results: Vec::new(),
            synced_at: None,
            listings: 0,
            feedback: String::new(),
            reveal: false,
            browser: Default::default(),
            hide: p["hide"].as_bool().unwrap_or(false),
            section: Section::General,
            key_editor: None,
            clearing: false,
            window_size: None,
            position: serde_json::from_value(
                read_json(dir().join("window.json"))["position"].clone(),
            )
            .ok(),
            restore_position: true,
            player: None,
            live: Live::default(),
            account: String::new(),
            playing: String::new(),
            paused: false,
            status: String::new(),
            busy: false,
            seq: 0,
            launch: Default::default(),
            start: Instant::now(),
            last: Instant::now(),
            loading: false,
            next_sync: Instant::now(),
            refresh_minutes: p["refresh_minutes"]
                .as_u64()
                .filter(|v| [0, 15, 30, 60, 180, 360, 720, 1440].contains(v))
                .unwrap_or(180),
            buffer_seconds: p["buffer_seconds"]
                .as_u64()
                .filter(|v| (5..=120).contains(v))
                .unwrap_or(20),
            guide_tick: Instant::now(),
            sync_failures: 0,
            guide_status: String::new(),
            tray_enabled: p["tray"].as_bool().unwrap_or(false),
            tray_active: false,
            stream: live::Preferences::load(&p["stream"]),
            successful: Default::default(),
            auto_check: p["auto_check"].as_bool().unwrap_or(false),
            shortcuts_map: settings::load_keys(&p["keys"]),
            upgrade: String::new(),
            last_check: None,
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
            if std::env::args().any(|a| a == "--about-test") {
                app.section = Section::About;
            }
            if std::env::args().any(|a| a == "--appearance-test") {
                app.section = Section::Appearance;
            }
            if std::env::args().any(|a| a == "--playback-test") {
                app.section = Section::Playback;
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--pip-test" || a == "--cinema-test") {
            app.channels = ["test.y4m", "blue.ts", "green.ts", "yellow.ts"]
                .into_iter()
                .map(|f| Channel {
                    name: f.into(),
                    url: format!("http://127.0.0.1:18347/{f}"),
                    ..Default::default()
                })
                .collect();
            if std::env::args().any(|a| a == "--cinema-test") {
                for (c, name) in app.channels.iter_mut().zip([
                    "Arena Sports HD",
                    "Blue Sports FHD",
                    "Courtside 4K",
                    "Arena Sports SD",
                ]) {
                    c.name = name.into();
                }
                app.play(0, &[0, 1, 2, 3]);
                app.live.fixture = Some((
                    "NBA".into(),
                    "Houston Rockets vs Oklahoma City Thunder".into(),
                ));
                if std::env::args().any(|a| a == "--controls-test") {
                    app.demo_controls();
                }
                return app;
            }
            app.play(0, &[]);
            app.demo_pip(ctx);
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
                    let index = Station::index(&c);
                    let _ = tx.send(Msg::Cached(source, c, index));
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
        if std::env::args().any(|a| a == "--general-test") {
            app.page = Page::Settings;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--iptv-test") {
            app.page = Page::Settings;
            app.section = Section::Iptv;
            if std::env::args().any(|a| a == "--guides-test") {
                app.guide_rows[1] = vec![String::new(); 3];
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--league-test") {
            app.section = Section::Sports;
            if std::env::args().any(|a| a == "--fighting-test") {
                app.selection.expanded.insert("mma".into());
            }
            #[cfg(debug_assertions)]
            if std::env::args().any(|a| a == "--europe-test") {
                app.selection
                    .expanded
                    .extend(["soccer", "Europe", "Europe/England", "basketball"].map(String::from));
            }
            app.page = Page::Settings;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--toolbar-test") {
            app.source = Source {
                m3u: "preview.m3u".into(),
                ..Default::default()
            };
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--channels-test") {
            app.channels = channels::demo();
            app.show_channels = true;
        }
        if app.auto_check && !app.diagnostics {
            app.upgrade = "Checking releases…".into();
            let tx = app.tx.clone();
            thread::spawn(move || {
                let _ = tx.send(Msg::Upgrade(storage::check_release()));
            });
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--demo-status")
            && app.section == Section::Iptv
            && !app.source.configured()
        {
            app.source = Source {
                xtream: true,
                server: "https://example.invalid".into(),
                ..Default::default()
            };
            app.reset_editor();
            app.channels = channels::demo();
            app.account = "Active  ·  Expires 19 Jan 2027  ·  Connections 0 / 1".into();
            app.guide_results = vec![(true, "21:22".into())];
            app.guide_status = "Last sync 21:22".into();
            app.listings = 6;
            app.next_sync = Instant::now() + Duration::from_secs(3600);
            app.diagnostics = true;
            return app;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--teams-test") {
            app.page = Page::Teams;
            if std::env::args().any(|a| a == "--edit-test") {
                app.open_teams();
                if std::env::args().any(|a| a == "--madrid-test") {
                    app.teams.query = "Real Madrid".into();
                }
            }
        }
        app.request_scores(false);
        app.sources();
        app
    }
    fn save_config(&mut self) {
        let mut v = json!({"app_logo":self.mark_name(),"stream":self.stream.saved(),"league_order":self.selection.league_order(),"region":self.selection.place().0,"country":self.selection.place().1,"keys":self.shortcuts_map,"tray":self.tray_enabled,"auto_check":self.auto_check,"wheel":self.playback.wheel,"double_full":self.playback.double_full,"remember_volume":self.playback.remember,"volume":self.playback.volume,"hud_ms":self.playback.hud_ms,"skip_secs":self.playback.skip_secs,"refresh_minutes":self.refresh_minutes,"buffer_seconds":self.buffer_seconds,"hardware":self.hardware,"catalog_version":2,"sport_order":self.selection.order,"competitions":self.selection.saved(),"theme":self.theme,"ambient":self.ambient.saved(),"hide":self.hide,"teams":self.fav,"pins":self.pins});
        v["team_info"] = self.teams.saved(&self.fav);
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
        let mut enabled = self.selection.enabled.clone();
        let personal = self.page == Page::Teams;
        if personal {
            for k in &self.fav {
                if let Some((l, _)) = schedule(k) {
                    enabled.insert(l);
                }
            }
        }
        let enabled = std::sync::Arc::new(enabled);
        let date = self.date;
        let now = today();
        let fav = &self.fav;
        self.games.retain(|g| {
            (g.day() - date).num_days().abs() <= 3
                || (g.state == 1 && (g.day() - now).num_days().abs() <= 1)
                || teams::owner(fav, &key(g.l, &g.a)).is_some()
                || teams::owner(fav, &key(g.l, &g.b)).is_some()
        });
        let mut jobs = vec![];
        let mut active = HashSet::new();
        let bulk =
            self.filter.is_none() && FOOTBALL.iter().filter(|r| enabled.contains(&r.0)).count() > 1;
        for d in 0..3 {
            let date = (if personal { now } else { self.date }) + Days::days(d);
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
                    || path.starts_with("guide/")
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
                if self.filter.is_none_or(|f| l == f) {
                    jobs.push((Some(l), url));
                }
            }
        }
        if personal {
            jobs.sort_by_key(|(_, url)| (!active.contains(url), !url.contains("/schedule?")));
        }
        let generation = self.generation.clone();
        use std::sync::atomic::Ordering;
        generation.store(n, Ordering::Relaxed);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut cached = vec![];
            let mut recent = HashSet::new();
            let mut first = true;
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
                    if first && !cached.is_empty() {
                        first = false;
                        let _ = tx.send(Msg::Scores(n, std::mem::take(&mut cached)));
                    }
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
        if items.is_empty() {
            return;
        }
        let mut lookup: HashMap<_, _> = self
            .games
            .iter()
            .enumerate()
            .map(|(i, g)| ((g.l, g.id.clone()), i))
            .collect();
        for g in items {
            if !individual(g.l) {
                for t in [&g.a, &g.b] {
                    if !t.id.is_empty() && !t.name.is_empty() {
                        self.teams
                            .known
                            .entry(key(g.l, t))
                            .or_insert_with(|| t.clone());
                    }
                }
            }
            if !self.selection.enabled.contains(&g.l) && !self.favorite(&g) {
                continue;
            }
            let i = *lookup
                .entry((g.l, g.id.clone()))
                .or_insert(self.games.len());
            if i == self.games.len() {
                self.games.push(g);
            } else if self.games[i].state <= g.state {
                let mut g = g;
                let prev = &self.games[i];
                if g.networks.is_empty() {
                    g.networks.clone_from(&prev.networks);
                }
                for (new, old) in [(&mut g.a, &prev.a), (&mut g.b, &prev.b)] {
                    if new.id == old.id {
                        if new.logo.is_empty() {
                            new.logo.clone_from(&old.logo);
                        }
                        if new.record.is_empty() {
                            new.record.clone_from(&old.record);
                        }
                        if new.score.is_empty() && g.state == prev.state {
                            new.score.clone_from(&old.score);
                        }
                        new.tint = new.tint.or(old.tint);
                    }
                }
                self.games[i] = g;
            }
        }
        self.games.sort_by_key(|g| g.start);
        if !self.playing.is_empty() && !self.live.in_pip() {
            return;
        }
        let mut priority: Vec<_> = self
            .games
            .iter()
            .filter(|g| g.day() == self.date || self.favorite(g))
            .collect();
        priority.sort_by_cached_key(|g| (!self.favorite(g), g.state != 1, g.state == 2));
        let urls: Vec<_> = priority
            .iter()
            .take(4)
            .flat_map(|g| [g.a.logo.clone(), g.b.logo.clone()])
            .collect();
        for url in urls {
            self.preload(&url, physical_size(poster::CREST, ctx.pixels_per_point()))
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
            let (c, s, results) = source.sync().unwrap_or_else(|e| (vec![], e.into(), vec![]));
            let ok = !c.is_empty();
            if ok && !s.contains("Guide unavailable") {
                if let Some(b) = storage::snapshot(&source, &c) {
                    let _ = storage::atomic(&dir().join("guide.bin"), &b);
                }
            }
            let index = Station::index(&c);
            let _ = tx.send(Msg::Channels(source.clone(), c, s, index, results));
            if ok {
                let label = source.account();
                let _ = tx.send(Msg::Account(source, label));
            }
        });
    }
    fn follow(&mut self, k: String) {
        if let Some(saved) = teams::owner(&self.fav, &k).cloned() {
            self.fav.remove(&saved);
        } else {
            self.fav.insert(k);
        }
        self.save_config();
        self.refresh()
    }
    fn poll(&mut self, ctx: &Context) {
        self.frame_no = ctx.cumulative_pass_nr();
        self.monitor(ctx);
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::TeamSearch(query, clubs) => self.teams.results(query, clubs),
                Msg::Roster(l, clubs) => self.teams.receive(l, clubs),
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
                Msg::Scores(n, v) if n == self.seq => self.merge(v, ctx),
                Msg::Done(n, bad) if n == self.seq => {
                    self.busy = false;
                    self.status = if bad == 0 {
                        format!("Updated {}", Local::now().format("%H:%M"))
                    } else {
                        format!("{} feeds unavailable · showing saved scores", bad)
                    }
                }
                Msg::Account(source, label) => {
                    if source == self.source {
                        self.account = label
                    }
                }
                Msg::CacheSize(bytes) => self.cache_size = bytes,
                Msg::CacheCleared(bytes) => {
                    self.cache_size = bytes;
                    self.clearing = false;
                }
                Msg::Upgrade(label) => {
                    self.upgrade = label;
                    self.last_check = Some(Local::now().format("%H:%M").to_string());
                }
                Msg::Cached(src, channels, index) => {
                    if src == self.source && self.channels.is_empty() {
                        self.fights = fights(&channels);
                        self.stations = index;
                        self.listings = channels.iter().filter(|ch| !ch.now.is_empty()).count();
                        self.channels = channels;
                        self.browser.invalidate();
                        self.refresh_source_search();

                        self.guide_status = "Saved guide · refreshing".into();
                    }
                }
                Msg::Channels(source, mut c, mut s, index, results) => {
                    if !c.is_empty() {
                        if !s.contains("unavailable") {
                            self.synced_at = Some(Instant::now());
                        }
                        self.guide_results = results;
                        if self.saving_source {
                            self.editing = false;
                            self.guide_edit = None;
                            self.reveal = false;
                        }
                    }
                    self.saving_source = false;
                    let retry = c.is_empty() || s.contains("Guide unavailable");
                    if retry && source == self.source && !self.channels.is_empty() {
                        restore_listings(&self.channels, &mut c);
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
                            self.refresh_minutes * 60
                        };
                        self.next_sync = Instant::now() + Duration::from_secs(delay);
                        self.guide_status = if retry && self.refresh_minutes == 0 {
                            "Sync failed · Retry manually".into()
                        } else if retry {
                            format!("Retry scheduled in {} seconds", delay)
                        } else {
                            format!("Last sync {}", Local::now().format("%H:%M"))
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
                        self.fights = fights(&c);
                        self.stations = index;
                        self.listings = c.iter().filter(|ch| !ch.now.is_empty()).count();
                        self.channels = c;
                        self.browser.invalidate();
                        self.refresh_source_search();
                    }
                    self.feedback = s;
                }
                Msg::Logo(url, b) => {
                    self.waiting.remove(&url);
                    if self.logos.len() >= 384 {
                        let mut keys: Vec<_> = self.logos.keys().cloned().collect();
                        keys.sort_unstable_by_key(|key| {
                            self.logo_use.get(key).copied().unwrap_or_default()
                        });
                        for old in keys.into_iter().take(64) {
                            self.logo_use.remove(&old);
                            self.logos.remove(&old);
                        }
                    }
                    self.logo_use.insert(url.clone(), ctx.cumulative_pass_nr());
                    self.logos.insert(
                        url,
                        b.map(|(img, dark)| {
                            let img = std::sync::Arc::new(img);
                            (
                                ctx.load_texture(
                                    "crest",
                                    ImageData::Color(img.clone()),
                                    TextureOptions::LINEAR,
                                ),
                                dark,
                                img,
                            )
                        }),
                    );
                }
                _ => {}
            }
        }
        if self.guide_tick.elapsed().as_secs() >= 15 {
            advance(&mut self.channels, Local::now().timestamp());
            self.listings = self.channels.iter().filter(|c| !c.now.is_empty()).count();
            self.browser.guide_changed();
            self.guide_tick = Instant::now();
        }
        if self.refresh_minutes > 0
            && self.source.configured()
            && !self.loading
            && Instant::now() >= self.next_sync
        {
            self.sources()
        }
        if self.last.elapsed().as_secs() > 90 && !self.busy && !self.selection.dirty {
            self.logos.retain(|_, b| b.is_some());
            self.logo_use.retain(|k, _| self.logos.contains_key(k));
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
        if let Some(last) = self.logo_use.get_mut(&(url.clone(), pixels)) {
            *last = self.frame_no;
        }
        if let Some(Some((texture, dark, _))) = self.logos.get(&(url.clone(), pixels)) {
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
        if let Some(last) = self.logo_use.get_mut(&key) {
            *last = self.frame_no;
        }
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
        teams::owner(&self.fav, &key(g.l, &g.a)).is_some()
            || teams::owner(&self.fav, &key(g.l, &g.b)).is_some()
    }
    fn matches(&self, g: &Game) -> Vec<usize> {
        if g.id.starts_with("guide/") {
            return self
                .fights
                .iter()
                .find(|f| f.game.id == g.id)
                .map(|f| f.channels.clone())
                .unwrap_or_default();
        }

        let rank = match_rank(g);
        let mut hits: Vec<_> = self
            .channels
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let q = if self.pins.get(&g.id) == Some(&c.name) {
                    200
                } else {
                    rank(c, self.stations.get(i))
                };
                (q > 0).then_some((q, i))
            })
            .collect();
        hits.sort_by_key(|x| -x.0);
        hits.into_iter().map(|x| x.1).collect()
    }
    fn poster(&mut self, ui: &mut Ui, g: &Game, w: f32, grouped: bool) {
        let (r, hit) = ui.allocate_exact_size(vec2(w, 144.), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let over = hit.hovered() && !ui.input(|i| i.pointer.is_decidedly_dragging());
        let hover = ui.ctx().animate_bool_with_time(hit.id, over, 0.22);
        let spring = if over {
            poster::hover_lift(hover)
        } else {
            hover
        };
        let press = ui.ctx().animate_bool_with_time(
            hit.id.with("press"),
            hit.is_pointer_button_down_on(),
            0.09,
        );
        let lift = spring * (1. - press);
        let r = r
            .expand2(r.size() * (0.012 * spring - 0.012 * press))
            .translate(vec2(0., -1.56 * lift));
        ui.painter().add(
            epaint::Shadow {
                offset: [0, 1 + (2. * lift) as i8],
                blur: 5 + (6. * lift) as u8,
                spread: 0,
                color: Color32::from_black_alpha(25 + (44. * lift) as u8),
            }
            .as_shape(r, 16),
        );
        ambient::frost(ui, r, lift);
        let p = ui.painter_at(r);
        let accent = self.accent();
        let muted = Color32::from_gray(191);
        let live = g.state == 1;
        let fav = self.favorite(g);
        let minutes = (g.start.timestamp() - Local::now().timestamp() + 59) / 60;
        let soon = g.state == 0 && (1..=60).contains(&minutes);
        let now = ui.input(|i| i.time);
        let visible_score = live
            && !self.hide
            && !g.id.starts_with("guide/")
            && !g.a.score.is_empty()
            && !g.b.score.is_empty();
        let changes = poster::changes(ui, g, visible_score, now);
        let opacity = if g.state == 2 {
            154
        } else if live {
            84
        } else {
            105
        };
        p.rect_filled(
            r,
            16,
            Color32::from_rgba_unmultiplied(9, 12, 20, self.ambient.opacity(opacity)),
        );
        let pixels = physical_size(poster::CREST, ui.ctx().pixels_per_point());
        if live && !g.id.starts_with("guide/") {
            for (i, t) in [&g.a, &g.b].into_iter().enumerate() {
                let tint = style::rgb(hero::balanced_tint(
                    self.crest_color(ui, t, pixels, 0x67778d),
                ));
                let at = r.center() + vec2(if i == 0 { -0.31 * w } else { 0.31 * w }, 0.);
                poster::light(
                    &p,
                    at,
                    vec2(w * 0.185, 69.),
                    tint.gamma_multiply(0.35 + 0.07 * hover + 0.34 * changes[i].pulse(now)),
                );
            }
        } else if soon {
            poster::light(
                &p,
                r.right_top() + vec2(-54., 28.),
                vec2(52., 27.),
                accent.gamma_multiply(0.13),
            );
        }
        if hover > 0. {
            if let Some(pt) = ui.input(|i| i.pointer.hover_pos()) {
                let at = r.center() + (r.clamp(pt) - r.center()) * 0.36;
                poster::light(
                    &p,
                    at,
                    vec2(w * 0.31, 44.),
                    Color32::from_white_alpha((16. * hover) as u8),
                );
            }
        }
        p.rect_stroke(
            r,
            16,
            Stroke::new(
                1_f32,
                if fav {
                    accent.gamma_multiply(0.6)
                } else {
                    Color32::from_white_alpha(3 + (hover * 14.) as u8)
                },
            ),
            StrokeKind::Inside,
        );
        let x = r.center().x;
        let y = r.top();
        let text = |pos: Pos2, align: Align2, s: &str, size: f32, width: f32, color: Color32| {
            let font = FontId::new(
                size,
                FontFamily::Name(if size >= 17. { "Score" } else { "Medium" }.into()),
            );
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
        let mut left = r.left() + 13.;
        if fav {
            p.text(
                pos2(left, y + 18.),
                Align2::LEFT_CENTER,
                "★",
                FontId::proportional(14.),
                accent,
            );
            left += 18.;
        }
        if !grouped {
            if let Some(url) = self.leagues.get(&g.l).cloned() {
                self.artwork(
                    ui,
                    &url,
                    Rect::from_center_size(pos2(left + 9., y + 18.), Vec2::splat(18.)),
                );
                left += 24.;
            }
        }
        let tag = match g.state {
            1 => "LIVE".to_owned(),
            2 => "Final".to_owned(),
            _ if soon => format!("In {minutes} min"),
            _ if g.day() == today() => String::new(),
            _ => g.start.format("%a %d %b").to_string(),
        };
        if !grouped {
            text(
                pos2(left, y + 18.),
                Align2::LEFT_CENTER,
                LEAGUES[g.l].0,
                12.,
                r.right() - left - 92.,
                muted,
            );
        }
        if live {
            p.circle_filled(pos2(r.right() - 46., y + 18.), 3., style::rgb(0xff5353));
        }
        text(
            pos2(r.right() - 12., y + 18.),
            Align2::RIGHT_CENTER,
            &tag,
            12.,
            80.,
            if live {
                Color32::from_rgb(255, 100, 100)
            } else if soon {
                accent
            } else {
                muted
            },
        );
        if g.id.starts_with("guide/") {
            text(
                pos2(x, y + 60.),
                Align2::CENTER_CENTER,
                &g.a.name,
                16.,
                w - 24.,
                Color32::WHITE,
            );
            text(
                pos2(x, y + 100.),
                Align2::CENTER_CENTER,
                &format!("TV guide · {}", g.start.format("%H:%M")),
                13.,
                w - 24.,
                accent,
            );
        } else {
            for (i, (t, dir)) in [(&g.a, -1.), (&g.b, 1.)].into_iter().enumerate() {
                let cx = x + dir * w * 0.325;
                let center = pos2(cx, y + 71.);
                if !matches!(self.logos.get(&(t.logo.clone(), pixels)), Some(Some(_))) {
                    let initials: String = t
                        .name
                        .split_whitespace()
                        .filter_map(|word| word.chars().next())
                        .take(2)
                        .collect();
                    p.circle_filled(center, 22., Color32::from_white_alpha(5));
                    text(center, Align2::CENTER_CENTER, &initials, 15., 40., muted);
                }
                // Scale the existing texture so score motion never creates extra cache keys.
                let pulse = changes[i].pulse(now);
                if pulse > 0. {
                    if let Some(Some((tex, dark, _))) = self.logos.get(&(t.logo.clone(), pixels)) {
                        let scale = 1. + 0.09 * pulse;
                        if *dark {
                            p.circle_filled(
                                center,
                                poster::CREST * 0.535 * scale,
                                Color32::from_gray(237),
                            );
                        }
                        p.image(
                            tex.id(),
                            Rect::from_center_size(
                                center,
                                tex.size_vec2() * scale / ui.ctx().pixels_per_point(),
                            ),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                } else {
                    self.logo(ui, t, center, poster::CREST);
                }
                let name = if t.code.is_empty() { &t.name } else { &t.code };
                text(
                    pos2(cx, y + 118.),
                    Align2::CENTER_CENTER,
                    name,
                    13.,
                    w * 0.34,
                    Color32::WHITE,
                );
            }
            let score = g.score(self.hide);
            let score_width = w * 0.65 - 62.;
            if visible_score
                && [&g.a.score, &g.b.score]
                    .iter()
                    .all(|v| v.len() <= 3 && v.bytes().all(|b| b.is_ascii_digit()))
            {
                let digits = g.a.score.len().max(g.b.score.len()) as f32;
                let font = (score_width / (digits * 1.28 + 1.)).min(29.);
                let lane = font * 0.64 * digits;
                let center = pos2(x, y + 62.);
                text(center, Align2::CENTER_CENTER, "–", font * 0.8, font, muted);
                for (i, change) in changes.iter().enumerate() {
                    let offset = (lane + font * 0.87) * 0.5;
                    change.roll(
                        &p,
                        center + vec2(if i == 0 { -offset } else { offset }, 0.),
                        lane + 2.,
                        font,
                        accent,
                        now,
                    );
                }
            } else {
                let size =
                    (score_width * 1.54 / score.chars().count().max(1) as f32).clamp(10., 26.);
                text(
                    pos2(x, y + if live && !self.hide { 63. } else { 71. }),
                    Align2::CENTER_CENTER,
                    &score,
                    size,
                    score_width,
                    if g.state == 2 { muted } else { Color32::WHITE },
                );
            }
            if live && !self.hide {
                text(
                    pos2(x, y + 90.),
                    Align2::CENTER_CENTER,
                    &g.status,
                    12.,
                    w * 0.65 - 58.,
                    muted,
                );
            }
        }
        if sportshub::is_live(g.state) && hit.clicked() {
            self.watch_game(g);
        }
        hit.on_hover_cursor(if live {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        })
        .on_hover_text(g.title());
    }
    fn watch_game(&mut self, g: &Game) {
        let hits = self.matches(g);
        if let Some(&i) = hits.first() {
            self.play(i, &hits);
            self.set_match(g);
        } else if self.source.configured() {
            self.hero.missing = Some(Instant::now());
        } else {
            self.section = Section::Iptv;
            self.page = Page::Settings;
        }
    }
    fn shelf(&mut self, ui: &mut Ui, name: &str, league: Option<usize>, row: Vec<&Game>) {
        if row.is_empty() {
            return;
        }
        ui.add_space(3.);
        let w = (ui.available_width() - 10.).clamp(210., self.ambient.width());
        let overflow = row.len() as f32 * (w + 12.) > ui.available_width();
        let visible = ui.rect_contains_pointer(Rect::from_min_size(
            ui.cursor().min,
            vec2(ui.available_width(), 188.),
        ));
        let mut step = 0.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            if let Some(l) = league {
                if let Some(url) = self.leagues.get(&l).cloned() {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(23.), Sense::hover());
                    if ui.is_rect_visible(r) {
                        self.artwork(ui, &url, r);
                    }
                }
            } else {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
                let p = ui.painter();
                if name == "Live now" {
                    p.circle_filled(
                        r.center(),
                        8.,
                        Color32::from_rgba_unmultiplied(255, 70, 70, 35),
                    );
                    p.circle_filled(r.center(), 4., style::rgb(0xff5050));
                } else if name == "My teams" {
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "★",
                        FontId::proportional(16.),
                        self.accent(),
                    );
                } else {
                    p.circle_stroke(r.center(), 7., Stroke::new(1.4_f32, self.accent()));
                    p.add(Shape::line(
                        vec![
                            r.center() - vec2(0., 4.),
                            r.center(),
                            r.center() + vec2(3., 1.),
                        ],
                        Stroke::new(1.4_f32, self.accent()),
                    ));
                }
            }
            ui.add(Label::new(RichText::new(name).size(19.).strong()).truncate());
            let (badge, _) = ui.allocate_exact_size(vec2(32., 20.), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(badge, 10, self.accent().gamma_multiply(0.11));
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                row.len(),
                FontId::proportional(12.),
                Color32::from_gray(205),
            );
            ui.set_min_height(32.);
            ui.spacing_mut().item_spacing.x = 6.;
            let room = ui.available_width();
            if room > 72. {
                let (line, _) = ui.allocate_exact_size(vec2(room - 72., 1.), Sense::hover());
                p.hline(
                    line.x_range(),
                    line.center().y,
                    Stroke::new(1_f32, self.ink().gamma_multiply(0.09)),
                );
                if overflow && visible {
                    for (label, dir) in [("‹", 1.), ("›", -1.)] {
                        if ui
                            .add_sized([26., 26.], Button::new(label).small())
                            .clicked()
                        {
                            step = dir
                                * (w + 12.)
                                * ((ui.ctx().screen_rect().width() - 48.) / (w + 12.))
                                    .floor()
                                    .max(1.);
                        }
                    }
                }
            }
        });
        let settle = ui.id().with(("settle", self.date, name, league));
        if let Some(delta) = ui.ctx().data_mut(|d| d.remove_temp::<f32>(settle)) {
            if step == 0. && !ui.input(|i| i.pointer.any_down()) {
                step = delta;
            }
        }
        let shelf = ScrollArea::horizontal()
            .id_salt((
                "posters",
                self.page as usize,
                self.date,
                name,
                league,
                &self.selection.order,
                self.teams.filter_for(self.page),
            ))
            .max_height(158.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if step != 0. {
                    ui.scroll_with_delta(vec2(step, 0.));
                }
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.add_space(5.);
                    ui.spacing_mut().item_spacing.x = 12.;
                    for g in row {
                        self.poster(ui, g, w, league.is_some());
                    }
                });
                ui.add_space(6.);
            });
        let viewport = shelf.inner_rect;
        let remaining = shelf.content_size.x - viewport.width() - shelf.state.offset.x;
        // After native kinetic scrolling stops, settle on a whole card unless at either boundary.
        let moving = shelf.state.velocity().x.abs() > 0.;
        let stopped = ui.ctx().data_mut(|d| {
            let last = d.get_temp_mut_or_default::<bool>(settle.with("velocity"));
            std::mem::replace(last, moving) && !moving
        });
        if stopped
            && remaining > 1.
            && shelf.state.offset.x > 1.
            && !ui.input(|i| i.pointer.any_down())
        {
            let stride = w + 12.;
            let delta = shelf.state.offset.x - (shelf.state.offset.x / stride).round() * stride;
            if delta.abs() > 1. {
                ui.ctx().data_mut(|d| d.insert_temp(settle, delta));
                ui.ctx().request_repaint();
            }
        }
        for (x, dir, hidden) in [
            (viewport.left(), 1., shelf.state.offset.x),
            (viewport.right(), -1., remaining),
        ] {
            if hidden > 1. {
                let mut mesh = Mesh::default();
                for (d, a) in [(0., 213), (0.45, 92), (1., 0)] {
                    for y in [viewport.top(), viewport.bottom()] {
                        let point = pos2(x + dir * d * hidden.min(37.), y);
                        let c = ambient::sample(ui, point).unwrap_or(self.base());
                        mesh.colored_vertex(
                            point,
                            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a),
                        );
                    }
                }
                for j in [0, 2] {
                    mesh.add_triangle(j, j + 1, j + 2);
                    mesh.add_triangle(j + 2, j + 1, j + 3);
                }
                ui.painter().add(mesh);
            }
        }
    }
    fn home(&mut self, ui: &mut Ui) {
        style::form_spacing(ui);
        if ui.ctx().screen_rect().width() < 900. {
            self.filters(ui);
        }
        if self
            .hero
            .missing
            .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
        {
            ui.weak("No matching stream found. Check your playlist and guide in Settings.");
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        if self
            .live
            .startup_error
            .is_some_and(|t| t.elapsed() < Duration::from_secs(8))
        {
            ui.label("Video player could not start. Check that libmpv-2.dll is installed beside SportsHub.");
        }
        if self.selection.enabled.is_empty() {
            ui.label("No sports selected.");
            if ui.button("Choose sports and leagues").clicked() {
                self.page = Page::Settings;
                self.section = Section::Sports;
            }
            return;
        }
        let date = self.date;
        let now = today();
        let mut games: Vec<_> = self
            .games
            .iter()
            .filter(|g| {
                self.selection.enabled.contains(&g.l)
                    && (g.day() == date || (date == now && g.state == 1))
            })
            .cloned()
            .collect();
        let timestamp = Local::now().timestamp();
        for event in &self.fights {
            if !self.selection.enabled.contains(&event.game.l) || timestamp >= event.end {
                continue;
            }
            let live = timestamp >= event.game.start.timestamp();
            if event.game.day() != date && !(date == now && live) {
                continue;
            }
            let mut game = event.game.clone();
            game.state = i32::from(live);
            games.push(game);
        }
        self.selection.order_matches(&mut games);
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--hero-test") {
            for (n, g) in games
                .iter_mut()
                .filter(|g| {
                    !g.a.logo.is_empty() && cache(&g.a.logo).exists() && cache(&g.b.logo).exists()
                })
                .take(3)
                .enumerate()
            {
                g.state = 1;
                g.a.score = (14 + n * 3).to_string();
                g.b.score = "10".into();
                g.status = "2nd • 04:32".into();
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--later-test") {
            games.retain(|g| g.state == 0);
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--final-test") {
            games.retain(|g| g.state == 2);
        }
        let feed = ScrollArea::vertical()
            .id_salt(("feed", date, &self.selection.order))
            .auto_shrink(false);
        #[cfg(debug_assertions)]
        let feed = if let Some(offset) =
            std::env::args().find_map(|arg| arg.strip_prefix("--feed-offset=")?.parse::<f32>().ok())
        {
            feed.vertical_scroll_offset(offset)
        } else {
            feed
        };
        // Continue a vertical flick that started over the carousel. Manual input takes priority.
        let coast = Id::new("banner-coast");
        if let Some((start, v)) = ui.data_mut(|d| d.remove_temp::<(f64, f32)>(coast)) {
            let (time, dt, interrupted) = ui.input(|i| {
                (
                    i.time,
                    i.stable_dt.min(0.05),
                    i.pointer.any_down() || i.raw_scroll_delta != Vec2::ZERO || !i.focused,
                )
            });
            let elapsed = (time - start) as f32;
            if !interrupted && date == now && elapsed < 0.8 && v.abs() > 24. {
                let next = v * (-7.5 * dt).exp();
                ui.ctx()
                    .input_mut(|i| i.smooth_scroll_delta.y += (v - next) / 7.5);
                ui.data_mut(|d| d.insert_temp(coast, (start, next)));
                ui.ctx().request_repaint();
            }
        }
        feed.show(ui, |ui| {
            let mut dx = 0.;
            if let Some((start, dir)) = ui
                .ctx()
                .data(|d| d.get_temp::<(f64, f32)>(Id::new("date-motion")))
            {
                let left = 1. - ((ui.input(|i| i.time) - start) / 0.23).clamp(0., 1.) as f32;
                if left > 0. {
                    ui.multiply_opacity(1. - left * 0.65);
                    dx = 24. * left * left * dir;
                    ui.ctx().request_repaint();
                }
            }
            ui.with_visual_transform(emath::TSTransform::from_translation(vec2(dx, 0.)), |ui| {
                if games.is_empty() && self.busy {
                    let t = ui.input(|i| i.time) as f32;
                    let width = ui.available_width();
                    let count = ((width + 12.) / 250.).floor().max(1.) as usize;
                    let card = ((width + 12.) / count as f32 - 12.).min(278.);
                    for row in 0..3 {
                        let (title, _) = ui.allocate_exact_size(vec2(124., 19.), Sense::hover());
                        ui.painter()
                            .rect_filled(title, 9, Color32::from_white_alpha(14));
                        let (line, _) = ui.allocate_exact_size(vec2(width, 144.), Sense::hover());
                        for n in 0..count {
                            let r = Rect::from_min_size(
                                line.min + vec2(n as f32 * (card + 12.), 0.),
                                vec2(card, 144.),
                            );
                            let p = ui.painter();
                            p.rect_filled(r, 16, Color32::from_black_alpha(45));
                            let wash = Color32::from_white_alpha(
                                (20. + 7. * (t * 3. - n as f32 * 0.55 - row as f32).sin()) as u8,
                            );
                            for side in [-1., 1.] {
                                let c = r.center() + vec2(side * card * 0.32, 0.);
                                p.circle_filled(c, 23., wash);
                                p.rect_filled(
                                    Rect::from_center_size(c + vec2(0., 42.), vec2(34., 9.)),
                                    5,
                                    wash,
                                );
                            }
                            p.rect_filled(
                                Rect::from_center_size(r.center(), vec2(62., 19.)),
                                9,
                                wash,
                            );
                        }
                        ui.add_space(16.);
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(50));
                }
                self.featured_colors = None;
                if date == now {
                    self.match_banner(ui, &games);
                }
                if games.is_empty() && !self.busy {
                    ui.vertical_centered(|ui| {
                        ui.add_space(42.);
                        if self.status.contains("unavailable") {
                            ui.heading("Schedule unavailable");
                            if ui.button("Try again").clicked() {
                                self.refresh();
                            }
                        } else {
                            ui.heading("No matches for this date");
                            if date != now && ui.button("Back to today").clicked() {
                                self.date = now;
                                self.refresh();
                            }
                            if ui.button("Choose sports and leagues").clicked() {
                                self.page = Page::Settings;
                                self.section = Section::Sports;
                            }
                        }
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
                for (l, row) in self.selection.league_rows(&games) {
                    self.shelf(ui, LEAGUES[l].0, Some(l), row);
                }
                ui.add_space(12.);
            });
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
                                    teams::owner(&self.fav, &k).is_some(),
                                    if teams::owner(&self.fav, &k).is_some() {
                                        "★"
                                    } else {
                                        "☆"
                                    },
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
}

#[cfg(windows)]
fn update_window(ctx: &Context, frame: &eframe::Frame, app: &mut App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromRect(rect: *const [i32; 4], flags: u32) -> isize;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            flags: u32,
        ) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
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
    if app.tray_active
        && ctx.data_mut(|d| {
            let id = Id::new("tray-mark");
            let changed = d.get_temp::<usize>(id) != Some(app.mark);
            d.insert_temp(id, app.mark);
            changed
        })
    {
        app.tray_active = tray::update(hwnd, false);
    }
    if app.tray_active != app.tray_enabled {
        app.tray_active = tray::update(hwnd, app.tray_enabled);
        if !app.tray_active {
            app.tray_enabled = false;
        }
    }
    let diameter = ctx.input(|i| {
        let v = i.viewport();
        if v.maximized == Some(true) || v.fullscreen == Some(true) {
            0
        } else {
            (10. * v.native_pixels_per_point.unwrap_or(1.)).round() as i32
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
        if diameter > 0
            && IsIconic(hwnd) == 0
            && IsZoomed(hwnd) == 0
            && !app.live.fullscreen
            && w > 0
            && h > 0
        {
            if app.restore_position {
                app.restore_position = false;
                if let Some([x, y]) = app.position {
                    // Keep a draggable part of the header on a connected display.
                    let header = [
                        x.saturating_add(70),
                        y.saturating_add(6),
                        x.saturating_add(w - 65),
                        y.saturating_add(32),
                    ];
                    if MonitorFromRect(&header, 0) != 0 {
                        SetWindowPos(hwnd, 0, x, y, 0, 0, 0x0001 | 0x0004 | 0x0010);
                        GetWindowRect(hwnd, &mut rect);
                    }
                }
            }
            app.position = Some([rect[0], rect[1]]);
        }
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
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if !std::env::args().any(|a| a == "--back-test") || self.start.elapsed().as_secs() < 2 {
            return;
        }
        let id = Id::new("back-test-step");
        let step = ctx.data(|d| d.get_temp::<u8>(id)).unwrap_or(0);
        if step <= 2 {
            let pos = pos2(45., 38.);
            input.events.push(Event::PointerMoved(pos));
            if step > 0 {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: step == 1,
                    modifiers: Modifiers::NONE,
                });
            }
            ctx.data_mut(|d| d.insert_temp(id, step + 1));
            ctx.request_repaint();
        } else if step == 3 && self.start.elapsed().as_secs() >= 4 {
            let idle = self.player.as_ref().and_then(|p| p.flag("idle-active"));
            let _ = fs::write(
                "back-check.txt",
                format!(
                    "stopped={} idle={idle:?} pip={}",
                    self.playing.is_empty(),
                    self.live.in_pip()
                ),
            );
            ctx.data_mut(|d| d.insert_temp(id, 4_u8));
        }
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        update_window(ctx, frame, self);
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--cinema-test") {
            self.live.hud = None;
        }
        let logical = ctx.screen_rect().size() * ctx.zoom_factor();
        if ctx.input(|i| {
            let v = i.viewport();
            v.maximized != Some(true) && v.minimized != Some(true) && v.fullscreen != Some(true)
        }) && logical.x >= 319.5
            && logical.y >= 259.5
        {
            self.window_size = Some([logical.x.round(), logical.y.round()]);
        }
        let zoom = (logical.x / 400.)
            .min(logical.y / 420.)
            .clamp(0.73, self.ambient.scale());
        if (ctx.zoom_factor() - zoom).abs() > 0.015 {
            ctx.set_zoom_factor(zoom);
        }
        self.configure(ctx);
        if self.playing.is_empty() || self.live.in_pip() {
            style::resize(ctx);
        } else {
            self.live.fullscreen =
                ctx.input(|i| i.viewport().fullscreen.unwrap_or(self.live.fullscreen));
            style::video_resize(ctx);
        }
        self.poll(ctx);
        #[cfg(debug_assertions)]
        if self.playing.is_empty() && std::env::args().any(|a| a == "--intro-test") {
            if let Some(g) = self
                .games
                .iter()
                .find(|g| {
                    !g.a.logo.is_empty() && cache(&g.a.logo).exists() && cache(&g.b.logo).exists()
                })
                .cloned()
            {
                self.playing = "Preview".into();
                self.set_match(&g);
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--preferences-test") {
            self.page = Page::Settings
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--watch-test") {
            self.page = Page::Watch
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--team-test") && self.profile.is_none() {
            if let Some(g) = self.games.iter().find(|g| g.l == 0).cloned() {
                self.team_profile(g.l, g.a);
            }
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--snapshot")
            && self.start.elapsed().as_secs()
                > if std::env::args().any(|a| a == "--rotation-test") {
                    9
                } else {
                    5
                }
        {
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
        let cinema = !self.playing.is_empty() && !self.live.in_pip();
        if self
            .launch
            .show(ctx, self.mark, self.ambient.duration(1.), cinema)
        {
            return;
        }
        if cinema
            || self.page == Page::Settings
            || (self.page == Page::Watch && self.date != today())
        {
            self.hero.suspend(ctx.input(|i| i.time));
            self.hero.collapse = 0.;
        }
        if cinema {
            ctx.layer_painter(LayerId::background()).rect_filled(
                ctx.screen_rect(),
                0,
                Color32::BLACK,
            );
        } else {
            self.ambient.paint(
                ctx,
                self.base(),
                &mut self.phase,
                if self.page != Page::Settings {
                    self.featured_colors
                } else {
                    None
                },
            );
        }
        if !cinema {
            self.window_strip(ctx);
            if self.key_editor.is_none()
                && ctx
                    .input(|i| i.viewport().fullscreen == Some(true) && i.key_pressed(Key::Escape))
                && !ctx.memory(|m| m.any_popup_open())
            {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            }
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
                if !self.playing.is_empty() && !self.live.in_pip() {
                    self.video(ui);
                    self.overlay(ui);
                    return;
                }
                let page = self.page as usize as f32;
                let slide = ctx.animate_value_with_time(
                    Id::new("body-transition"),
                    page,
                    self.ambient.duration(0.2),
                );
                let fade = (1. - (page - slide).abs()).max(0.);
                ui.multiply_opacity(0.55 + 0.45 * fade);
                match self.page {
                    Page::Watch => self.home(ui),
                    Page::Teams => self.my_teams(ui),
                    Page::Settings => self.settings(ui),
                }
            });
        if !cinema && self.profile.is_none() && (self.show_channels || self.show_table) {
            let standings = self.show_table;
            let mut close = false;
            let modal = Modal::new(Id::new("match-tools"))
                .frame(
                    Frame::new()
                        .fill(self.paper())
                        .corner_radius(18)
                        .inner_margin(16)
                        .stroke(Stroke::new(1_f32, Color32::from_gray(60))),
                )
                .show(ctx, |ui| {
                    style::form_spacing(ui);
                    ui.set_width((ctx.screen_rect().width() - 64.).min(840.));
                    ui.set_max_height((ctx.screen_rect().height() - 72.).clamp(170., 740.));
                    if standings {
                        ui.horizontal(|ui| {
                            ui.strong(LEAGUES[self.league].0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                close = ui.button("Close").clicked()
                            });
                        });
                        self.tables(ui);
                    } else {
                        let (dismiss, play) = self.browser.show(ui, &self.channels, self.accent());
                        close = dismiss;
                        if let Some(i) = play {
                            self.play(i, &[]);
                        }
                    }
                });
            if close || modal.should_close() || !self.playing.is_empty() && !self.live.in_pip() {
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
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if !self.diagnostics {
            self.remember_volume();
            if let Some(size) = self.window_size {
                let _ = storage::atomic(
                    &dir().join("window.json"),
                    json!({"size":size,"position":self.position})
                        .to_string()
                        .as_bytes(),
                );
            }
        }
    }
}
fn restored_size(value: Value) -> [f32; 2] {
    let value = value.get("size").cloned().unwrap_or(value);
    serde_json::from_value::<[f32; 2]>(value)
        .ok()
        .filter(|[w, h]| (320.0..=32768.).contains(w) && (260.0..=32768.).contains(h))
        .unwrap_or([1250., 790.])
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
                        restored_size(read_json(dir().join("window.json")))
                    },
                )
                .with_icon(style::shared_icon(style::mark_index(
                    &storage::preferences(&dir()),
                )))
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
    fn remembers_valid_window_sizes() {
        assert_eq!(restored_size(json!([827., 524.])), [827., 524.]);
        assert_eq!(
            restored_size(json!({"size":[800,500],"position":[-900,40]})),
            [800., 500.]
        );
        for invalid in [
            Value::Null,
            json!([0, 0]),
            json!([220, 350]),
            json!("invalid"),
        ] {
            assert_eq!(restored_size(invalid), [1250., 790.]);
        }
    }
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
