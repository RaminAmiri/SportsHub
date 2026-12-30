use super::*;
pub(super) const SPORTS: &[(&str, &str)] = &[
    ("Football", "soccer"),
    ("Basketball", "basketball"),
    ("American football", "football"),
    ("Ice hockey", "hockey"),
    ("Baseball", "baseball"),
    ("Tennis", "tennis"),
    ("Fighting", "mma"),
    ("Cricket", "cricket"),
    ("Volleyball", "volleyball"),
];
pub(super) fn sport_key(path: &str) -> &str {
    if path.starts_with("guide/") {
        return "mma";
    }
    path.split('/').next().unwrap_or_default()
}

// v0.25 used league indices in team keys. Shift only legacy profiles.
pub(super) fn load_teams(profile: &Value) -> HashSet<String> {
    let removed: &[usize] = &[
        231, 234, 237, 257, 267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280,
        281, 282, 283, 284, 285, 286, 287, 288, 289, 291, 292,
    ];
    list(&profile["teams"])
        .filter_map(|v| {
            let (index, team) = v.as_str()?.split_once(':')?;
            let mut index = index.parse::<usize>().ok()?;
            if profile["catalog_version"].is_null() {
                match removed.binary_search(&index) {
                    Ok(_) => return None,
                    Err(before) => index -= before,
                }
            }
            (index < LEAGUES.len()).then(|| format!("{index}:{team}"))
        })
        .collect()
}
fn sport_order(profile: &Value) -> Vec<&'static str> {
    let mut order = Vec::new();
    for key in list(&profile["sport_order"])
        .filter_map(Value::as_str)
        .chain(SPORTS.iter().map(|s| s.1))
    {
        if let Some(&(_, k)) = SPORTS.iter().find(|s| s.1 == key) {
            if !order.contains(&k) {
                order.push(k);
            }
        }
    }
    order
}
pub struct Selection {
    pub(super) order: Vec<&'static str>,
    pub enabled: HashSet<usize>,

    pub dirty: bool,
    query: String,
    pub(super) expanded: HashSet<String>,
    selected_only: bool,
    priority_list: Vec<usize>,
    art: Vec<(Rect, Rect, Option<usize>, String)>,
    columns: bool,
    active: &'static str,
    location: (&'static str, &'static str),
    regions: HashSet<&'static str>,
}
const CONTINENTS: &[&str] = &[
    "Europe",
    "Africa",
    "Asia",
    "North America",
    "South America",
    "Oceania",
    "International",
];
fn location(group: &'static str, name: &str) -> (&'static str, &'static str) {
    let regional = "Continental competitions";
    match group {
        "England" | "Scotland" | "Spain" | "Germany" | "France" | "Italy" | "Portugal"
        | "Netherlands" | "Belgium" | "Norway" | "Russia" | "Sweden" | "Austria" | "Denmark"
        | "Greece" | "Turkey" => ("Europe", group),
        "South Africa" => ("Africa", group),
        "Australia" => ("Oceania", group),
        "China" | "Japan" | "India" | "Saudi Arabia" => ("Asia", group),
        "United States" | "Mexico" | "Costa Rica" | "Guatemala" | "Honduras" | "Canada"
        | "El Salvador" => ("North America", group),
        "Argentina" | "Bolivia" | "Colombia" | "Brazil" | "Chile" | "Uruguay" | "Paraguay"
        | "Ecuador" | "Peru" | "Venezuela" => ("South America", group),
        "International" => match name {
            n if n.ends_with(" - UEFA") => ("Europe", regional),
            n if n.ends_with(" - OFC") => ("Oceania", regional),
            n if n.ends_with(" - CAF") => ("Africa", regional),
            n if n.ends_with(" - AFC") || n == "Arabian Gulf Cup" => ("Asia", regional),
            n if n.contains("Concacaf") || n == "Campeones Cup" => ("North America", regional),
            n if n.ends_with(" - CONMEBOL") || n.starts_with("CONMEBOL Pre-") => {
                ("South America", regional)
            }
            _ => ("International", "World competitions"),
        },
        _ => (group, regional),
    }
}
fn defaults() -> HashSet<usize> {
    (0..16).chain([17, 19, 21, 22]).collect()
}

