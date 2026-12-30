<p align="center">
  <img src="assets/marks/solar-flare.png" width="96" alt="">
</p>
<h1 align="center">SportsHub</h1>
<p align="center">Live scores, upcoming games and your own TV streams in one Windows app.</p>
<p align="center">
  <strong><a href="https://github.com/RaminAmiri/SportsHub/releases/latest">Download for Windows x64</a></strong>
  &nbsp; · &nbsp; <a href="#get-started">Get started</a>
  &nbsp; · &nbsp; <a href="https://github.com/RaminAmiri/SportsHub/issues">Report an issue</a>
</p>

![Matches showing Chicago vs Atlanta at halftime, live scores and tonight’s schedule](docs/screenshots/matches.png)

## Follow game day

**Matches** puts live games first. Swipe through the featured matchups or pick a date to browse by league. Between games, the banner shows what’s coming up. After the last whistle, it shows recent results.

**My Teams** brings your favourites together across sports. Follow the Canadiens, Lakers and Real Madrid on one screen, or choose a team to see just its schedule. Watching a replay later? Turn on **Hide scores** in General.

| My Teams | Appearance |
| :--- | :--- |
| [![Favourite teams and their upcoming matches](docs/screenshots/teams.png)](docs/screenshots/teams.png) | [![Theme, logo and ambient colour choices with a live preview](docs/screenshots/appearance.png)](docs/screenshots/appearance.png) |
| Switch between teams without changing leagues. | Preview five themes, team colours and ten app icons. |

## Get started

1. Download the **x64 MSI** from the [latest release](https://github.com/RaminAmiri/SportsHub/releases/latest), run the installer and open SportsHub.
2. Open **Settings → Sports & leagues**. Choose your competitions and drag them into the order you want on Matches.
3. Go to **My Teams → Edit teams**, choose a sport, search for a team and click the star. Select **Done** to save.

### Watch live

Scores and schedules work without a TV subscription. SportsHub includes no channels or subscriptions. To watch, use a provider you’re authorised to access.

Open **Settings → IPTV & guide** and connect with **Xtream Codes** or an **M3U playlist**. You can also add XMLTV guides. Select **Watch live** on a live match to open the player. Switch sources, choose available audio or subtitles, or use picture-in-picture while you work.

Fixture coverage varies by competition. Stream availability depends on your provider.

<details>
<summary><strong>Build from source</strong></summary>

On Windows x64, install stable Rust and a native linker. For GNU Rust, include MinGW binutils on your PATH.

```sh
cargo test --locked
cargo build --release --locked
```

For playback, place a compatible Windows x64 `libmpv-2.dll` beside `target/release/SportsHub-Rust.exe`. The [installer preparation script](installer/prepare.ps1) lists the packaged library and its checksum.

</details>

---

Built with Rust, egui and libmpv. [GPLv3](LICENSE) · © 2026 [@Ramiirio](https://x.com/Ramiirio)
