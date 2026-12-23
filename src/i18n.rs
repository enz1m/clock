use enzui_core::localization::{self, CatalogBuilder, Localizer};

include!(concat!(env!("OUT_DIR"), "/embedded_locales.rs"));

pub(crate) fn from_environment() -> Localizer {
    let mut catalog = CatalogBuilder::new();
    for (locale, source) in EMBEDDED_LOCALES {
        if locale == "en-US" {
            catalog
                .add_resource(locale, source)
                .expect("valid English catalog");
        } else if let Err(error) = catalog.add_resource(locale, source) {
            eprintln!("warning: skipping invalid locale {locale:?}: {error}");
        }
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
        "Alarms" => "clock-alarms",
        "Add an alarm" => "clock-add-alarm",
        "New alarm" => "clock-new-alarm",
        "Edit alarm" => "clock-edit-alarm",
        "Delete alarm" => "clock-delete-alarm",
        "No alarms" => "clock-no-alarms",
        "Add one to be woken up or reminded." => "clock-add-alarm-hint",
        "Alarms ring while you’re signed in and the computer is awake." => "clock-alarms-awake",
        "Sound is muted, so you won’t hear alarms." => "clock-alarms-muted",
        "The change could not be saved. Try again." => "clock-alarm-not-saved",
        "Once" => "clock-once",
        "Every day" => "clock-every-day",
        "Weekdays" => "clock-weekdays",
        "Weekends" => "clock-weekends",
        "Repeats" => "clock-repeats",
        "Time" => "clock-time",
        "Label" => "clock-label",
        "Sound" => "clock-sound",
        "Save" => "clock-save",
        "Alarm" => "clock-alarm",
        "Ringtone" => "clock-ringtone",
        "Bell" => "clock-bell",
        "Chime" => "clock-chime",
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

pub(crate) fn snoozed_until(time: &str) -> String {
    with(
        "clock-snoozed-until",
        &localization::Arguments::from_iter([("time", time)]),
    )
}

pub(crate) fn time_example(time: &str) -> String {
    with(
        "clock-time-example",
        &localization::Arguments::from_iter([("time", time)]),
    )
}

pub(crate) struct Day {
    /// Counts from Monday.
    pub index: usize,
    pub name: String,
    pub short: String,
    pub narrow: String,
}

/// The days of the week from the first one of the user's region.
pub(crate) fn weekdays() -> [Day; 7] {
    use enzui_core::{
        calendar_semantics::CalendarLabels, civil_date::Weekday,
        localization::LocalizedCalendarLabels,
    };
    current().scope(|| {
        let first = localization::current()
            .locale_for(localization::LocaleCategory::Time)
            .first_weekday()
            .unwrap_or(Weekday::Monday);
        std::array::from_fn(|n| {
            let day = Weekday::from_index(first.index() + n);
            Day {
                index: day.index(),
                name: LocalizedCalendarLabels.weekday_name(day),
                short: LocalizedCalendarLabels.weekday_short(day),
                narrow: LocalizedCalendarLabels.weekday_narrow(day),
            }
        })
    })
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
            "{} {}",
            LocalizedCalendarLabels.weekday_short(date.weekday()),
            month_day(date)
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
            "{}, {}",
            LocalizedCalendarLabels.weekday_short(date.weekday()),
            month_day(date)
        )
    })
}

/// The day and month in the order of the user's region.
fn month_day(date: enzui_core::civil_date::Date) -> String {
    use enzui_core::{calendar_semantics::CalendarLabels, localization::LocalizedCalendarLabels};
    localization::current()
        .locale_for(localization::LocaleCategory::Time)
        .format_month_day(date)
        .unwrap_or_else(|_| {
            format!(
                "{} {}",
                date.day(),
                LocalizedCalendarLabels.month_short(date.month())
            )
        })
}

/// Whether the user's region or desktop shows 12-hour times.
pub(crate) fn twelve_hours() -> bool {
    current().scope(|| {
        localization::current()
            .locale_for(localization::LocaleCategory::Time)
            .hour_cycle()
            .is_ok_and(|cycle| {
                !matches!(
                    cycle,
                    enzui_core::time_of_day::HourCycle::H23
                        | enzui_core::time_of_day::HourCycle::H24
                )
            })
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