fn load_order(v: &Value) -> Vec<usize> {
    let mut ids = Vec::new();
    if let Some(array) = v["league_order"].as_array() {
        for key in array.iter().take(LEAGUES.len()) {
            if let Some(id) = LEAGUES.iter().position(|l| key == l.1) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    for i in 0..LEAGUES.len() {
        if !ids.contains(&i) {
            ids.push(i);
        }
    }
    ids
}
fn flag(country: &str) -> Option<String> {
    let code = match country {
        "England" => "gb-eng",
        "Scotland" => "gb-sct",
        "Turkey" => "tr",
        _ => include_str!("regions.txt").lines().find_map(|row| {
            let mut cells = row.split('|');
            let code = cells.next()?;
            (cells.nth(1)? == country).then_some(code)
        })?,
    };
    Some(format!(
        "https://flagcdn.com/w80/{}.png",
        code.to_ascii_lowercase()
    ))
}
impl Selection {
    pub fn league_order(&self) -> Vec<&'static str> {
        self.priority_list.iter().map(|&i| LEAGUES[i].1).collect()
    }
    fn reorder(&mut self, src: usize, dst: usize) {
        if src == dst || sport_key(LEAGUES[src].1) != sport_key(LEAGUES[dst].1) {
            return;
        }
        let from = self.priority_list.iter().position(|&v| v == src).unwrap();
        let to = self.priority_list.iter().position(|&v| v == dst).unwrap();
        self.priority_list.remove(from);
        self.priority_list.insert(to, src);
    }

    fn priority(&self, league: usize) -> usize {
        let key = sport_key(LEAGUES[league].1);
        self.order
            .iter()
            .position(|&s| s == key)
            .unwrap_or(self.order.len())
    }

    pub(super) fn order_matches(&self, games: &mut [Game]) {
        games.sort_by_cached_key(|g| (self.priority(g.l), g.start));
    }

    pub(super) fn league_rows<'a>(
        &self,
        games: &'a [Game],
    ) -> impl Iterator<Item = (usize, Vec<&'a Game>)> {
        let mut positions = vec![0; LEAGUES.len()];
        for (n, &id) in self.priority_list.iter().enumerate() {
            positions[id] = n;
        }
        let mut rows = std::collections::BTreeMap::new();
        for g in games {
            rows.entry((self.priority(g.l), positions[g.l], g.l))
                .or_insert_with(Vec::new)
                .push(g);
        }
        rows.into_iter().map(|((_, _, league), row)| (league, row))
    }

    pub fn load(v: &Value) -> Self {
        let enabled = v["competitions"]
            .as_array()
            .map(|keys| {
                keys.iter()
                    .filter_map(|k| LEAGUES.iter().position(|l| k == l.1))
                    .collect()
            })
            .unwrap_or_else(defaults);
        Self {
            enabled,
            order: sport_order(v),

            dirty: false,
            query: String::new(),
            expanded: HashSet::new(),
            selected_only: false,
            priority_list: load_order(v),
            art: vec![],
            columns: false,
            active: "soccer",
            location: FOOTBALL
                .iter()
                .map(|r| location(r.2, r.4))
                .find(|&(a, b)| v["region"] == a && v["country"] == b)
                .unwrap_or(("Europe", "England")),
            regions: HashSet::from([
                "Europe",
                CONTINENTS
                    .iter()
                    .copied()
                    .find(|r| v["region"] == *r)
                    .unwrap_or("Europe"),
            ]),
        }
    }
    pub fn saved(&self) -> Vec<&'static str> {
        LEAGUES
            .iter()
            .enumerate()
            .filter(|(i, _)| self.enabled.contains(i))
            .map(|(_, l)| l.1)
            .collect()
    }
    fn check(&mut self, ui: &mut Ui, id: usize, label: &str) {
        let mut on = self.enabled.contains(&id);
        if style::switch(ui, &mut on, label, true).changed() {
            if on {
                self.enabled.insert(id);
            } else {
                self.enabled.remove(&id);
            }
        }
    }
    fn sport_rows(&mut self, ui: &mut Ui, accent: Color32) {
        let mut rows = Vec::new();
        let mut drag = None;
        let step = 54. + ui.spacing().item_spacing.y;
        for index in 0..self.order.len() {
            let (r, hit) = ui.allocate_exact_size(
                vec2(ui.available_width() - 10., 54.),
                Sense::click_and_drag(),
            );
            if hit.dragged() || hit.drag_stopped() {
                if let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) {
                    let offset_id = hit.id.with("grip");
                    let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                    let offset = ui.data_mut(|data| {
                        if hit.drag_started() {
                            data.insert_temp(offset_id, origin.y - r.center().y);
                        }
                        data.get_temp::<f32>(offset_id).unwrap_or(0.)
                    });
                    let dy = pointer.y - offset - r.center().y;
                    let target = (index as isize + (dy / step).round() as isize)
                        .clamp(0, self.order.len() as isize - 1)
                        as usize;
                    drag = Some((index, target, dy, hit.drag_stopped()));
                    if hit.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let clip = ui.clip_rect();
                        let speed = if pointer.y < clip.top() + 25. {
                            9.
                        } else if pointer.y > clip.bottom() - 25. {
                            -9.
                        } else {
                            0.
                        };
                        if speed != 0. {
                            ui.scroll_with_delta(vec2(0., speed));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
            rows.push((r, hit));
            let key = self.order[index];
            if !self.columns && self.expanded.contains(key) {
                ui.push_id(key, |ui| {
                    Frame::new()
                        .fill(ui.visuals().panel_fill)
                        .corner_radius(9)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            self.branch(ui, key, accent);
                        });
                });
            }
        }
        let expanded = !self.columns && self.order.iter().any(|k| self.expanded.contains(*k));
        if expanded {
            if let Some((from, _, dy, done)) = drag {
                let center = rows[from].0.center().y + dy;
                let to = rows
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        (a.0.center().y - center)
                            .abs()
                            .total_cmp(&(b.0.center().y - center).abs())
                    })
                    .unwrap()
                    .0;
                drag = Some((from, to, dy, done));
            }
        }
        // Keep hit boxes fixed. Draw the lifted row last, over the sliding neighbours.
        let mut indices: Vec<_> = (0..rows.len()).collect();
        if let Some((from, to, _, _)) = drag {
            let slot = rows[to].0;
            if expanded && from != to {
                let y = if from < to {
                    rows.get(to + 1).map_or(ui.cursor().top(), |r| r.0.top()) - 4.
                } else {
                    slot.top() - 4.
                };
                ui.painter()
                    .hline(slot.x_range(), y, Stroke::new(2_f32, accent));
            }
            ui.painter()
                .rect_filled(slot, 8, accent.gamma_multiply(0.09));
            indices.remove(from);
            indices.push(from);
        }
        for index in indices {
            let (base, hit) = &rows[index];
            let key = self.order[index];
            let sport = SPORTS.iter().find(|s| s.1 == key).unwrap().0;
            let mut slot = index;
            let mut lifted = false;
            let mut shift = 0.;
            if let Some((from, to, dy, _)) = drag {
                if index == from {
                    lifted = true;
                    shift = dy;
                } else if !expanded && index > from && index <= to {
                    slot -= 1;
                } else if !expanded && index < from && index >= to {
                    slot += 1;
                }
            }
            let id = ui.id().with(("sport-y", key));
            let y = ui.ctx().animate_value_with_time(
                id,
                if lifted {
                    index as f32 + shift / step
                } else {
                    slot as f32
                },
                if lifted { 0.001 } else { 0.15 },
            );
            let r = base.translate(vec2(
                0.,
                if lifted {
                    shift
                } else {
                    (y - index as f32) * step
                },
            ));
            let p = ui.painter();
            if lifted {
                p.rect_filled(
                    r.translate(vec2(0., 4.)).expand(2.),
                    10,
                    Color32::from_black_alpha(90),
                );
                p.rect_filled(r, 9, ui.visuals().panel_fill);
                p.rect_filled(r, 9, accent.gamma_multiply(0.15));
                p.rect_stroke(r, 9, Stroke::new(1_f32, accent), StrokeKind::Inside);
            } else {
                if hit.hovered() && drag.is_none() {
                    p.rect_filled(r, 7, Color32::from_white_alpha(12));
                }
                p.hline(
                    r.x_range(),
                    r.bottom() + 3.,
                    Stroke::new(1_f32, Color32::from_white_alpha(16)),
                );
            }
            let mut total = 0;
            let mut count = 0;
            for (i, (_, path)) in LEAGUES.iter().enumerate() {
                if sport_key(path) == key {
                    total += 1;
                    count += usize::from(self.enabled.contains(&i));
                }
            }
            let subtitle = format!(
                "{count} of {total} {}",
                if total == 1 {
                    "competition"
                } else {
                    "competitions"
                }
            );
            for x in [10., 15.] {
                for y in [-5., 0., 5.] {
                    p.circle_filled(
                        r.left_center() + vec2(x, y),
                        1.4,
                        if hit.hovered() || hit.dragged() {
                            accent
                        } else {
                            Color32::GRAY
                        },
                    );
                }
            }
            let roomy = r.width() >= 210.;
            if roomy {
                sport_icon(
                    p,
                    r.left_center() + vec2(36., 0.),
                    key,
                    if self.active == key {
                        accent
                    } else {
                        Color32::from_gray(185)
                    },
                );
            }
            let left = r.left_center() + vec2(if roomy { 55. } else { 27. }, 0.);
            p.text(
                left - vec2(0., 10.),
                Align2::LEFT_CENTER,
                sport,
                FontId::new(14., FontFamily::Name("Medium".into())),
                Color32::WHITE,
            );
            p.text(
                left + vec2(0., 11.),
                Align2::LEFT_CENTER,
                if r.width() < 230. {
                    format!("{count} / {total} selected")
                } else {
                    subtitle
                },
                FontId::proportional(12.),
                Color32::from_gray(184),
            );
            let at = r.right_center() - vec2(20., 0.);
            if self.columns {
                if self.active == key {
                    p.rect_filled(r, 10, accent.gamma_multiply(0.12));
                    p.circle_filled(at, 3.5, accent);
                }
            } else {
                chevron(ui, at, self.expanded.contains(key), accent, key);
            }
            if drag.is_none()
                && hit
                    .clone()
                    .on_hover_cursor(
                        if ui.input(|i| {
                            i.pointer
                                .hover_pos()
                                .is_some_and(|pos| pos.x < r.left() + 27.)
                        }) {
                            CursorIcon::Grab
                        } else {
                            CursorIcon::PointingHand
                        },
                    )
                    .clicked()
            {
                if self.columns {
                    self.active = key;
                } else {
                    self.expand(key);
                }
            }
        }
        if let Some((from, to, _, true)) = drag {
            let item = self.order.remove(from);
            self.order.insert(to, item);
        }
    }
    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Search sports, leagues or countries")
                    .desired_width(255.)
                    .margin(style::FIELD_MARGIN),
            );
            style::switch(ui, &mut self.selected_only, "Selected only", false);
            if ui.button("Restore defaults").clicked() {
                self.enabled = defaults();
                self.priority_list = load_order(&Value::Null);
                self.order = sport_order(&Value::Null);
                self.expanded.clear();
                self.query.clear();
                self.selected_only = false;
            }
            if !self.columns
                && self.order.iter().any(|k| self.expanded.contains(*k))
                && !self.selected_only
                && self.query.trim().is_empty()
                && ui.link("Collapse all").clicked()
            {
                self.expanded.clear();
            }
        });
    }
    fn expand(&mut self, key: &str) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.into());
        }
    }
    fn group(
        &mut self,
        ui: &mut Ui,
        key: &str,
        label: &str,
        ids: &[usize],
        accent: Color32,
    ) -> bool {
        let n = ids.iter().filter(|i| self.enabled.contains(i)).count();
        let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
        if hit.hovered() {
            ui.painter()
                .rect_filled(r, 6, Color32::from_white_alpha(12));
        }
        if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.expand(key);
        }
        let open = self.expanded.contains(key);
        let c = r.left_center();
        chevron(ui, c + vec2(13., 0.), open, accent, key);
        ui.painter()
            .with_clip_rect(
                ui.clip_rect()
                    .intersect(Rect::from_min_max(r.min, r.max - vec2(68., 0.))),
            )
            .text(
                c + vec2(31., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(15.),
                if open { accent } else { Color32::WHITE },
            );
        ui.painter().text(
            r.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            format!("{n} / {}", ids.len()),
            FontId::proportional(13.),
            if n > 0 { accent } else { Color32::GRAY },
        );
        open
    }
    fn choices(&mut self, ui: &mut Ui, ids: &[usize]) {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!(
                "{} selected",
                ids.iter().filter(|id| self.enabled.contains(id)).count()
            ));
            if ui.link("Select all").clicked() {
                self.enabled.extend(ids.iter().copied());
            }
            if ui.link("Clear").clicked() {
                for id in ids {
                    self.enabled.remove(id);
                }
            }
        });
        let mut sorted = ids.to_vec();
        sorted.sort_by_cached_key(|i| self.priority_list.iter().position(|v| v == i));
        let mut rows = Vec::new();
        let mut drag = None;
        let accent = ui.visuals().hyperlink_color;
        let gap = ui.spacing().item_spacing.y;
        let width = ui.available_width();
        for (index, &i) in sorted.iter().enumerate() {
            let label = if sport_key(LEAGUES[i].1) == "soccer" {
                FOOTBALL.iter().find(|r| r.0 == i).unwrap().4
            } else {
                LEAGUES[i].0
            };
            let text = ui.painter().layout(
                label.to_owned(),
                TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
                (width - 110.).max(1.),
            );
            let (_, r) = ui.allocate_space(vec2(width, 34_f32.max(text.size().y + 8.)));
            let id = ui.id().with(("competition", i));
            let grip = Rect::from_min_size(r.min, vec2(28., r.height()));
            let hit = ui
                .interact(grip, id, Sense::drag())
                .on_hover_cursor(CursorIcon::Grab);
            if hit.dragged() || hit.drag_stopped() {
                if let Some(pt) = hit.interact_pointer_pos() {
                    let origin = ui.input(|x| x.pointer.press_origin()).unwrap_or(pt);
                    let offset = ui.data_mut(|d| {
                        if hit.drag_started() {
                            d.insert_temp(id.with("offset"), origin.y - r.center().y);
                        }
                        d.get_temp::<f32>(id.with("offset")).unwrap_or_default()
                    });
                    drag = Some((index, pt.y - offset, hit.drag_stopped()));
                    if hit.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let clip = ui.clip_rect();
                        if pt.y < clip.top() + 24. {
                            ui.scroll_with_delta(vec2(0., 8.));
                        } else if pt.y > clip.bottom() - 24. {
                            ui.scroll_with_delta(vec2(0., -8.));
                        }
                    }
                }
            }
            rows.push((r, id, label, hit.hovered()));
        }
        if rows.is_empty() {
            return;
        }
        let top = rows[0].0.top();
        let mut order: Vec<_> = (0..rows.len()).collect();
        let mut target = 0;
        if let Some((from, y, _)) = drag {
            target = rows
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    (a.0.center().y - y)
                        .abs()
                        .total_cmp(&(b.0.center().y - y).abs())
                })
                .unwrap()
                .0;
            order.remove(from);
            order.push(from);
            let slot = rows[target].0;
            ui.painter()
                .rect_filled(slot, 9, accent.gamma_multiply(0.09));
        }
        for idx in order {
            let (base, id, label, hover) = rows[idx];
            let i = sorted[idx];
            let mut lifted = false;
            let mut dest = base.top();
            if let Some((from, y, _)) = drag {
                let step = rows[from].0.height() + gap;
                if idx == from {
                    lifted = true;
                    dest = (y - base.height() / 2.).clamp(
                        top,
                        (rows.last().unwrap().0.bottom() - base.height()).max(top),
                    );
                } else if idx > from && idx <= target {
                    dest -= step;
                } else if idx < from && idx >= target {
                    dest += step;
                }
            }
            let anim = ui.ctx().animate_value_with_time(
                id.with("position"),
                dest - top,
                if lifted { 0.001 } else { 0.16 },
            );
            let r = base.translate(vec2(
                0.,
                if lifted { dest } else { top + anim } - base.top(),
            ));
            let p = ui.painter();
            if lifted {
                p.rect_filled(
                    r.translate(vec2(0., 4.)).expand(2.),
                    10,
                    Color32::from_black_alpha(90),
                );
                p.rect_filled(r, 9, ui.visuals().panel_fill);
                p.rect_filled(r, 9, accent.gamma_multiply(0.15));
                p.rect_stroke(r, 9, Stroke::new(1_f32, accent), StrokeKind::Inside);
            }
            for dx in [-2.5, 2.5] {
                for dy in [-5., 0., 5.] {
                    p.circle_filled(
                        r.left_center() + vec2(14. + dx, dy),
                        1.5,
                        if lifted || hover {
                            accent
                        } else {
                            Color32::GRAY
                        },
                    );
                }
            }
            let logo = Rect::from_center_size(r.left_center() + vec2(39., 0.), Vec2::splat(22.));
            if ui.is_rect_visible(logo) {
                self.art
                    .push((logo, ui.clip_rect(), Some(i), String::new()));
            }
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(id)
                    .max_rect(Rect::from_min_max(r.min + vec2(56., 0.), r.max))
                    .layout(Layout::top_down(Align::Min)),
            );
            child.spacing_mut().interact_size.y = r.height();
            self.check(&mut child, i, label);
        }
        if let Some((from, _, true)) = drag {
            self.reorder(sorted[from], sorted[target]);
        }
    }
    fn branch(&mut self, ui: &mut Ui, key: &str, accent: Color32) {
        if key == "soccer" {
            for &region in CONTINENTS {
                let mut countries = std::collections::BTreeMap::<_, Vec<_>>::new();
                let mut ids = Vec::new();
                for &(i, _, g, _, name) in FOOTBALL {
                    let (area, country) = location(g, name);
                    if area == region {
                        countries.entry(country).or_default().push(i);
                        ids.push(i);
                    }
                }
                if ids.is_empty() || !self.group(ui, region, region, &ids, accent) {
                    continue;
                }
                ui.indent(region, |ui| {
                    if countries.len() == 1 && region == "International" {
                        self.choices(ui, &ids);
                        return;
                    }
                    for (country, leagues) in countries {
                        let id = format!("{region}/{country}");
                        if self.group(ui, &id, country, &leagues, accent) {
                            ui.indent(&id, |ui| self.choices(ui, &leagues));
                        }
                    }
                });
            }
        } else {
            let ids: Vec<_> = LEAGUES
                .iter()
                .enumerate()
                .filter(|(_, l)| sport_key(l.1) == key)
                .map(|(i, _)| i)
                .collect();
            if key == "mma" {
                for (guide, title) in [(false, "MMA"), (true, "TV guide")] {
                    ui.strong(title);
                    if guide {
                        ui.weak("Broadcasts from your IPTV program guide");
                    }
                    let subset: Vec<_> = ids
                        .iter()
                        .copied()
                        .filter(|&i| LEAGUES[i].1.starts_with("guide/") == guide)
                        .collect();
                    ui.push_id(title, |ui| self.choices(ui, &subset));
                }
            } else {
                self.choices(ui, &ids);
            }
        }
    }
    pub fn place(&self) -> (&str, &str) {
        self.location
    }
    fn countries(&mut self, ui: &mut Ui, accent: Color32) {
        for &area in CONTINENTS {
            let mut countries = std::collections::BTreeMap::<_, Vec<usize>>::new();
            for &(id, _, group, _, name) in FOOTBALL {
                let (region, country) = location(group, name);
                if region == area {
                    countries.entry(country).or_default().push(id);
                }
            }
            if countries.is_empty() {
                continue;
            }
            let open = self.regions.contains(area);
            let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
            chevron(ui, r.left_center() + vec2(10., 0.), open, accent, area);
            ui.painter().text(
                r.left_center() + vec2(25., 0.),
                Align2::LEFT_CENTER,
                area,
                FontId::new(15., FontFamily::Name("Medium".into())),
                accent,
            );
            if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() && !self.regions.remove(area)
            {
                self.regions.insert(area);
            }
            if !open {
                continue;
            }
            for (country, ids) in countries {
                let count = ids.iter().filter(|id| self.enabled.contains(id)).count();
                let (r, hit) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
                let selected = self.location == (area, country);
                let p = ui.painter();
                if selected || hit.hovered() {
                    p.rect_filled(
                        r,
                        9,
                        accent.gamma_multiply(if selected { 0.16 } else { 0.07 }),
                    );
                }
                if ui.is_rect_visible(r) {
                    if let Some(url) = flag(country) {
                        self.art.push((
                            Rect::from_center_size(
                                r.left_center() + vec2(18., 0.),
                                Vec2::splat(20.),
                            ),
                            ui.clip_rect(),
                            None,
                            url,
                        ));
                    }
                }
                let label = match country {
                    "Continental competitions" => "Continental",
                    "World competitions" => "World",
                    s => s,
                };
                p.text(
                    r.left_center() + vec2(36., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(14.),
                    Color32::WHITE,
                );
                p.text(
                    r.right_center() - vec2(8., 0.),
                    Align2::RIGHT_CENTER,
                    format!("{count}/{}", ids.len()),
                    FontId::proportional(12.),
                    if count > 0 { accent } else { Color32::GRAY },
                );
                if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.location = (area, country);
                }
            }
        }
    }
    fn panes(&mut self, ui: &mut Ui, accent: Color32) {
        let full = ui.available_rect_before_wrap();
        let soccer = self.active == "soccer";
        let three = soccer && full.width() >= 824.;
        let mut x = full.left();
        for pane in 0..3 {
            if pane == 1 && !three {
                continue;
            }
            let width = match pane {
                0 => (full.width() * 0.26).clamp(220., 270.),
                1 => (full.width() * 0.28).clamp(246., 315.),
                _ => full.right() - x,
            };
            let rect = Rect::from_min_size(pos2(x, full.top()), vec2(width, full.height()));
            x += width + 12.;
            ui.scope_builder(UiBuilder::new().id_salt(pane).max_rect(rect), |ui| {
                style::glass(ui, Margin::same(10), |ui| {
                    ui.set_min_size(ui.available_size());
                    let title = match pane {
                        0 => "Sports",
                        1 => "Regions",
                        _ if three => self.location.1,
                        _ => SPORTS.iter().find(|s| s.1 == self.active).unwrap().0,
                    };
                    ui.strong(title);
                    ui.add_space(5.);
                    ui.spacing_mut().item_spacing.y = 3.;
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .id_salt((
                            pane,
                            if pane == 2 { self.active } else { "" },
                            if pane == 2 && three {
                                self.location.1
                            } else {
                                ""
                            },
                        ))
                        .show(ui, |ui| match pane {
                            0 => self.sport_rows(ui, accent),
                            1 => self.countries(ui, accent),
                            _ if three => {
                                let ids: Vec<_> = FOOTBALL
                                    .iter()
                                    .filter(|r| location(r.2, r.4) == self.location)
                                    .map(|r| r.0)
                                    .collect();
                                self.choices(ui, &ids);
                            }
                            _ => self.branch(ui, self.active, accent),
                        });
                });
            });
            if soccer != (self.active == "soccer") {
                ui.ctx().request_repaint();
                break;
            }
        }
    }
    fn list_sports(&mut self, ui: &mut Ui, accent: Color32) {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() && !self.selected_only {
            ui.add_space(4.);
            self.sport_rows(ui, accent);
            return;
        }
        let mut found = false;
        for key in self.order.clone() {
            let sport = SPORTS.iter().find(|s| s.1 == key).unwrap().0;
            let mut ids = Vec::new();
            for (i, &(name, path)) in LEAGUES.iter().enumerate() {
                if sport_key(path) != key || (self.selected_only && !self.enabled.contains(&i)) {
                    continue;
                }
                if !q.is_empty() {
                    let mut terms = format!("{sport} {name} {path}");
                    if let Some(&(_, _, group, _, title)) = FOOTBALL.iter().find(|r| r.0 == i) {
                        let (region, country) = location(group, title);
                        terms.push_str(&format!(" {title} {region} {country} {group}"));
                    }
                    let folded = terms.to_lowercase();
                    if !q.split_whitespace().all(|token| folded.contains(token)) {
                        continue;
                    }
                }
                ids.push(i);
            }
            if !ids.is_empty() {
                found = true;
                ui.push_id(key, |ui| {
                    ui.separator();
                    ui.strong(format!("{sport} · {}", ids.len()));
                    self.choices(ui, &ids);
                });
            }
        }
        if !found {
            ui.weak("No matching competitions");
        }
    }
}

