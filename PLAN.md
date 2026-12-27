# SportsHub roadmap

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
