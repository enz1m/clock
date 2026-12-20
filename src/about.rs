use enzui_widgets::about_dialog::AppAbout;

pub(crate) const INFO: AppAbout = AppAbout {
    name: "Clock",
    icon: include_bytes!("../assets/clock.svg"),
    description: "Check world times, set a timer or use the stopwatch.",
    version: env!("CARGO_PKG_VERSION"),
    license: env!("CARGO_PKG_LICENSE"),
    repository: env!("CARGO_PKG_REPOSITORY"),
};
