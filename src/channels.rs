use super::*;

#[derive(Default)]
pub(super) struct Browser {
    query: String,
    category: Option<String>,
    group_query: String,
    sports: bool,
    selected_country: Option<String>,
    countries: Vec<String>,
    country_query: String,
    origin: Vec<&'static str>,
    groups: Vec<String>,
    results: Vec<usize>,
    dirty: bool,
    revision: u64,
}
fn filter_menu(
    ui: &mut Ui,
    title: &str,
    selected: &mut Option<String>,
    search: &mut String,
    items: &[String],
    width: f32,
) {
    ComboBox::from_id_salt(title)
        .width(width)
        .height(320.)
        .truncate()
        .selected_text(selected.as_deref().unwrap_or(title))
        .show_ui(ui, |ui| {
            ui.set_width(width - 14.);
            ui.add(
                TextEdit::singleline(search)
                    .hint_text("Search")
                    .desired_width(f32::INFINITY),
            );
            if ui.selectable_label(selected.is_none(), title).clicked() {
                *selected = None;
                search.clear();
                ui.close_menu();
            }
            let q = search.trim().to_lowercase();
            for item in items {
                if !q.is_empty() && !item.to_lowercase().contains(&q) {
                    continue;
                }
                if ui
                    .add(
                        Button::new(item)
                            .selected(selected.as_ref() == Some(item))
                            .truncate()
                            .frame(false),
                    )
                    .on_hover_text(item)
                    .clicked()
                {
                    *selected = Some(item.clone());
                    search.clear();
                    ui.close_menu();
                }
            }
        });
}
fn group(c: &Channel) -> &str {
    let name = c.group.trim();
    if name.is_empty() {
        "Uncategorized"
    } else {
        name
    }
}
fn matches_filter(
    c: &Channel,
    category: Option<&str>,
    sports: bool,
    origin: &str,
    terms: &[&str],
) -> bool {
    if category.is_some_and(|g| g != group(c)) {
        return false;
    }
    if !sports && terms.is_empty() {
        return true;
    }
    let label = format!("{} {} {} {}", c.name, group(c), c.now, origin).to_lowercase();
    if sports
        && !label.split(|c: char| !c.is_alphanumeric()).any(|word| {
            matches!(
                word,
                "sport"
                    | "sports"
                    | "sport1"
                    | "espn"
                    | "espn2"
                    | "bein"
                    | "dazn"
                    | "tsn"
                    | "football"
                    | "soccer"
                    | "fútbol"
                    | "foot"
                    | "basketball"
                    | "hockey"
                    | "nhl"
                    | "nba"
                    | "nfl"
                    | "mlb"
                    | "tennis"
                    | "cricket"
                    | "volleyball"
                    | "ufc"
                    | "mma"
                    | "boxing"
                    | "f1"
                    | "motorsport"
                    | "golf"
                    | "sportsnet"
            )
        })
    {
        return false;
    }
    terms.iter().all(|q| label.contains(q))
}

