use enzui_core::localization::{self, CatalogBuilder, Localizer};

pub(crate) fn from_environment() -> Localizer {
    let mut catalog = CatalogBuilder::new();
    for (locale, source) in [
        ("en-US", include_str!("../assets/locales/en-US.ftl")),
        ("ar", include_str!("../assets/locales/ar.ftl")),
        ("de", include_str!("../assets/locales/de.ftl")),
        ("es", include_str!("../assets/locales/es.ftl")),
        ("fr", include_str!("../assets/locales/fr.ftl")),
        ("hu", include_str!("../assets/locales/hu.ftl")),
        ("it", include_str!("../assets/locales/it.ftl")),
        ("nl", include_str!("../assets/locales/nl.ftl")),
        ("pl", include_str!("../assets/locales/pl.ftl")),
        ("pt-BR", include_str!("../assets/locales/pt-BR.ftl")),
        ("sv", include_str!("../assets/locales/sv.ftl")),
    ] {
        catalog
            .add_resource(locale, source)
            .expect("valid embedded clock catalog");
    }
    Localizer::new(
        catalog.build(),
        localization::preferred_locales(),
        localization::Locale::default(),
    )
}

fn current() -> Localizer {
    localization::scoped().unwrap_or_else(from_environment)
}

pub(crate) fn variant_string(source: &str) -> String {
    tr(source)
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace(['\r', '\n'], " ")
}

fn with(key: &str, arguments: &localization::Arguments<'_>) -> String {
    current().text_with(key, arguments)
}

pub(crate) fn tr(source: &str) -> String {
    let key = match source {
        "Clock" => "clock-app",
        "Use 24-hour time" => "clock-use-24-hour",
        "Use 12-hour time" => "clock-use-12-hour",
        "Follow system motion" => "clock-follow-system-motion",
        "Reduce motion" => "clock-reduce-motion",
        "Keyboard shortcuts" => "clock-keyboard-shortcuts",
        "Clock view" => "clock-view",
        "Navigation" => "clock-navigation",
        "Window" => "clock-window",
        "Local" => "clock-local",
        "World" => "clock-world",
        "Stopwatch" => "clock-stopwatch",
        "Timer" => "clock-timer",
        "Session only · saved settings unavailable" => "clock-session-only",
        "Time’s up · View timer" => "clock-time-up-view",
        "Local time" => "clock-local-time",
        "Cities" => "clock-cities",
        "Edit cities" => "clock-edit-cities",
        "Done" => "clock-done",
        "Edit" => "clock-edit",
        "Add" => "clock-add",
        "Add a city" => "clock-add-city",
        "Your world clocks" => "clock-your-world-clocks",
        "Add a city to compare local times." => "clock-add-city-compare",
        "Time zone unavailable" => "clock-time-zone-unavailable",
        "Move up" => "clock-move-up",
        "Move down" => "clock-move-down",
        "Remove" => "clock-remove",
        "Add matching city" => "clock-add-matching-city",
        "City or time zone" => "clock-city-or-time-zone",
        "Search by city or IANA time zone" => "clock-search-by-city",
        "Cancel" => "clock-cancel",
        "Remove a city first. You can keep up to 32." => "clock-remove-city-first",
        "No matching time zones" => "clock-no-matching-time-zones",
        "Added" => "clock-added",
        "Full" => "clock-full",
        "Choose a city below or keep typing." => "clock-choose-city",
        "That time zone is already shown." => "clock-zone-already-shown",
        "Lap limit" => "clock-lap-limit",
        "Running" => "clock-running",
        "Paused" => "clock-paused",
        "Start" => "clock-start",
        "Resume" => "clock-resume",
        "Pause" => "clock-pause",
        "Lap" => "clock-lap",
        "Reset" => "clock-reset",
        "Press Lap to mark a split." => "clock-press-lap",
        "Lap times appear here." => "clock-lap-times-appear",
        "Split" => "clock-split",
        "Total" => "clock-total",
        "Ends" => "clock-ends",
        "Finished" => "clock-finished",
        "Duration" => "clock-duration",
        "Remaining" => "clock-remaining",
        "Close to minimize" => "clock-close-to-minimize",
        "Time’s up" => "clock-time-up",
        "Hours" => "clock-hours",
        "Minutes" => "clock-minutes",
        "Seconds" => "clock-seconds",
        "+1 minute" => "clock-add-minute",
        "Repeat" => "clock-repeat",
        "Mark a stopwatch lap" => "clock-mark-stopwatch-lap",
        "Start or pause" => "clock-start-pause",
        "Reset when stopped" => "clock-reset-stopped",
        "Close / minimize" => "clock-close-minimize",
        "Go back" => "clock-go-back",
        "AM" => "clock-am",
        "PM" => "clock-pm",
        "Today" => "clock-today",
        "Tomorrow" => "clock-tomorrow",
        "Yesterday" => "clock-yesterday",
        "Use up to two digits per field." => "clock-two-digits",
        "Enter a number." => "clock-enter-number",
        "Minutes and seconds must be 0–59." => "clock-minutes-seconds-range",
        "Set at least one second." => "clock-set-one-second",
        "Timer finished" => "clock-timer-finished",
        "Time’s up." => "clock-time-up-sentence",
        "Usage: enzim-clock [--light | --dark] [--reduce-motion] [--standalone] [--check | --check-local | --version]" => {
            "clock-cli-usage"
        }
        "Unknown option. Use enzim-clock --help." => "clock-cli-unknown-option",
        "Clock needs a graphical session. Run enzim-clock --check for a headless self-check." => {
            "clock-cli-graphical-session"
        }
        "Clock: local prerequisites only (metadata; no handshake)." => {
            "clock-cli-local-prerequisites"
        }
        "Expected 1 to 359999 whole seconds." => "clock-center-invalid-seconds",
        "Finish or reset the current timer in Clock first." => "clock-center-busy",
        "Timer identity unavailable." => "clock-center-identity-unavailable",
        "No matching timer for this caller." => "clock-center-not-found",
        other => return other.to_owned(),
    };
    let translated = current().text(key);
    if translated == key {
        source.to_owned()
    } else {
        translated
    }
}