fn sport_icon(p: &Painter, c: Pos2, key: &str, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let line = |x, y, u, v| {
        p.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    };
    let arc = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match key {
        "trophy" => {
            arc(&[
                (-5., -7.),
                (5., -7.),
                (4., -1.),
                (2., 2.),
                (0., 3.),
                (-2., 2.),
                (-4., -1.),
                (-5., -7.),
            ]);
            for d in [-1., 1.] {
                arc(&[(5. * d, -5.), (8. * d, -5.), (7. * d, -2.), (4. * d, 0.)]);
            }
            line(0., 3., 0., 7.);
            line(-4., 7., 4., 7.);
        }
        "hockey" => {
            arc(&[
                (-3., -8.),
                (2., 5.),
                (8., 5.),
                (8., 8.),
                (1., 8.),
                (-6., -8.),
            ]);
            line(-8., 6., -4., 6.);
        }
        "football" => {
            arc(&[
                (-8., 7.),
                (-8., 1.),
                (-5., -4.),
                (1., -7.),
                (8., -7.),
                (8., -1.),
                (5., 4.),
                (-1., 7.),
                (-8., 7.),
            ]);
            line(-4., 4., 4., -4.);
            for d in [-2., 0., 2.] {
                line(d - 1., -d - 1., d + 1., -d + 1.);
            }
        }
        "mma" => {
            arc(&[
                (-6., 3.),
                (-8., -2.),
                (-8., -5.),
                (-5., -8.),
                (2., -8.),
                (5., -5.),
                (5., -2.),
                (7., -3.),
                (8., 0.),
                (4., 4.),
                (4., 8.),
                (-6., 8.),
                (-6., 3.),
                (4., 4.),
            ]);
        }
        _ => {
            p.circle_stroke(c, 8., stroke);
            match key {
                "basketball" => {
                    line(-8., 0., 8., 0.);
                    line(0., -8., 0., 8.);
                    for d in [-1., 1.] {
                        arc(&[(5. * d, -6.), (3. * d, -3.), (3. * d, 3.), (5. * d, 6.)]);
                    }
                }
                "soccer" => {
                    let mut pts = Vec::new();
                    for n in 0..=5 {
                        let v = Vec2::angled(n as f32 * std::f32::consts::TAU / 5. - 1.57);
                        pts.push(c + v * 3.6);
                        p.line_segment([c + v * 3.6, c + v * 8.], stroke);
                    }
                    p.add(Shape::line(pts, stroke));
                }
                "cricket" => {
                    line(-6., 4., 4., -6.);
                    line(-4., 6., 6., -4.);
                }
                "volleyball" => {
                    for d in 0..3 {
                        let v = Vec2::angled(d as f32 * std::f32::consts::TAU / 3.);
                        p.add(Shape::line(
                            vec![c, c + v * 4., c + v * 7. + v.rot90() * 3.],
                            stroke,
                        ));
                    }
                }
                _ => {
                    for d in [-1., 1.] {
                        arc(&[(6. * d, -5.), (3. * d, -2.), (3. * d, 2.), (6. * d, 5.)]);
                        if key == "baseball" {
                            line(1. * d, 0., 5. * d, 0.);
                        }
                    }
                }
            }
        }
    }
}
fn chevron(ui: &Ui, center: Pos2, open: bool, color: Color32, key: &str) {
    let t = ui
        .ctx()
        .animate_bool_with_time(ui.id().with(("arrow", key)), open, 0.15);
    let angle = t * std::f32::consts::FRAC_PI_2;
    let axis = vec2(angle.cos(), angle.sin());
    let side = vec2(-axis.y, axis.x);
    for dir in [-1., 1.] {
        ui.painter().line_segment(
            [center - axis * 2. + side * 4. * dir, center + axis * 2.],
            Stroke::new(1.6_f32, color),
        );
    }
}
impl App {
    pub fn sport_settings(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let old_order = self.selection.order.clone();
        let old_leagues = self.selection.priority_list.clone();
        let old = self.selection.enabled.clone();
        let old_place = self.selection.location;
        self.selection.columns = ui.available_width() >= 590.
            && ui.available_height() > 280.
            && self.selection.query.is_empty()
            && !self.selection.selected_only;
        style::glass(ui, Margin::symmetric(12, 9), |ui| {
            ui.set_width(ui.available_width());
            self.selection.controls(ui);
        });
        if self.selection.columns
            && self.selection.query.is_empty()
            && !self.selection.selected_only
        {
            self.selection.panes(ui, accent);
        } else {
            ScrollArea::vertical()
                .id_salt((
                    "sports-preferences",
                    self.selection.selected_only,
                    &self.selection.query,
                ))
                .auto_shrink([false, true])
                .show(ui, |ui| self.selection.list_sports(ui, accent));
        }
        for (rect, clip, id, mut url) in std::mem::take(&mut self.selection.art) {
            if let Some(i) = id {
                url = self
                    .leagues
                    .get(&i)
                    .cloned()
                    .or_else(|| {
                        FOOTBALL
                            .iter()
                            .find(|row| row.0 == i)
                            .map(|row| row.3.to_owned())
                    })
                    .unwrap_or_default();
            }
            let has_logo = url.starts_with("https://") && !url.contains("default-team-logo");
            if has_logo {
                let mut tile = ui.new_child(UiBuilder::new().max_rect(rect));
                tile.set_clip_rect(clip);
                self.artwork(&tile, &url, rect);
            }
            let size = physical_size(rect.height(), ui.ctx().pixels_per_point());
            if id.is_some() && (!has_logo || !matches!(self.logos.get(&(url, size)), Some(Some(_))))
            {
                sport_icon(
                    &ui.painter().with_clip_rect(clip),
                    rect.center(),
                    "trophy",
                    accent.gamma_multiply(0.7),
                );
            }
        }
        if self.selection.enabled != old {
            if self
                .filter
                .is_some_and(|l| !self.selection.enabled.contains(&l))
            {
                self.filter = None;
            }
            self.games.retain(|g| self.selection.enabled.contains(&g.l));
            self.selection.dirty = true;
            self.save_config();
        } else if old_leagues != self.selection.priority_list
            || old_order != self.selection.order
            || old_place != self.selection.location
        {
            self.save_config();
        }
    }
}
pub fn unpack(v: &Value, league: Option<usize>, enabled: &HashSet<usize>) -> Vec<Game> {
    if let Some(l) = league {
        if LEAGUES[l].1.starts_with("soccer/") && v["events"][0]["league"]["slug"].is_string() {
            return list(&v["events"])
                .filter_map(|e| {
                    let competition = match e["league"]["slug"].as_str() {
                        Some(slug) => LEAGUES
                            .iter()
                            .position(|(_, path)| path.strip_prefix("soccer/") == Some(slug))?,
                        None => l,
                    };
                    parse_game(e, competition)
                })
                .collect();
        }
        return parse(v, l);
    }
    list(&v["events"])
        .filter_map(|e| {
            let uid = e["uid"]
                .as_str()?
                .split('~')
                .find_map(|x| x.strip_prefix("l:"))?;
            let id = FOOTBALL.iter().find(|r| r.1 == uid)?.0;
            if !enabled.contains(&id) {
                return None;
            }
            parse_game(e, id)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_integrity() {
        for &(_, _, group, _, name) in FOOTBALL {
            assert!(CONTINENTS.contains(&location(group, name).0), "{group}");
        }
        assert_eq!(location("Spain", "LaLiga"), ("Europe", "Spain"));
        assert_eq!(
            location("Europe", "UEFA Champions League").1,
            "Continental competitions"
        );
        assert_eq!(FOOTBALL.len(), 220);
        assert_eq!(
            FOOTBALL.iter().map(|r| r.1).collect::<HashSet<_>>().len(),
            FOOTBALL.len()
        );
        for &(i, _, _, _, _) in FOOTBALL {
            assert!(LEAGUES[i].1.starts_with("soccer/"))
        }
        let mut unique = HashSet::new();
        for &(_, path) in LEAGUES {
            assert!(unique.insert(path), "{path}");
            if sport_key(path) != "soccer" {
                assert_eq!(
                    SPORTS.iter().filter(|s| s.1 == sport_key(path)).count(),
                    1,
                    "{path}"
                );
            }
        }
        for &(_, key) in SPORTS {
            assert!(LEAGUES.iter().any(|l| sport_key(l.1) == key));
        }
        assert_eq!(defaults().len(), 20);
    }
    #[test]
    fn home_follows_saved_sports_order() {
        let mut selection = Selection::load(&json!({"sport_order":["soccer","mma","basketball"]}));
        let boxing = LEAGUES.iter().position(|l| l.1 == "guide/boxing").unwrap();
        let mut games:Vec<_>=[(0,10),(1,18),(4,16),(boxing,11),(19,12),(1,14),(2,9)].into_iter().map(|(l,h)|{
 let event=json!({"id":"1","date":format!("2026-12-27T{h:02}:00Z"),"competitions":[{"competitors":[{},{}]}]});
 parse_game(&event,l).unwrap()
 }).collect();
        selection.order_matches(&mut games);
        assert_eq!(
            games.iter().map(|g| g.l).collect::<Vec<_>>(),
            [1, 4, 1, boxing, 19, 0, 2]
        );
        let leagues = selection
            .league_rows(&games)
            .map(|r| r.0)
            .collect::<Vec<_>>();
        assert_eq!(leagues, [1, 4, 19, boxing, 0, 2]);
        selection.order.swap(0, 2);
        selection.order_matches(&mut games);
        assert_eq!(games[0].l, 0);
        assert_eq!(selection.league_rows(&games).next().unwrap().0, 0);
    }
    #[test]
    fn independent_branches() {
        let mut selection = Selection::load(&Value::Null);
        let saved = selection.saved();
        for key in ["soccer", "Europe", "Europe/England", "basketball", "mma"] {
            selection.expand(key);
        }
        selection.expand("soccer");
        assert!(selection.expanded.contains("basketball") && selection.expanded.contains("mma"));
        selection.expand("soccer");
        assert!(
            selection.expanded.contains("Europe/England") && selection.expanded.contains("Europe")
        );
        assert_eq!(selection.saved(), saved);
    }
    #[test]
    fn competition_drag_follows_pointer_and_preserves_selection() {
        let ctx = Context::default();
        let mut selection = Selection::load(&Value::Null);
        let ids: Vec<_> = selection
            .priority_list
            .iter()
            .copied()
            .filter(|&i| sport_key(LEAGUES[i].1) == "basketball")
            .take(3)
            .collect();
        let before = selection.enabled.clone();
        let mut frame = |events| {
            selection.art.clear();
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        style::form_spacing(ui);
                        selection.choices(ui, &ids);
                    });
                },
            );
            selection
                .art
                .iter()
                .map(|(r, _, i, _)| (i.unwrap(), r.center() - vec2(25., 0.)))
                .collect::<Vec<_>>()
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let rows = frame(vec![]);
        let from = rows[2].1;
        let to = rows[0].1;
        frame(vec![Event::PointerMoved(from), press(from, true)]);
        let lifted = frame(vec![Event::PointerMoved(to)]);
        assert_eq!(lifted.last(), Some(&(ids[2], to)));
        frame(vec![press(to, false)]);
        assert_eq!(selection.enabled, before);
        assert_eq!(
            selection
                .priority_list
                .iter()
                .filter(|i| ids.contains(i))
                .copied()
                .collect::<Vec<_>>(),
            [ids[2], ids[0], ids[1]]
        );
    }
    #[test]
    fn drag_fighting_to_second() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Medium".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut selection = Selection::load(&Value::Null);
        let mut frame = |events| {
            let output = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        style::form_spacing(ui);
                        selection.controls(ui);
                        selection.list_sports(ui, Color32::WHITE);
                    });
                },
            );
            output
                .shapes
                .into_iter()
                .find_map(|shape| match shape.shape {
                    Shape::Text(t) if t.galley.text() == "Fighting" => Some(t.pos.y),
                    _ => None,
                })
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let from = pos2(70., 450.);
        let to = pos2(70., 140.);
        frame(vec![]);
        let initial = frame(vec![Event::PointerMoved(from), press(from, true)]).unwrap();
        let lifted = frame(vec![Event::PointerMoved(to)]).unwrap();
        assert!((lifted - initial - (to.y - from.y)).abs() < 1.);
        frame(vec![press(to, false)]);
        assert_eq!(selection.order[1], "mma");
        assert!(selection.expanded.is_empty());
        assert_eq!(
            sport_order(&json!({"sport_order":selection.order})),
            selection.order
        );
    }
    #[test]
    fn order_and_legacy_favorites() {
        let profile = json!({"sport_order":["soccer","mma","rugby","mma"],"teams":["1:9","231:4","296:5"],"competitions":["rugby/180659","mma/pfl"]});
        let selection = Selection::load(&profile);
        assert_eq!(selection.saved(), vec!["mma/pfl"]);
        assert_eq!(&selection.order[..2], &["soccer", "mma"]);
        assert_eq!(selection.order.len(), 9);
        let teams = load_teams(&profile);
        assert_eq!(
            teams,
            HashSet::from([
                "1:9".to_string(),
                format!(
                    "{}:5",
                    LEAGUES.iter().position(|l| l.1 == "mma/ofc").unwrap()
                )
            ])
        );
        assert_eq!(
            load_teams(&json!({"catalog_version":2,"teams":teams})),
            teams
        );
    }
    #[test]
    fn save_and_restore() {
        assert_eq!(Selection::load(&json!({})).enabled, defaults());
        for keys in [
            json!(["basketball/wnba", "tennis/wta", "mma/pfl"]),
            json!([]),
            json!(["basketball/nba", "soccer/eng.1"]),
        ] {
            let s = Selection::load(&json!({"competitions":keys}));
            assert_eq!(json!(s.saved()), keys);
        }
    }
    #[test]
    fn filter_aggregate() {
        let v = json!({"events":[{"uid":"s:600~l:700~e:1","id":"1","date":"2026-12-27T12:00Z","competitions":[{"competitors":[{},{}]}]}]});
        assert_eq!(unpack(&v, None, &HashSet::from([1]))[0].l, 1);
        assert!(unpack(&v, None, &HashSet::from([0])).is_empty());
    }
}

#[test]
fn ordering_roundtrip() {
    let mut sel = Selection::load(&Value::Null);
    let ids: Vec<_> = sel
        .priority_list
        .iter()
        .copied()
        .filter(|&i| sport_key(LEAGUES[i].1) == "soccer")
        .collect();
    sel.reorder(ids[2], ids[0]);
    let restored = Selection::load(&json!({"league_order":sel.league_order()}));
    assert_eq!(sel.priority_list, restored.priority_list);
    assert_eq!(
        restored.priority_list.iter().find(|i| ids.contains(i)),
        Some(&ids[2])
    );
    assert!(flag("England").unwrap().ends_with("gb-eng.png"));
}
