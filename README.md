<img src="assets/SportsHub.png" width="72" alt="SportsHub">

# SportsHub for Windows

© 2026 [@Ramiirio](https://x.com/Ramiirio) · [Five-phase checklist](PLAN.md)

## Version 0.12.0

Desktop library, scoreboard and match list inspired by Sonora. Collapse the library with the upper-left button. Toggle the scoreboard beside Profile. Small windows use a compact menu. Rose replaces Sunrise. Expanded playback keeps the full window.

## Version 0.11.0

Watch adds ATP and WTA singles, UFC bouts, Big Bash, IPL, NCAA women’s volleyball and WNBA when scheduled by ESPN. Athlete events show contest details rather than team rosters. Feeds and portraits can be incomplete. No paid API is required.

## Version 0.10.0

Open Lineups to explore soccer formations, basketball starters and hockey position groups. Select a player for details. Placements are schematic. Full roster lists remain available.

## Version 0.9.0

Shared ESPN event and team imagery across Home, Watch, My Teams and match details. Portraits illustrate team leaders or starters. Clear sports cache in Settings. Feed availability varies and image rights are separate from access.

## Version 0.8.0

Home uses a dedicated lime and charcoal layout. Its carousel cycles every seven seconds through the next fixture for each favorite team, falling back to live games or the nearest kickoff. Select one of the five score cards for match details, stats, available lineups and channel options. Watch contains the full schedule. Profile and Settings are available from the navigation bar. Expanded playback hides the window strip.

Home requests match and team photography from ESPN’s public sports feeds at runtime. Photos may illustrate a team rather than the current game. Availability depends on feed coverage. When imagery is unavailable the app uses team logos. No photos are bundled.

## Version 0.7.0

Choose Sunrise, Olive, Espresso, Slate or OLED under Settings → Appearance. The selection is saved on this device. Resize from any edge or corner down to 320 × 260 logical pixels. Narrow windows use a page menu in place of the full navigation strip.

During playback move the pointer to reveal the controls. Drag the time bar to seek in the live buffer. Use the sliders icon for sources, tracks, hardware decoding and multiview. The back arrow keeps playback in the island while you browse. Double-click the picture to toggle fullscreen.

Windows builds use windres for GNU Rust or rc for MSVC to embed the app icon. Run the optional `--startup-check` diagnostic from a writable directory to record the time from app state creation to first dashboard layout, fixture and image counts, and pending refresh status. It exits automatically after about eight seconds.

## Version 0.6.0

Install the x64 MSI for your Windows user, or extract the portable ZIP to a writable folder and run SportsHub.exe. Keep libmpv-2.dll beside the executable. No Flutter or Dart installation is needed.

The installer creates a Start menu shortcut and installs under `%LOCALAPPDATA%\Programs\SportsHub`. Close SportsHub before upgrading. A newer MSI upgrades the same per-user installation. Profiles are stored beside the executable and left in place on uninstall. To move from portable to installed on the same Windows account, close both apps and copy the original profile directory into the new installation before first use. Keep a backup and never share the profile.

- Cached sports data loads off the UI thread. Priority team artwork is prefetched. Schedule refreshes skip recently fetched future or historical boards for up to 15 minutes. Manual refresh forces all selected boards.
- A saved source refreshes every three hours with delayed retries on failure. XMLTV and gzip XMLTV support a rolling day of listings. Current programmes advance every 15 seconds during use. A Windows-account-protected guide cache is reusable for 24 hours when the source matches. Large snapshots over 64 MiB skip persistence.
- Preferences use atomic replacement and a previous-version backup. Sports cache cleanup runs on startup with a 128 MiB target and 14-day age limit. Clear sports cache in Settings leaves credentials, guide snapshots and favorites intact.
- Settings checks the latest public GitHub release. Private repositories need a signed-in browser. Use Releases to obtain a published installer and run it manually. A source push alone does not publish a release.
- For packaging, use WiX 3.14.1 and run `installer/build.ps1 -WixBin <WiX tools directory> -Payload <portable directory> -Destination <output directory>` in PowerShell with the executable, DLL, README.md and LICENSE in the payload.

## Version 0.5.0

During playback, select **Controls** for audio and subtitle tracks, hardware decoding, timeshift and **+ Multiview**. The primary channel controls the buffer and track selectors. Add up to three extra channels. Each uses another provider connection, including while browsing or using PiP. Use Audio on a tile to switch sound, Remove to close it, or Stop to close all streams. Starting another primary channel resets the grid.

PiP opens the primary stream in a resizable always-on-top window. Close it or double-click the video to return. Hardware decoding defaults to automatic with software fallback. The displayed decoder identifies the active mode. Output composition still uses the libmpv software renderer.

Timeshift uses a temporary memory cache with a 96 MiB back buffer per player. Rewind depth depends on bitrate, keyframes and feed support. Switching tracks or channels can reset the buffer. Go live jumps to the latest buffered footage, which may lag the broadcast.

| Shortcut | Action |
| --- | --- |
| Space | Play or pause the primary channel |
| M | Toggle sound for the selected tile |
| P | Toggle picture-in-picture |
| F / Esc | Toggle or leave fullscreen |
| Left / Right | Seek 10 seconds in the buffer |
| L | Return to the buffered live edge |

## Version 0.4.0

Open Match details from the spotlight or right-click a poster. Overview links to each team profile. Select a squad member for player details and hover a recent result for the score. You can also open profiles by selecting a team in Standings.

Game stats compares the two teams. Lineups shows starters and substitutes or box-score participants, with expandable player statistics. Timeline shows key events or play-by-play. Live match tabs refresh every 30 seconds while open. Hide scores suppresses results, statistics and timelines. Rosters, player photos, events and form depend on coverage. Form uses up to five completed fixtures with numeric scores, newest first.

Added the English Championship, Eredivisie, Primeira Liga and Süper Lig. Existing league IDs are preserved.

## Version 0.3.0

Home now features a spotlight carousel. Follow a team with the star in the match panel or match details. Live and upcoming favorites take priority on Today, even beyond the three-day schedule when the provider lists later fixtures. Choose a different date to focus the carousel on that day. Use Details to inspect a match without starting playback. The interface uses layered translucent panels and gradients drawn by egui.

## First use

- Home loads scores from ESPN public endpoints for sixteen competitions. Click Refresh to reload the selected schedule, M3U channels and XMLTV listings. Feed availability and league coverage vary.
- In Settings select Xtream Codes. Enter your provider's server URL including the protocol and port, username and password, then choose Connect & save. The XMLTV guide loads automatically unless you supply a custom guide. Try HLS if your provider does not support MPEG-TS.
- Alternatively select M3U playlist and enter a URL or local file path plus an optional XMLTV guide. The app keeps both configurations with one active at a time. Switching takes effect after a successful connection.
- New logins and playlist URLs are protected with Windows DPAPI in profile/sources.bin. Do not share your profile folder. Use HTTPS where supported. HTTP connections transmit credentials unencrypted.
- Live TV lists channels with current guide matches. A click on a live or same-day match uses the best available channel match. Hold or right-click to choose a different source. Network names can be ambiguous.
- A future match opens its poster. Follow a team here or star it in Standings. My Teams includes upcoming fixtures where the schedule feed provides them.
- Video plays inside SportsHub. Browse or Back keeps a small live preview in the bottom island. Expand restores the video. Choose Fullscreen for a larger view and Esc to exit fullscreen.
- Use the quality dropdown to switch between matching provider feeds. Labels like HD and FHD come from channel names. SportsHub retries a failed stream once, then tries other qualities and up to ten matching channels. Use Retry after the last failure.
- Settings displays Xtream subscription status, expiration and connection counts where available. Reconnect refreshes the source and guide. M3U playlists have no standard subscription metadata.

## Source

The application code in src is Rust. Build with stable Rust on Windows x64 and a working native linker. With GNU Rust, include MinGW binutils on PATH. Run cargo test --locked and cargo build --release --locked. Supply a compatible Windows x64 libmpv-2.dll and copy it next to target/release/SportsHub-Rust.exe. The release executable is renamed SportsHub.exe for the portable package.

The Rust interface uses egui and eframe. The separately packaged external libmpv binary is from the existing local SportsHub Windows package. The Rust match policy was adapted from the earlier local Rust module. See Cargo.lock and LICENSE. This separate Windows implementation does not include the previous Flutter application, its complete provider catalog, recording, multiview, or mobile and TV builds.