impl Browser {
    pub(super) fn reset(&mut self) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            ..Default::default()
        };
    }
    pub(super) fn invalidate(&mut self) {
        self.groups.clear();
        self.origin.clear();
        self.dirty = true;
    }
    pub(super) fn guide_changed(&mut self) {
        self.dirty = true;
    }
    fn update(&mut self, channels: &[Channel]) {
        if self.groups.is_empty() && !channels.is_empty() {
            self.origin = channels.iter().map(country).collect();
            self.countries = self
                .origin
                .iter()
                .copied()
                .collect::<HashSet<_>>()
                .into_iter()
                .map(String::from)
                .collect();
            self.countries.sort();
            if self
                .selected_country
                .as_ref()
                .is_some_and(|g| !self.countries.contains(g))
            {
                self.selected_country = None;
            }
            self.groups = channels
                .iter()
                .map(group)
                .collect::<HashSet<_>>()
                .into_iter()
                .map(String::from)
                .collect();
            self.groups.sort_by_cached_key(|g| g.to_lowercase());
            if self
                .category
                .as_ref()
                .is_some_and(|g| !self.groups.contains(g))
            {
                self.category = None;
            }
            self.dirty = true;
        }
        if !self.dirty {
            return;
        }
        let q = self.query.to_lowercase();
        let terms: Vec<_> = q.split_whitespace().collect();
        self.results.clear();
        self.results.extend(
            channels
                .iter()
                .enumerate()
                .filter(|(i, c)| {
                    self.selected_country
                        .as_deref()
                        .is_none_or(|g| g == self.origin[*i])
                        && matches_filter(
                            c,
                            self.category.as_deref(),
                            self.sports,
                            self.origin[*i],
                            &terms,
                        )
                })
                .map(|(i, _)| i),
        );
        self.dirty = false;
    }
    fn filters(&mut self, ui: &mut Ui) {
        let before = (
            self.category.clone(),
            self.selected_country.clone(),
            self.sports,
        );
        let width = ((ui.available_width() - 10.) / 2.).clamp(115., 205.);
        ui.horizontal_wrapped(|ui| {
            filter_menu(
                ui,
                "All countries",
                &mut self.selected_country,
                &mut self.country_query,
                &self.countries,
                width,
            );
            filter_menu(
                ui,
                "All categories",
                &mut self.category,
                &mut self.group_query,
                &self.groups,
                width,
            );
            if ui
                .selectable_label(self.sports, "Sports")
                .on_hover_text("Match sports keywords in names, categories and programs")
                .clicked()
            {
                self.sports = !self.sports;
            }
            if (self.sports
                || self.selected_country.is_some()
                || self.category.is_some()
                || !self.query.is_empty())
                && ui.link("Reset").clicked()
            {
                self.reset();
                self.dirty = true;
            }
        });
        self.dirty |= before
            != (
                self.category.clone(),
                self.selected_country.clone(),
                self.sports,
            );
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        channels: &[Channel],
        accent: Color32,
    ) -> (bool, Option<usize>) {
        let mut close = false;
        let mut chosen = None;
        let compact = ui.available_width() < 530.;
        let short = ui.available_height() < 310.;
        self.update(channels);
        ui.horizontal(|ui| {
            ui.heading("Channels");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui
                    .add_sized(
                        [30., 30.],
                        Button::new(RichText::new("×").size(20.)).corner_radius(15),
                    )
                    .on_hover_text("Close")
                    .clicked();
                ui.weak(format!("{} of {}", self.results.len(), channels.len()));
            });
        });
        self.dirty |= ui
            .add(
                TextEdit::singleline(&mut self.query)
                    .margin(style::FIELD_MARGIN)
                    .hint_text("Search channels, countries and programs")
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if short {
            ui.menu_button("Filters", |ui| {
                ui.set_width(240.);
                self.filters(ui);
            });
        } else {
            self.filters(ui);
        }
        if self.dirty {
            self.revision = self.revision.wrapping_add(1);
            self.update(channels);
        }
        ui.separator();
        let height = ui.available_height().max(45.);
        if self.results.is_empty() {
            ui.set_min_height(height);
            ui.vertical_centered(|ui| {
                ui.add_space((height * 0.3).min(80.));
                if channels.is_empty() {
                    ui.label("No channels loaded. Check IPTV & guide in Settings.");
                } else {
                    ui.strong("No matching channels");
                    if ui.link("Clear search and filters").clicked() {
                        self.reset();
                    }
                }
            });
        } else {
            ui.spacing_mut().item_spacing.y = 3.;
            ScrollArea::vertical()
                .id_salt(("channel-list", self.revision))
                .auto_shrink([false, false])
                .max_height(height)
                .show_rows(ui, 54., self.results.len(), |ui, range| {
                    for row in range {
                        let i = self.results[row];
                        let c = &channels[i];
                        let (r, hit) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 9., 54.),
                            Sense::click(),
                        );
                        let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                        let active = hit.hovered() || hit.has_focus();
                        let p = ui.painter();
                        if active {
                            p.rect_filled(r, 9, accent.gamma_multiply(0.12));
                        }
                        let center = r.left_center() + vec2(23., 0.);
                        p.circle_filled(
                            center,
                            15.,
                            if active {
                                accent
                            } else {
                                accent.gamma_multiply(0.13)
                            },
                        );
                        p.add(Shape::convex_polygon(
                            vec![
                                center + vec2(-3., -5.),
                                center + vec2(5., 0.),
                                center + vec2(-3., 5.),
                            ],
                            if active { Color32::BLACK } else { accent },
                            Stroke::NONE,
                        ));
                        let x = r.left() + 48.;
                        let origin = self.origin[i];
                        let country = match origin {
                            "Unknown" => "—",
                            "United Kingdom" if compact => "UK",
                            "United States" if compact => "USA",
                            "United Arab Emirates" if compact => "UAE",
                            _ => origin,
                        };
                        let name = channel_label(c);
                        let width = r.right() - x - 6.;
                        let has = !c.now.trim().is_empty();
                        let y = if has { center.y - 10. } else { center.y };
                        let column = if compact {
                            (width * 0.34).min(119.)
                        } else {
                            155.
                        };
                        line(
                            p,
                            pos2(x, y),
                            country,
                            column - 10.,
                            13.,
                            Color32::from_gray(183),
                        );
                        line(
                            p,
                            pos2(x + column, y),
                            &name,
                            width - column,
                            15.,
                            Color32::WHITE,
                        );
                        if has {
                            line(
                                p,
                                pos2(x + column, center.y + 10.),
                                &c.now,
                                width - column,
                                13.,
                                accent,
                            );
                        }
                        if hit
                            .on_hover_text(format!("{origin} · {name}\n{}", c.now))
                            .clicked()
                        {
                            chosen = Some(i);
                        }
                    }
                });
        }
        (close, chosen)
    }
}
fn line(p: &Painter, at: Pos2, label: &str, width: f32, size: f32, color: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        label.into(),
        FontId::proportional(size),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let text = p.layout_job(job);
    p.galley(at - vec2(0., text.size().y / 2.), text, color);
}
#[cfg(debug_assertions)]
pub(super) fn demo() -> Vec<Channel> {
    [
        (
            "Sky Sports Main Event FHD",
            "United Kingdom",
            "Premier League",
        ),
        ("ESPN HD", "United States", "NBA Countdown"),
        ("TSN 1 UHD", "Canada", ""),
        ("beIN Sports 1", "France", "LaLiga"),
        ("Sportsnet Ontario", "Canada", "Hockey Central"),
        ("TNT Sports 2 HD", "United Kingdom", ""),
        ("NBA TV", "United States", "Game Time"),
        ("DAZN 1", "Germany", "Bundesliga"),
        ("Eurosport 1", "France", ""),
        ("Discovery", "United Kingdom", "Planet Earth"),
        ("Rai 1", "Italy", ""),
        ("BBC One", "United Kingdom", "News"),
    ]
    .into_iter()
    .map(|(n, g, t)| Channel {
        name: n.into(),
        group: g.into(),
        now: t.into(),
        ..Default::default()
    })
    .collect()
}
#[cfg(test)]
#[test]
fn channel_filters_keep_playback_indices() {
    let channels = [
        ("TSN", "Canada", "Hockey"),
        ("ABC", "Canada", ""),
        ("ESPN", "US", "Live"),
        ("Sportsnet", "Canada", "Hockey Night"),
    ]
    .map(|(n, g, t)| Channel {
        name: n.into(),
        group: g.into(),
        now: t.into(),
        ..Default::default()
    });
    let mut b = Browser {
        category: Some("Canada".into()),
        sports: true,
        selected_country: Some("Canada".into()),
        query: "hockey ca".into(),
        ..Default::default()
    };
    b.update(&channels);
    assert_eq!(b.results, [0, 3]);
    b.invalidate();
    b.update(&channels[..1]);
    assert_eq!(b.results, [0]);
    b.reset();
    b.update(&channels);
    assert_eq!(b.results, [0, 1, 2, 3]);
}