pub(crate) fn set_minutes(minutes: u64) -> String {
    with(
        "clock-set-minutes",
        &localization::Arguments::from_iter([("count", minutes)]),
    )
}

pub(crate) fn minutes(minutes: u64) -> String {
    with(
        "clock-minutes-short",
        &localization::Arguments::from_iter([("count", minutes)]),
    )
}

pub(crate) fn add_city(city: &str) -> String {
    with(
        "clock-add-named-city",
        &localization::Arguments::from_iter([("city", city)]),
    )
}

pub(crate) fn ends(time: &str) -> String {
    with(
        "clock-ends-at",
        &localization::Arguments::from_iter([("time", time)]),
    )
}

pub(crate) fn next_lap(number: usize) -> String {
    with(
        "clock-next-lap",
        &localization::Arguments::from_iter([("count", number)]),
    )
}

pub(crate) fn weekday_day(date: jiff::civil::Date) -> String {
    let Some(date) = display_date(date) else {
        return date.to_string();
    };
    current().scope(|| {
        use enzui_core::{
            calendar_semantics::CalendarLabels, localization::LocalizedCalendarLabels,
        };
        format!(
            "{} {} {}",
            LocalizedCalendarLabels.weekday_short(date.weekday()),
            date.day(),
            LocalizedCalendarLabels.month_short(date.month())
        )
    })
}

pub(crate) fn short_date(date: jiff::civil::Date) -> String {
    let Some(date) = display_date(date) else {
        return date.to_string();
    };
    current().scope(|| {
        use enzui_core::{
            calendar_semantics::CalendarLabels, localization::LocalizedCalendarLabels,
        };
        format!(
            "{}, {} {}",
            LocalizedCalendarLabels.weekday_short(date.weekday()),
            date.day(),
            LocalizedCalendarLabels.month_short(date.month())
        )
    })
}

fn display_date(date: jiff::civil::Date) -> Option<enzui_core::civil_date::Date> {
    enzui_core::civil_date::Date::new(
        i32::from(date.year()),
        u32::from(date.month() as u8),
        u32::from(date.day() as u8),
    )
}

