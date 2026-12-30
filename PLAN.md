# SportsHub roadmap

## Settings refresh

- [x] 0.52.0 — IPTV and guide
- [x] 0.53.0 — Sports navigation
- [x] 0.54.0 — League ordering and search
- [x] 0.55.0 — Responsive polish
- [x] 0.56.0 — Competition dragging and animated controls
- [x] 0.57.0 — General, settings navigation and motion
- [x] 0.58.0 — Appearance and live previews
- [x] 0.59.0 — Playback and shortcut editor
- [x] 0.60.0 — About and updates
- [x] 0.61.0 — Streaming reliability and performance

- [x] 0.62.0 — Selectable SportsHub logos

- [x] 0.63.0 — Solar Flare and translucent settings

- [x] 0.64.0 — Appearance uses translucent panels. Open Streams in the player to switch sources, search channels or change audio and subtitles.

- [x] 0.65.0 — Your chosen logo unfolds from S to H at launch. Click or press Esc to skip. Reduced motion keeps the logo still.

- [x] 0.66.0 — Follow clubs in My Teams and see one featured match per team. The completed launch logo now holds for a second.

- [x] 0.67.0 — Choose a sport and search for your club across competitions in the new translucent team editor.

## Previous releases

- [x] 0.47.0 — Stream recovery and window controls
- [x] 0.48.0 — Interface polish
- [x] 0.50.0 — Performance
- [x] 0.51.0 — Desktop experience

- [x] 0.51.1 — Restore original stream selection

## Desktop polish

- [x] 0.42.0 — Match posters, glass, hover feedback and score changes
- [x] 0.43.0 — Carousel physics, parallax, collapsing banner and scrolling
- [x] 0.44.0 — Ambient backgrounds, themes and navigation
- [x] 0.45.0 — Player and settings
- [x] 0.46.0 — Performance, reliability and final polish

For each update, preserve profiles, test, scan and inspect the MSI, and record a separate commit.

## Original milestones

Repository setup and copyright attribution are separate from these five phases.
After each phase, test the changes, report completed and outstanding items, update this checklist and the Cargo version, commit the version and push it to GitHub. Keep the @Ramiirio attribution in the app and README. Exclude credentials, profiles, caches and build artifacts.

- [x] 1. Core functionality (v0.2.0) — integrated playback, Dynamic Island, channel matching, stream fallback, quality selection, account information and reconnection.
- [x] 2. Interface and Liquid Glass (v0.3.0) — translucent surfaces, navigation, transitions, personalized Home, favorite team posters and match details.
- [x] 3. Sports experience (v0.4.0) — team and player profiles, form, lineups, match timelines, statistics, standings and expanded league coverage.
- [x] 4. Advanced playback (v0.5.0) — picture-in-picture, multiview, audio and subtitle controls, hardware acceleration, timeshift and shortcuts.
- [x] 5. Performance and reliability (v0.6.0) — startup, EPG synchronization, storage, caching, recovery, updates and Windows installer.

Phase 1 validated with a local H.264 stream, automatic fallback and mock provider responses. Real provider availability and quality labels depend on the subscription.

Phase 4 validated locally with generated video feeds, two audio tracks, a subtitle track, a four-stream grid, a native PiP viewport, cached seeking and D3D11 decoding. Provider connection limits and live buffer duration vary.

Phase 5 includes a manual MSI upgrade path. The release lookup only reads public releases. The private repository requires a signed-in browser. Installer payload verification does not replace testing installation and upgrades on a separate machine.
