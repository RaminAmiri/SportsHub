use super::*;

#[derive(Default)]
pub(super) struct Browser {
    query: String,
    category: Option<String>,
    group_query: String,
    sports: bool,
    now: bool,
    alphabetical: bool,
    groups: Vec<String>,
    results: Vec<usize>,
    dirty: bool,
    revision: u64,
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
    now: bool,
    terms: &[&str],
) -> bool {
    if category.is_some_and(|g| g != group(c)) || now && c.now.trim().is_empty() {
        return false;
    }
    if !sports && terms.is_empty() {
        return true;
    }
    let label = format!("{} {} {}", c.name, group(c), c.now).to_lowercase();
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
        self.dirty = true;
    }
    fn update(&mut self, channels: &[Channel]) {
        if self.groups.is_empty() && !channels.is_empty() {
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
                .filter(|(_, c)| {
                    matches_filter(c, self.category.as_deref(), self.sports, self.now, &terms)
                })
                .map(|(i, _)| i),
        );
        if self.alphabetical {
            self.results
                .sort_by_cached_key(|&i| channels[i].name.to_lowercase());
        }
        self.dirty = false;
    }
    fn filters(&mut self, ui: &mut Ui) {
        let before = (
            self.category.clone(),
            self.now,
            self.sports,
            self.alphabetical,
        );
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 8.).clamp(115., 205.);
            let combo = ComboBox::from_id_salt("groups")
                .width(width)
                .height(320.)
                .truncate()
                .selected_text(self.category.as_deref().unwrap_or("All categories"));
            combo.show_ui(ui, |ui| {
                ui.set_width(width - 14.);
                ui.add(
                    TextEdit::singleline(&mut self.group_query)
                        .hint_text("Find category")
                        .desired_width(f32::INFINITY),
                );
                if ui
                    .selectable_label(self.category.is_none(), "All categories")
                    .clicked()
                {
                    self.category = None;
                    self.group_query.clear();
                    ui.close_menu();
                }
                let query = self.group_query.trim().to_lowercase();
                for name in &self.groups {
                    if !query.is_empty() && !name.to_lowercase().contains(&query) {
                        continue;
                    }
                    if ui
                        .add(
                            Button::new(name)
                                .selected(self.category.as_ref() == Some(name))
                                .truncate()
                                .frame(false),
                        )
                        .on_hover_text(name)
                        .clicked()
                    {
                        self.category = Some(name.clone());
                        self.group_query.clear();
                        ui.close_menu();
                    }
                }
            });
            if ui
                .selectable_label(self.sports, "Sports")
                .on_hover_text("Match sports keywords in names, categories and programs")
                .clicked()
            {
                self.sports = !self.sports;
            }
            if ui
                .selectable_label(self.now, "On now")
                .on_hover_text("Only channels with a current guide listing")
                .clicked()
            {
                self.now = !self.now;
            }
            if ui
                .selectable_label(self.alphabetical, "A–Z")
                .on_hover_text("Sort by channel name")
                .clicked()
            {
                self.alphabetical = !self.alphabetical;
            }
            if (self.sports
                || self.now
                || self.alphabetical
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
                self.now,
                self.sports,
                self.alphabetical,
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
                    .hint_text("Search channels, categories and programs")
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
                        let tag = variant(&c.name).1;
                        let mut right = r.right() - 9.;
                        if tag != "Auto" {
                            let badge =
                                Rect::from_center_size(pos2(right - 20., center.y), vec2(40., 21.));
                            p.rect_filled(badge, 5, accent.gamma_multiply(0.10));
                            p.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                tag,
                                FontId::proportional(11.),
                                accent,
                            );
                            right -= 50.;
                        }
                        let has_program = !c.now.trim().is_empty();
                        if !compact {
                            right = r.right() - 59.;
                            let width = (r.width() * 0.27).min(206.);
                            line(
                                p,
                                pos2(right - width, center.y),
                                group(c),
                                width,
                                13.,
                                Color32::from_gray(172),
                            );
                            right -= width + 10.;
                        }
                        let subtitle = if has_program {
                            c.now.as_str()
                        } else if compact {
                            group(c)
                        } else {
                            ""
                        };
                        line(
                            p,
                            pos2(
                                x,
                                if subtitle.is_empty() {
                                    center.y
                                } else {
                                    center.y - 10.
                                },
                            ),
                            &c.name,
                            right - x,
                            15.,
                            Color32::WHITE,
                        );
                        line(
                            p,
                            pos2(x, center.y + 10.),
                            subtitle,
                            right - x,
                            13.,
                            if has_program {
                                accent
                            } else {
                                Color32::from_gray(168)
                            },
                        );
                        if hit
                            .on_hover_text(format!("{}\n{}  {}", c.name, group(c), c.now))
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
        now: true,
        alphabetical: true,
        query: "hockey ca".into(),
        ..Default::default()
    };
    b.update(&channels);
    assert_eq!(b.results, [3, 0]);
    b.invalidate();
    b.update(&channels[..1]);
    assert_eq!(b.results, [0]);
    b.reset();
    b.update(&channels);
    assert_eq!(b.results, [0, 1, 2, 3]);
}