pub(crate) fn lap_number(number: usize) -> String {
    with(
        "clock-lap-number",
        &localization::Arguments::from_iter([("count", number)]),
    )
}

pub(crate) fn best_lap(number: usize) -> String {
    with(
        "clock-best-lap",
        &localization::Arguments::from_iter([("count", number)]),
    )
}

pub(crate) fn day_period(am: bool) -> String {
    tr(if am { "AM" } else { "PM" })
}

pub(crate) fn clock_time(hour: i8, minute: i8, twelve: bool) -> String {
    if twelve {
        format!(
            "{}:{:02} {}",
            (hour + 11) % 12 + 1,
            minute,
            day_period(hour < 12)
        )
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

pub(crate) fn check_ready(version: &str, zones: usize, time: &str, offset: &str) -> String {
    let mut arguments = localization::Arguments::new();
    arguments.set("version", version);
    arguments.set("zones", zones.to_string());
    arguments.set("time", time);
    arguments.set("offset", offset);
    with("clock-cli-check-ready", &arguments)
}

pub(crate) fn diagnose(center: bool, activity: bool) -> String {
    let mut arguments = localization::Arguments::new();
    arguments.set(
        "local_prerequisites",
        tr("Clock: local prerequisites only (metadata; no handshake)."),
    );
    arguments.set("center", if center { "true" } else { "false" });
    arguments.set("activity", if activity { "true" } else { "false" });
    with("clock-cli-diagnose", &arguments)
}

pub(crate) fn relation(relation: &str) -> String {
    tr(relation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use enzui_core::localization::{Locale, coverage};

    #[test]
    fn catalogs_cover_every_message_and_resolve_translations() {
        let english = include_str!("../assets/locales/en-US.ftl");
        for (locale, source) in [
            ("ar", include_str!("../assets/locales/ar.ftl")),
            ("de", include_str!("../assets/locales/de.ftl")),
            ("es", include_str!("../assets/locales/es.ftl")),
            ("fr", include_str!("../assets/locales/fr.ftl")),
            ("hu", include_str!("../assets/locales/hu.ftl")),
            ("it", include_str!("../assets/locales/it.ftl")),
            ("nl", include_str!("../assets/locales/nl.ftl")),
            ("pl", include_str!("../assets/locales/pl.ftl")),
            ("pt-BR", include_str!("../assets/locales/pt-BR.ftl")),
            ("sv", include_str!("../assets/locales/sv.ftl")),
        ] {
            let report =
                coverage(english, source).unwrap_or_else(|error| panic!("{locale}: {error}"));
            assert!(report.is_complete(), "{locale}: {report:?}");
        }
        let localizer = from_environment();
        localizer.select(vec!["de-DE".parse::<Locale>().unwrap()]);
        localizer.scope(|| {
            assert_eq!(tr("Done"), "Fertig");
            assert_eq!(tr("Clock"), "Uhr");
            assert_eq!(tr("Start"), "Start");
            assert_eq!(set_minutes(1), "\u{2068}1\u{2069} Minute einstellen");
            assert_eq!(set_minutes(5), "\u{2068}5\u{2069} Minuten einstellen");
            assert_eq!(add_city("Berlin"), "\u{2068}Berlin\u{2069} hinzufügen");
            assert_eq!(next_lap(1), "01");
            assert_eq!(relation("Tomorrow"), "Morgen");
            assert_eq!(
                tr("Expected 1 to 359999 whole seconds."),
                "1 bis 359999 ganze Sekunden erwartet."
            );
            assert_eq!(
                tr("No matching timer for this caller."),
                "Kein passender Timer für diesen Aufrufer."
            );
            assert!(check_ready("1", 3, "12:00", "UTC").contains("Weltzeitzonen"));
            let diagnostic = diagnose(true, false);
            assert!(
                diagnostic.contains("lokale Voraussetzungen"),
                "{diagnostic:?}"
            );
            assert!(diagnostic.contains("true") && diagnostic.contains("false"));
        });
        assert_eq!(relation("Tomorrow"), "Tomorrow");
    }
}
