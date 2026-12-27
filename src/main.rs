#![windows_subsystem = "windows"]
mod provider;
use provider::Source;
mod data;
mod player;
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
    Scores(u64, Vec<Game>),
    Done(u64, usize),
    Table(usize, Value),
    Stats(String, Value),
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
struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    games: Vec<Game>,
    stats: Value,
    show_stats: bool,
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
    logos: HashMap<String, Vec<u8>>,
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
    playing: String,
    paused: bool,
    status: String,
    busy: bool,
    seq: u64,
    start: Instant,
    last: Instant,
    loading: bool,
    reminders: HashMap<String, (i64, String)>,
    notice: String,
}
impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        let mut v = Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = Color32::from_rgb(16, 29, 41);
        v.override_text_color = Some(Color32::WHITE);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(28, 44, 57);
        v.selection.bg_fill = Color32::from_rgb(30, 99, 91);
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(13., 8.);
            s.spacing.item_spacing = vec2(9., 9.);
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(15.));
        });
        let _ = fs::create_dir_all(dir());
        let p = read_json(dir().join("preferences.json"));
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
            tx,
            rx,
            games: vec![],
            stats: Value::Null,
            show_stats: false,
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
            playing: String::new(),
            paused: false,
            status: String::new(),
            busy: false,
            seq: 0,
            start: Instant::now(),
            last: Instant::now(),
            loading: false,
            reminders: serde_json::from_value(p["reminders"].clone()).unwrap_or_default(),
            notice: String::new(),
        };
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--settings") {
            app.page = Page::Settings;
        }
        app.refresh();
        app.sources();
        app
    }
    fn save_config(&mut self) {
        let mut v =
            json!({"hide":self.hide,"teams":self.fav,"pins":self.pins,"reminders":self.reminders});
        if !dir().join("sources.bin").exists() && self.source.configured() {
            let old = read_json(dir().join("preferences.json"));
            if old["playlist"].is_string() {
                v["playlist"] = old["playlist"].clone();
                v["xml"] = old["xml"].clone();
            }
        }
        if fs::write(dir().join("preferences.json"), v.to_string()).is_err() {
            self.notice = "Unable to write portable profile".into()
        }
    }
    fn refresh(&mut self) {
        self.seq += 1;
        let n = self.seq;
        self.busy = true;
        self.last = Instant::now();
        let mut jobs = vec![];
        for d in 0..3 {
            for l in 0..LEAGUES.len() {
                if self.filter.is_none_or(|f| f == l) {
                    jobs.push((l, board(l, self.date + Days::days(d))))
                }
            }
        }
        for id in &self.fav {
            if let Some(job) = schedule(id) {
                jobs.push(job)
            }
        }
        for (l, url) in &jobs {
            let v = read_json(cache(url));
            if !v.is_null() {
                self.merge(parse(&v, *l));
            }
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut bad = 0;
            for chunk in jobs.chunks(6) {
                let tasks: Vec<_> = chunk
                    .iter()
                    .cloned()
                    .map(|(l, url)| {
                        let tx = tx.clone();
                        thread::spawn(move || {
                            let Some(v) = data::json(&url) else {
                                return false;
                            };
                            if !v["events"].is_array() {
                                return false;
                            }
                            let _ = fs::write(cache(&url), v.to_string());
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
        self.games.sort_by_key(|g| g.start)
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
            let _ = tx.send(Msg::Channels(source, c, s));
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
                let _ = fs::write(cache(&url), v.to_string());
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
        if !self.playing.is_empty() && self.started.elapsed().as_secs() > 1 {
            if let Some(p) = &self.player {
                self.paused = p.flag("pause").unwrap_or(false);
                if p.flag("idle-active").unwrap_or(true) {
                    self.playing.clear();
                    self.notice = "Playback ended or the stream is unavailable".into();
                    self.player = None;
                }
            }
        }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Stats(id, v) => {
                    if self.dialog.as_ref().is_some_and(|(g, _)| g.id == id) {
                        self.stats = v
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
                Msg::Channels(source, c, mut s) => {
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
                    self.logos.insert(url, b);
                }
                _ => {}
            }
        }
        if self.last.elapsed().as_secs() > 90 && !self.busy {
            self.refresh()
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
        let url = &t.logo;
        if !url.starts_with("https://") {
            return;
        }
        if let Some(b) = self.logos.get(url) {
            if !b.is_empty() {
                Image::from_bytes(format!("bytes://{}.png", url), b.clone())
                    .paint_at(ui, Rect::from_center_size(pos, Vec2::splat(size)));
                return;
            }
        } else if self.waiting.len() < 8 && self.waiting.insert(url.clone()) {
            let tx = self.tx.clone();
            let url = url.clone();
            thread::spawn(move || {
                let path = cache(&url);
                let b = fs::read(&path)
                    .ok()
                    .or_else(|| fetch(&url, 2_000_000))
                    .unwrap_or_default();
                if !b.is_empty() && !path.exists() {
                    let _ = fs::write(path, &b);
                }
                let _ = tx.send(Msg::Logo(url, b));
            });
        }
        ui.painter()
            .circle_filled(pos, size * 0.4, Color32::from_white_alpha(22));
    }
    fn favorite(&self, g: &Game) -> bool {
        self.fav.contains(&key(g.l, &g.a)) || self.fav.contains(&key(g.l, &g.b))
    }
    fn play(&mut self, i: usize) {
        if self.player.is_none() {
            self.player = player::Player::new()
        }
        let c = &self.channels[i];
        if self
            .player
            .as_ref()
            .is_some_and(|p| p.send(&["loadfile", &c.url, "replace"]))
        {
            self.started = Instant::now();
            self.player.as_ref().unwrap().send(&["set", "pause", "no"]);
            self.playing = c.name.clone();
            self.paused = false;
            self.dialog = None
        } else {
            self.notice = "Player could not open this stream".into()
        }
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
            self.play(hits[0]);
            return;
        }
        self.stats = Value::Null;
        self.show_stats = false;
        self.dialog = Some((g.clone(), menu || g.action(false) != 0));
    }

    fn poster(&mut self, ui: &mut Ui, g: &Game, w: f32, h: f32, detail: bool) {
        let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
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
        let boxr = rect.shrink(if big || detail { 0. } else { 4. });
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
                    .tint(Color32::from_white_alpha(3));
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
    fn home(&mut self, ui: &mut Ui) {
        ScrollArea::horizontal().id_salt("leagues").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.filter.is_none(), "All leagues")
                    .clicked()
                {
                    self.filter = None;
                    self.refresh()
                }
                for (l, (name, _)) in LEAGUES.iter().enumerate() {
                    if ui.selectable_label(self.filter == Some(l), *name).clicked() {
                        self.filter = Some(l);
                        self.refresh()
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button("‹").clicked() {
                self.date -= Days::days(1);
                self.refresh()
            }
            ui.strong(self.date.format("%a, %d %b").to_string());
            if ui.button("›").clicked() {
                self.date += Days::days(1);
                self.refresh()
            }
            if ui.button("Today").clicked() {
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
            if self.busy {
                ui.spinner();
            } else {
                ui.small(&self.status);
            }
        });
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
            if self.start.elapsed().as_secs_f32() < 1.65 {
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
            if let Some(g) = featured.first() {
                ui.label(
                    RichText::new("★   MY TEAMS    /    NEXT MATCH")
                        .color(M)
                        .strong(),
                );
                let pos = ui.next_widget_position();
                self.poster(ui, g, ui.available_width(), 260., true);
                let click = ui.interact(
                    Rect::from_min_size(pos, vec2(ui.available_width(), 260.)),
                    ui.id().with("feature"),
                    Sense::click(),
                );
                if click.clicked() || click.secondary_clicked() {
                    self.open(g, click.secondary_clicked())
                }
                if ui.button("Match details").clicked() {
                    self.open(g, false)
                }
            }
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
                    ui.colored_label(M, row.len().to_string());
                });
                ScrollArea::horizontal().id_salt(k).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for g in row {
                            self.poster(ui, g, 284., 158., false)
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
        let mut follow = None;
        ScrollArea::vertical().show(ui, |ui| {
            let mut count = 0;
            for group in list(&self.table["children"]).chain(std::iter::once(&self.table)) {
                let rows = &group["standings"]["entries"];
                if !rows.is_array() {
                    continue;
                }
                ui.heading(group["name"].as_str().unwrap_or("Teams"));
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
                        ui.add_sized([210., 28.], Label::new(&t.name));
                        for s in list(&row["stats"])
                            .filter(|s| {
                                matches!(
                                    s["name"].as_str(),
                                    Some(
                                        "wins"
                                            | "losses"
                                            | "ties"
                                            | "points"
                                            | "winPercent"
                                            | "gamesPlayed"
                                            | "streak"
                                    )
                                )
                            })
                            .take(6)
                        {
                            ui.label(format!(
                                "{}  {}",
                                s["abbreviation"].as_str().unwrap_or(""),
                                s["displayValue"].as_str().unwrap_or("")
                            ));
                        }
                    });
                }
            }
            if count == 0 {
                ui.label("Standings unavailable for this league.");
            }
        });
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
                        self.play(i)
                    }
                }
            });
    }
    fn settings(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui,|ui|{
            ui.add_space(8.);
            ui.horizontal(|ui|{
                ui.heading("IPTV connection");
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    ui.hyperlink_to("© 2026 @Ramiirio","https://x.com/Ramiirio");
                });
            });
            ui.label("Choose a source for live channels and the TV guide.");
            ui.add_space(6.);
            Frame::NONE.fill(Color32::from_rgb(18,32,44)).corner_radius(20).inner_margin(22).show(ui,|ui|{
                ui.set_max_width(680.);
                ui.add_enabled_ui(!self.loading,|ui|{
                    ui.horizontal(|ui|{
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
                        if d.server.trim().starts_with("http://"){ui.colored_label(Color32::LIGHT_RED,"HTTP sends your login without encryption. Use HTTPS if available.");}
                        ui.columns(2,|cols|{
                            field(&mut cols[0],"Username",&mut d.username,"Provider username",false);
                            field(&mut cols[1],"Password",&mut d.password,"Provider password",!self.reveal);
                        });
                        ui.horizontal(|ui|{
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
                    if ui.add(Button::new(RichText::new("Connect & save").strong().color(BG)).fill(M).corner_radius(16)).clicked(){
                        self.reveal=false;self.connect(self.draft.clone());
                    }
                });
                if self.loading{ui.spinner();}
                if !self.feedback.is_empty(){ui.colored_label(M,&self.feedback);}
            });
            if self.source.configured(){
                ui.label(format!("Active source   ·   {}   ·   {} channels",if self.source.xtream{"Xtream Codes"}else{"M3U playlist"},self.channels.len()));
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--snapshot") && self.start.elapsed().as_secs() > 6 {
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
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dialog = None
        }
        TopBottomPanel::top("chrome")
            .frame(Frame::NONE.fill(BG).inner_margin(9))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("‹").on_hover_text("Back").clicked() {
                        if self.dialog.take().is_none() {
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
        if self.start.elapsed().as_millis() < 1050 {
            CentralPanel::default().show(ctx, |ui| {
                let painter = ui.painter().clone();
                let p = &painter;
                let c = ui.max_rect().center();
                let t = self.start.elapsed().as_secs_f32() * 5.;
                for i in 0..28 {
                    let a = t + i as f32 * 0.13;
                    p.circle_filled(
                        c + vec2(a.cos(), a.sin()) * 34. - vec2(0., 33.),
                        3.,
                        M.gamma_multiply(i as f32 / 28.),
                    );
                }
                p.text(
                    c + vec2(0., 42.),
                    Align2::CENTER_CENTER,
                    "SportsHub",
                    FontId::proportional(37.),
                    M,
                );
            });
            ctx.request_repaint();
            return;
        }
        TopBottomPanel::bottom("island")
            .frame(Frame::NONE.fill(BG).inner_margin(12))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if !self.playing.is_empty() {
                        if ui
                            .button(if self.paused { "Play" } else { "Pause" })
                            .clicked()
                        {
                            if let Some(p) = &self.player {
                                p.send(&["cycle", "pause"]);
                                self.paused = !self.paused
                            }
                        }
                        for (name, prop) in [("Mute", "mute"), ("Fullscreen", "fullscreen")] {
                            if ui.button(name).clicked() {
                                if let Some(p) = &self.player {
                                    p.send(&["cycle", prop]);
                                }
                            }
                        }
                        if ui.button("Stop").clicked() {
                            if let Some(p) = &self.player {
                                p.send(&["stop"]);
                            }
                            self.playing.clear()
                        }
                        ui.colored_label(M, &self.playing);
                    } else if !self.notice.is_empty() {
                        if ui.small_button("×").clicked() {
                            self.notice.clear()
                        }
                        ui.label(&self.notice);
                    } else {
                        ui.colored_label(M, "SportsHub");
                        ui.label("Live scores   /   Local time");
                    }
                });
            });
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(18))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("SportsHub").size(24.).strong().color(M));
                    ui.add_space(12.);
                    for (p, label) in [
                        (Page::Home, "Home"),
                        (Page::Teams, "My Teams"),
                        (Page::Table, "Standings"),
                        (Page::Guide, "Live TV"),
                        (Page::Settings, "Settings"),
                    ] {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(label).strong().color(if self.page == p {
                                        BG
                                    } else {
                                        Color32::WHITE
                                    }),
                                )
                                .fill(if self.page == p {
                                    M
                                } else {
                                    Color32::from_rgb(25, 39, 52)
                                })
                                .corner_radius(18),
                            )
                            .clicked()
                        {
                            self.go(p)
                        }
                    }
                });
                ui.add_space(9.);
                match self.page {
                    Page::Home | Page::Teams => self.home(ui),
                    Page::Table => self.tables(ui),
                    Page::Guide => self.channel_list(ui, None),
                    Page::Settings => self.settings(ui),
                }
            });
        if let Some((g, menu)) = self.dialog.clone() {
            let modal = Modal::new(Id::new("fixture")).show(ctx, |ui| {
                let w = (ctx.screen_rect().width() - 70.).min(755.);
                ui.set_width(w);
                ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() - 75.)
                    .show(ui, |ui| {
                        self.poster(ui, &g, w, 255., true);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Close").clicked() {
                                self.dialog = None
                            }
                            if ui.selectable_label(self.show_stats,"Game stats").clicked(){
                                self.show_stats=!self.show_stats;
                                if self.show_stats{
                                    let tx=self.tx.clone();let id=g.id.clone();let path=LEAGUES[g.l].1;
                                    thread::spawn(move||{
                                        let v=data::json(&format!("https://site.api.espn.com/apis/site/v2/sports/{path}/summary?event={id}")).unwrap_or(json!({}));
                                        let _=tx.send(Msg::Stats(id,v));
                                    });
                                }
                            }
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
                        if self.show_stats{
                            if self.hide{ui.label("Reveal scores to view statistics.");}
                            else if self.stats.is_null(){ui.spinner();}
                            else{
                                let rows=&self.stats["boxscore"]["teams"];
                                let side=|id:&str|list(rows).find(|r|r["team"]["id"]==id).map(|r|&r["statistics"]).unwrap_or(&Value::Null);
                                let left=side(&g.a.id);let right=side(&g.b.id);
                                if list(left).next().is_none(){ui.label("No team statistics available yet.");}
                                Grid::new("stats").striped(true).min_col_width(135.).show(ui,|ui|{
                                    for a in list(left).take(18){if let Some(b)=list(right).find(|b|a["name"]==b["name"]){
                                        ui.strong(a["displayValue"].as_str().unwrap_or("-"));
                                        ui.label(a["label"].as_str().or(a["name"].as_str()).unwrap_or(""));
                                        ui.strong(b["displayValue"].as_str().unwrap_or("-"));ui.end_row();
                                    }}
                                });
                            }
                        }
                        if !g.venue.is_empty() {
                            ui.colored_label(FAINT, &g.venue);
                        }
                        if menu {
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
        let p = player::Player::new().unwrap();
        let ok = p.send(&["loadfile", "http://127.0.0.1:18347/test.y4m", "replace"]);
        thread::sleep(Duration::from_millis(1600));
        let playing = p.flag("idle-active") == Some(false);
        p.send(&["set", "pause", "yes"]);
        let paused = p.flag("pause") == Some(true);
        p.send(&["stop"]);
        fs::write(
            "player-test.txt",
            format!("accepted={ok} playing={playing} pause={paused}"),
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
                .with_inner_size([1250., 790.])
                .with_min_inner_size([730., 470.])
                .with_decorations(false),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
