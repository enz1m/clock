#![forbid(unsafe_code)]
mod about;
mod activity;
mod alarm_view;
mod alarms;
mod app;
mod dial;
mod i18n;
mod integration;
mod model;
mod storage;
#[cfg(test)]
mod tests;
mod view;
mod wake;
mod zones;

const APP_ID: &str = "dev.enzim.Clock";

fn main() -> iced::Result {
    use enzui_widgets::{
        app_shell::{DesktopApplicationIdentity, ShellLayout},
        single_instance::{InstanceStart, SingleInstance},
    };
    let mut dark = None;
    let mut reduced = false;
    let mut local = true;
    let mut background = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--standalone" => local = false,
            "--light" => dark = Some(false),
            "--dark" => dark = Some(true),
            "--reduce-motion" => reduced = true,
            "--check-local" => {
                integration::diagnose();
                return Ok(());
            }
            "--export-agent-manifest" => {
                use std::io::Write;
                let bytes = enzui_agent::center::installed::manifest(
                    &integration::registry(),
                    integration::metadata(),
                )
                .expect("valid Clock tool catalog");
                std::io::stdout().write_all(&bytes).expect("write catalog");
                return Ok(());
            }
            "--agent-background" => {
                background = true;
            }
            "--check" => {
                let now = model::Sample::now();
                let here = now.utc.to_zoned(jiff::tz::TimeZone::system());
                println!(
                    "{}",
                    i18n::check_ready(
                        env!("CARGO_PKG_VERSION"),
                        zones::catalog().len(),
                        &zones::clock(&here, false),
                        &zones::offset(&here),
                    )
                );
                return Ok(());
            }
            "--version" => {
                println!("enzim-clock {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "{}",
                    i18n::tr(
                        "Usage: enzim-clock [--light | --dark] [--reduce-motion] [--standalone] [--check | --check-local | --version]"
                    )
                );
                return Ok(());
            }
            _ => {
                eprintln!("{}", i18n::tr("Unknown option. Use enzim-clock --help."));
                std::process::exit(2)
            }
        }
    }
    let mut owner = match SingleInstance::start(APP_ID) {
        InstanceStart::Forwarded => return Ok(()),
        InstanceStart::Owner(o, _) => Some(o),
    };
    let presented = if background {
        match integration::run_background(owner.take().expect("owned instance")) {
            Ok(Some(app)) => Some(app),
            Ok(None) => return Ok(()),
            Err(error) => {
                eprintln!("enzim-clock: background mode: {error}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let boot = std::sync::Mutex::new(Some((owner, presented)));
    // Avoid winit's event-loop panic on a genuinely headless invocation.
    let has_env = |k: &str| std::env::var_os(k).is_some_and(|s| !s.is_empty());
    if !(has_env("WAYLAND_DISPLAY")
        || has_env("WAYLAND_SOCKET")
        || (cfg!(feature = "x11") && has_env("DISPLAY")))
    {
        eprintln!(
            "{}",
            i18n::tr(
                "Clock needs a graphical session. Run enzim-clock --check for a headless self-check."
            )
        );
        std::process::exit(1);
    }
    let id = DesktopApplicationIdentity::new(APP_ID).expect("valid Clock identity");
    let window = id.apply_to_window_settings(iced::window::Settings {
        size: app::DEFAULT_SIZE,
        min_size: Some(app::MIN_SIZE),
        exit_on_close_request: false,
        ..id.window_settings(ShellLayout::TitlebarContent)
    });
    enzui_widgets::app_setup::run_with_services(
        iced::application(
            move || {
                let (inst, pres) = boot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                    .unwrap_or((None, None));
                if let Some(app) = pres {
                    return (app, iced::Task::none());
                }
                let instance = inst.unwrap_or_else(SingleInstance::standalone);
                app::Clock::new(instance, dark, reduced, local)
            },
            app::Clock::update,
            view::root,
        )
        .title(|_: &app::Clock| i18n::tr("Clock"))
        .theme(app::Clock::theme)
        .subscription(app::Clock::subscription)
        .window(window),
        enzui_widgets::app_setup::AppServices::default().localizer(i18n::from_environment()),
    )
}
