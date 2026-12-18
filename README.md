# Clock

Follow local time around the world, time laps with the stopwatch and run a countdown alongside both.

[Clock guide](https://enzim.dev/docs/apps/clock)

<img src="docs/screenshots/light.png" width="300" alt="World clocks in light mode"> <img src="docs/screenshots/dark.png" width="300" alt="World clocks in dark mode">

## Install

With the [enzim Apps remote](https://flatpak.enzim.dev/) configured, run `flatpak install enzim dev.enzim.Clock`.

## Privacy and permissions

Cities, preferences and timer state stay on this computer. The desktop can display an active timer and send a notification when it ends.

Closing the window during a countdown minimizes it. Pause or reset the timer before quitting. Elapsed time includes sleep. A sleeping computer stays asleep and delivers any overdue alert on resume. A stopped process cannot send alerts. Running timers account for elapsed time when you reopen Clock. Clock has no scheduled alarms.

## Build and run

Install Rust through rustup, a C compiler, pkg-config, Wayland development libraries, libxkbcommon and fonts. Native desktop alerts use notify-send.

```sh
cargo run --locked
cargo run --locked -- --check
```

See [Contributing](CONTRIBUTING.md) for checks and [the changelog](CHANGELOG.md) for releases.

## License

[MIT](LICENSE)