// English names and country codes from Windows RegionInfo.
fn region(label: &str, category: bool) -> Option<&'static str> {
    static MAP: std::sync::OnceLock<HashMap<String, &'static str>> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut map = HashMap::new();
        for row in include_str!("regions.txt").lines() {
            let mut fields = row.split('|');
            let (Some(code), Some(long), Some(name)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            map.insert(code.to_string(), name);
            if !matches!(
                long,
                "AND" | "ARE" | "CAN" | "ALL" | "RAW" | "NEW" | "USA" | "TOP" | "TVS"
            ) {
                map.insert(long.to_string(), name);
            }
            map.insert(name.to_uppercase(), name);
        }
        for (key, name) in [
            ("UK", "United Kingdom"),
            ("USA", "United States"),
            ("CAN", "Canada"),
            ("UAE", "United Arab Emirates"),
            ("KSA", "Saudi Arabia"),
            ("ARABIC", "Arabic"),
            ("MENA", "MENA"),
            ("TURKEY", "Turkey"),
        ] {
            map.insert(key.into(), name);
        }
        map
    });
    let upper = label
        .trim_matches(|c: char| c.is_whitespace() || "#*[]()|:".contains(c))
        .to_uppercase();
    let first = upper.split([':', '|', ']', '•', '-']).next()?.trim();
    if !category && first == upper {
        return None;
    }
    if first == "AR" && (upper.contains("BEIN") || upper.contains("ARAB")) {
        return Some("Arabic");
    }
    if let Some(&name) = map.get(first) {
        return Some(name);
    }
    if category {
        let mut parts = first.split_whitespace();
        let code = parts.next()?;
        if code.len() == 2 || matches!(code, "USA" | "UAE" | "KSA") {
            return map.get(code).copied();
        }
    }
    None
}
fn country(c: &Channel) -> &'static str {
    region(&c.name, false)
        .or_else(|| region(&c.group, true))
        .unwrap_or("Unknown")
}
fn quality_token(token: &str) -> bool {
    matches!(
        token
            .trim_matches(|x: char| !x.is_alphanumeric())
            .to_ascii_uppercase()
            .as_str(),
        "4K" | "8K"
            | "SD"
            | "HD"
            | "UHD"
            | "FHD"
            | "LQ"
            | "HQ"
            | "RAW"
            | "HEVC"
            | "H265"
            | "H264"
            | "1080P"
            | "720P"
            | "2160P"
            | "3840P"
            | "480P"
            | "ᴿᴬᵂ"
            | "ʳᵃʷ"
            | "ᴴᴰ"
            | "ᵁᴴᴰ"
            | "³⁸⁴⁰ᵖ"
            | "ʰᵉᵛᶜ"
    )
}
fn channel_label(c: &Channel) -> String {
    let mut name = c.name.trim();
    for _ in 0..3 {
        let Some((prefix, tail)) = name.split_once([':', '|', ']']) else {
            break;
        };
        if tail.trim().is_empty() || (!quality_token(prefix) && region(name, false).is_none()) {
            break;
        }
        name = tail.trim();
    }
    let mut parts: Vec<_> = name.split_whitespace().collect();
    while parts.len() > 1
        && parts
            .last()
            .is_some_and(|t| quality_token(t) || matches!(*t, "□" | "|" | "-" | "•"))
    {
        parts.pop();
    }
    parts.join(" ").replace('⚽', "O")
}

#[test]
fn country_and_name() {
    for (name, group, expected, label) in [
        (
            "8K: beIN SP⚽RTS 1 ENGLISH SD",
            "AR| BEIN SPORTS",
            "Arabic",
            "beIN SPORTS 1 ENGLISH",
        ),
        (
            "UK: Sky Sports FHD",
            "Sports",
            "United Kingdom",
            "Sky Sports",
        ),
        (
            "4K: ELEVEN SPORTS 1 ᵁᴴᴰ ³⁸⁴⁰ᵖ",
            "4K| UHD",
            "Unknown",
            "ELEVEN SPORTS 1",
        ),
        ("TSN 1 UHD", "CA | Sports", "Canada", "TSN 1"),
        ("BBC One", "United Kingdom", "United Kingdom", "BBC One"),
    ] {
        let c = Channel {
            name: name.into(),
            group: group.into(),
            ..Default::default()
        };
        assert_eq!(country(&c), expected);
        assert_eq!(channel_label(&c), label);
    }
}
