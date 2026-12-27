# SportsHub for Windows

© 2026 [@Ramiirio](https://x.com/Ramiirio) · [Five-phase checklist](PLAN.md)

Open windows/SportsHub.exe with libmpv-2.dll beside it. Keep this folder writable. The app creates its own profile folder beside the executable. No Flutter or Dart installation is needed.

## First use

- Home loads scores from ESPN public endpoints for twelve competitions. Click Refresh to reload the selected schedule, M3U channels and XMLTV listings. Feed availability and league coverage vary.
- In Settings select Xtream Codes. Enter your provider's server URL including the protocol and port, username and password, then choose Connect & save. The XMLTV guide loads automatically unless you supply a custom guide. Try HLS if your provider does not support MPEG-TS.
- Alternatively select M3U playlist and enter a URL or local file path plus an optional XMLTV guide. The app keeps both configurations with one active at a time. Switching takes effect after a successful connection.
- New logins and playlist URLs are protected with Windows DPAPI in profile/sources.bin. Do not share your profile folder. Use HTTPS where supported. HTTP connections transmit credentials unencrypted.
- Live TV lists channels with current guide matches. A click on a live or same-day match uses the best available channel match. Hold or right-click to choose a different source. Network names can be ambiguous.
- A future match opens its poster. Follow a team here or star it in Standings. My Teams includes upcoming fixtures where the schedule feed provides them. Reminders work while the app is open.
- Live video opens in its own window. Space pauses, F toggles fullscreen. Use Stop in the main app to stop the stream.

## Source

The application code in src is Rust. Build with stable Rust on Windows x64 and a working native linker. With GNU Rust, include MinGW binutils on PATH. Run cargo test --locked and cargo build --release --locked. Supply a compatible Windows x64 libmpv-2.dll and copy it next to target/release/SportsHub-Rust.exe. The release executable is renamed SportsHub.exe for the portable package.

The Rust interface uses egui and eframe. The separately packaged external libmpv binary is from the existing local SportsHub Windows package. The Rust match policy was adapted from the earlier local Rust module. See Cargo.lock and LICENSE. This separate Windows implementation does not include the previous Flutter application, its complete provider catalog, recording, multiview, integrated video preview, or mobile and TV builds.
