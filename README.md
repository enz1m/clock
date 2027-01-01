# Clock

Follow local time around the world, time laps with the stopwatch and run a countdown alongside both.

[Clock guide](https://enzim.dev/docs/apps/clock)

<table>
  <tr>
    <td align="center"><a href="docs/screenshots/window-light.png"><img src="docs/screenshots/window-light.png" width="260" alt="Clock with a timer, light"></a><br><sub>Light</sub></td>
    <td align="center"><a href="docs/screenshots/window-dark.png"><img src="docs/screenshots/window-dark.png" width="260" alt="Clock with a timer, dark"></a><br><sub>Dark</sub></td>
    <td align="center"><a href="docs/screenshots/stopwatch.png"><img src="docs/screenshots/stopwatch.png" width="260" alt="Clock: stopwatch with lap times"></a><br><sub>Stopwatch with lap times</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td align="center"><a href="docs/screenshots/desktop-folds.webp"><img src="docs/screenshots/desktop-folds.webp" width="390" alt="Clock beside Weather"></a><br><sub>Clock beside Weather</sub></td>
    <td align="center"><a href="docs/screenshots/desktop-terracotta.webp"><img src="docs/screenshots/desktop-terracotta.webp" width="390" alt="Clock beside Weather, terracotta colours"></a><br><sub>Clock beside Weather, terracotta colours</sub></td>
  </tr>
</table>

Click a screenshot to enlarge. The screenshots show example data.

## Install

With the [enzim Apps remote](https://flatpak.enzim.dev/) configured, run `flatpak install enzim dev.enzim.Clock`.

## Privacy and permissions

Cities, preferences and timer state stay on this computer. The desktop can display an active timer and send a notification when it ends.

On enzimOS the desktop keeps the alarms and the running timer and rings them, also while Clock is closed. They ring while you are signed in and the computer is awake. One that came due during sleep rings if it is at most 10 minutes late and is shown as missed otherwise. A ringing alarm can be snoozed for 10 minutes and stops by itself after 10.

Other desktops have no Alarms page. There, closing the window during a countdown minimizes it, and a stopped Clock cannot send alerts. Elapsed time includes sleep, and running timers account for it when you reopen Clock.

## Build and run

Install Rust through rustup, a C compiler, pkg-config, Wayland development libraries, libxkbcommon and fonts. Native desktop alerts use notify-send.

```sh
cargo run --locked
cargo run --locked -- --check
```

See [Contributing](CONTRIBUTING.md) for checks and [the changelog](CHANGELOG.md) for releases.

## Community

Questions, ideas or something to show? Join the [enzimOS forum](https://forum.enzim.dev).

## License

[MIT](LICENSE)
