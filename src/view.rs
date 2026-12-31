//! A shared enzUI shell with three purpose-built views.
use crate::{
    app::{Clock, Msg, Sheet},
    dial::Dial,
    i18n::{self, tr},
    model::*,
    zones,
};
use enzui_widgets::{
    action_bar::ActionItem,
    app_shell::{ShellLayout, ShellTokens, enz_app_shell},
    button::{ButtonKind as Kind, ButtonSize, enz_button},
    icon::{IconTone, enz_icon},
    list_row_surface::enz_list_row_surface,
    scroll_view::enz_scroll_view,
    shortcut_list::ShortcutEntry,
    shortcuts_dialog::enz_shortcuts_dialog,
    text_field::{TextFieldSize, enz_text_field_owned},
    theme_lookup::palette,
    title_bar::enz_title_bar,
    toolbar_icon::enz_toolbar_icon,
    view_switcher::{SwitcherPage, enz_view_switcher},
};
use iced::advanced::widget::Id;
use iced::widget::{Space, canvas, column, container, row, rule, stack, text};
use iced::{Alignment, Element, Fill, Font, Length, font};
pub(crate) type El<'a> = Element<'a, Msg>;
/// A text size of this app at the desktop text size.
pub(crate) fn px(size: f32) -> f32 {
    enzui_theme::text_scale::effective().apply_px(size)
}
pub(crate) fn title<'a>(s: impl Into<String>, size: f32) -> El<'a> {
    text(s.into())
        .size(px(size))
        .font(Font {
            weight: font::Weight::Semibold,
            ..Font::default()
        })
        .wrapping(text::Wrapping::None)
        .ellipsis(text::Ellipsis::End)
        .into()
}
pub(crate) fn sub<'a>(s: impl Into<String>) -> El<'a> {
    text(s.into())
        .size(px(12.))
        .style(|t| text::Style {
            color: Some(palette(t).text_muted),
        })
        .into()
}
pub(crate) fn digits<'a>(s: impl Into<String>, size: f32) -> El<'a> {
    text(s.into())
        .size(size)
        .wrapping(text::Wrapping::None)
        .font(Font {
            weight: font::Weight::Medium,
            numeric: font::Numeric::Tabular,
            ..Font::default()
        })
        .into()
}
fn bar<'a>(s: impl Into<String>, id: &'static str, msg: Msg, primary: bool) -> El<'a> {
    enz_button(s.into(), msg)
        .id(Id::new(id))
        .size(ButtonSize::Xl)
        .fill_width(true)
        .kind(if primary { Kind::Accent } else { Kind::Primary })
        .into_element()
}
pub(crate) fn link<'a>(s: impl Into<String>, id: &'static str, msg: Msg) -> El<'a> {
    enz_button(s.into(), msg)
        .kind(Kind::Ghost)
        .size(ButtonSize::Lg)
        .id(Id::new(id))
        .into_element()
}
fn panel<'a>(content: impl Into<El<'a>>) -> El<'a> {
    container(content)
        .width(Fill)
        .padding([10., 12.])
        .style(|t| container::Style {
            background: Some(palette(t).surface.into()),
            border: iced::border::rounded(15.),
            ..Default::default()
        })
        .into()
}
fn field<'a>(a: &Clock) -> El<'a> {
    let entries = [
        ("world", tr("World"), "globe"),
        ("stopwatch", tr("Stopwatch"), "timer"),
        ("timer", tr("Timer"), "hourglass"),
        ("alarms", tr("Alarms"), "alarm-clock"),
    ];
    let tabs = a.tabs();
    let pages = tabs
        .iter()
        .map(|&tab| &entries[tab])
        .map(|(id, label, icon)| {
            let p = SwitcherPage::new(*id, label.clone());
            if a.window.width >= if tabs.len() > 3 { 500. } else { 386. } {
                p.with_icon(*icon)
            } else {
                p
            }
        })
        .collect();
    let sw = enz_view_switcher(
        pages,
        tabs.iter().position(|tab| *tab == a.tab).unwrap_or(0),
        |index| Msg::Tab(tabs[index]),
    )
    .tab_id_prefix("clock-sections")
    .size(TextFieldSize::Sm)
    .stretch(true)
    .aria_label(tr("Clock view"));
    container(container(sw).width(Length::Fill.max(552.)))
        .padding([0, 9])
        .center_x(Fill)
        .into()
}
pub fn root(a: &Clock) -> El<'_> {
    crate::about::INFO.host(a.about_open, main_view(a), Msg::AppAbout)
}
fn main_view(a: &Clock) -> El<'_> {
    enz_app_shell(move || body(a))
        .layout(ShellLayout::TitlebarContent)
        .tokens(
            ShellTokens::default()
                .gap(0.)
                .subtitlebar_height(enzui_theme::text_scale::ui_px(40.)),
        )
        .titlebar(move || {
            let items = vec![
                ActionItem::icon(
                    "clock.format",
                    "clock",
                    if a.twelve {
                        tr("Use 24-hour time")
                    } else {
                        tr("Use 12-hour time")
                    },
                    Msg::Twelve,
                ),
                ActionItem::icon(
                    "clock.motion",
                    "timer-reset",
                    if a.reduced {
                        tr("Follow system motion")
                    } else {
                        tr("Reduce motion")
                    },
                    Msg::Reduce,
                ),
                ActionItem::icon(
                    "clock.help",
                    "keyboard",
                    tr("Keyboard shortcuts"),
                    Msg::Help,
                ),
                crate::about::INFO.action(Msg::AppAbout(
                    enzui_widgets::about_dialog::AboutAction::Show,
                )),
            ];
            enz_title_bar()
                .title(tr("Clock"))
                .actions(items, Msg::Menu)
                .action_inline_limit(0)
                .overflow_open(a.menu)
                .action_dismiss(Msg::HideMenu)
                .action_menu_id_prefix("clock-menu")
                .action_overflow_trigger_id(Id::new("clock-overflow"))
                .id("clock-titlebar")
                .into_element()
        })
        .subtitlebar(move || field(a))
        .on_close(Msg::Close)
        .on_window_gesture(Msg::Window)
        .into_element()
}
const PAGE_WIDTH: f32 = 1050.;
// Past the maximum page width, columns take a fixed width so the group stays centered.
fn roomy(a: &Clock) -> bool {
    a.window.width >= PAGE_WIDTH + 30.
}
fn body(a: &Clock) -> El<'_> {
    let mut rows = column![].spacing(8).width(Fill).height(Fill);
    if a.store_warning {
        rows = rows.push(sub(tr("Session only · saved settings unavailable")))
    }
    if a.timer.phase == Phase::Done && (a.tab != 2 || a.sheet != Sheet::Main) {
        rows = rows.push(
            enz_button(tr("Time’s up · View timer"), Msg::Tab(2))
                .kind(Kind::Accent)
                .size(ButtonSize::Lg)
                .fill_width(true)
                .icon("alarm-clock")
                .id(Id::new("finished-banner"))
                .into_element(),
        )
    }
    let main = match a.sheet {
        Sheet::Search => picker(a),
        Sheet::Edit => cities(a, true),
        Sheet::Help => help(a),
        Sheet::Alarm => crate::alarm_view::editor(a),
        Sheet::Main => match a.tab {
            0 => world(a),
            1 => watch(a),
            crate::alarms::TAB => crate::alarm_view::page(a),
            _ => timer(a),
        },
    };
    rows = rows.push(main);
    container(
        container(rows)
            .width(Length::Fill.max(PAGE_WIDTH))
            .height(Fill),
    )
    .padding([10., if a.window.width < 360. { 10. } else { 15. }])
    .center_x(Fill)
    .height(Fill)
    .into()
}
fn hero(a: &Clock, wide: bool) -> El<'_> {
    let t = a.now.utc.to_zoned(a.local.clone());
    let cap = a
        .local
        .iana_name()
        .map(|id| format!("{} · {}", tr("Local"), zones::city(id)))
        .unwrap_or_else(|| tr("Local time"));
    let compact = a.window.height < 500. || a.window.width < 365.;
    let date = format!("{}  ·  {}", i18n::short_date(t.date()), zones::offset(&t));
    let size = if wide {
        (a.window.height * 0.36).clamp(126., 268.)
    } else if compact {
        82.
    } else {
        112.
    };
    let motion = a.themes.theme().motion;
    let face = Dial::face(
        &t,
        false,
        size,
        if a.reduce() {
            0.
        } else {
            motion.secs(enzui_theme::MotionToken::Fast)
        },
    );
    let clock = zones::clock(&t, a.twelve);
    let head = title(cap, 14.);
    let num = digits(
        clock,
        px(match (wide, a.twelve, compact) {
            (true, true, _) => 44.,
            (true, false, _) => 56.,
            (false, true, true) => 29.,
            (false, true, false) => 39.,
            (false, false, true) => 39.,
            _ => 49.,
        }),
    );
    let date = sub(date);
    let row: El<'_> = if wide {
        container(
            column![face, head, num, date]
                .align_x(Alignment::Center)
                .spacing(10),
        )
        .center(Fill)
        .into()
    } else {
        row![face, column![head, num, date].spacing(1).width(Fill)]
            .spacing(if compact { 12 } else { 19 })
            .align_y(Alignment::Center)
            .padding(4)
            .into()
    };
    panel(row)
}
fn world(a: &Clock) -> El<'_> {
    if a.window.width >= 742. {
        row![
            container(hero(a, true))
                .width(Length::FillPortion(9))
                .height(Fill),
            container(cities(a, false))
                .width(Length::FillPortion(11))
                .height(Fill)
        ]
        .spacing(22)
        .height(Fill)
        .into()
    } else {
        column![hero(a, false), cities(a, false)]
            .spacing(10)
            .height(Fill)
            .into()
    }
}
// Keep actions outside the native scrollbar’s reveal band.
pub(crate) fn scroll_region<'a>(id: &'static str, child: impl Into<El<'a>>, right: f32) -> El<'a> {
    enz_scroll_view(child)
        .id(Id::new(id))
        .insets(0., right, 0., 0.)
        .into_element()
}
pub(crate) fn scrollbar() -> enzui_theme::ScrollbarTokens {
    enzui_theme::text_defaults::scrollbar().normalized()
}
fn done_footer<'a>(content: impl Into<El<'a>>) -> El<'a> {
    column![
        container(content).width(Fill).height(Fill),
        container(link(tr("Done"), "done", Msg::Back))
            .align_x(iced::alignment::Horizontal::Right)
            .width(Fill)
    ]
    .spacing(8)
    .height(Fill)
    .into()
}
fn cities(a: &Clock, edit: bool) -> El<'_> {
    let mut header = row![
        title(
            if edit {
                tr("Edit cities")
            } else {
                tr("Cities")
            },
            16.
        ),
        Space::new().width(Fill)
    ]
    .align_y(Alignment::Center)
    .spacing(4);
    if !edit {
        if !a.zones.is_empty() {
            header = header.push(link(tr("Edit"), "edit", Msg::Edit))
        }
        header = header.push(
            enz_button(tr("Add"), Msg::Search)
                .kind(Kind::Primary)
                .icon("plus")
                .id(Id::new("add-city"))
                .size(ButtonSize::Lg)
                .aria_label(tr("Add a city"))
                .into_element(),
        )
    }
    if a.zones.is_empty() {
        let empty = column![
            header,
            container(
                column![
                    title(tr("Your world clocks"), 18.),
                    sub(tr("Add a city to compare local times."))
                ]
                .spacing(6)
                .align_x(Alignment::Center)
            )
            .center(Fill)
        ]
        .height(Fill);
        return if edit {
            done_footer(empty)
        } else {
            empty.into()
        };
    }
    let here = a.now.utc.to_zoned(a.local.clone());
    let mut list = column![].spacing(0).width(Fill);
    for (n, id) in a.zones.iter().enumerate() {
        let city = zones::city(id);
        let when = zones::at(a.now.utc, id);
        let mut cells = row![].spacing(12).align_y(Alignment::Center);
        if let Some(ref t) = when
            && (!edit || a.window.width >= 415.)
        {
            cells = cells.push(Dial::face(t, true, 38., 0.))
        }
        let info = if edit {
            id.replace('_', " ")
        } else {
            when.as_ref().map_or_else(
                || tr("Time zone unavailable"),
                |t| format!("{}  ·  {}", zones::relation(&here, t), zones::offset(t)),
            )
        };
        cells = cells.push(column![title(&city, 16.), sub(info)].spacing(2).width(Fill));
        if edit {
            let button = |glyph, what: &str, cmd, key: &str, enabled| {
                enz_toolbar_icon(glyph, cmd)
                    .aria_label(format!("{what} {city}"))
                    .tooltip("")
                    .enabled(enabled)
                    .id(Id::from(format!("{key}-{n}")))
                    .into_element()
            };
            cells = cells.push(
                row![
                    button(
                        "arrow-up",
                        &tr("Move up"),
                        Msg::Shift(id.clone(), -1),
                        "up",
                        n > 0
                    ),
                    button(
                        "arrow-down",
                        &tr("Move down"),
                        Msg::Shift(id.clone(), 1),
                        "down",
                        n + 1 < a.zones.len()
                    ),
                    button(
                        "trash-2",
                        &tr("Remove"),
                        Msg::Remove(id.clone()),
                        "remove",
                        true
                    )
                ]
                .spacing(5),
            );
        } else if let Some(t) = when {
            cells = cells.push(digits(
                zones::clock(&t, a.twelve),
                px(if a.twelve && a.window.width < 390. {
                    21.
                } else {
                    26.
                }),
            ))
        }
        if n > 0 {
            list = list.push(rule::horizontal(1))
        }
        list = list.push(
            container(cells)
                .id(Id::from(format!("city-{n}")))
                .padding([if a.window.height < 500. { 7. } else { 11. }, 5.])
                .width(Fill),
        );
    }
    let content = column![
        header,
        scroll_region(
            "cities",
            list,
            if edit {
                scrollbar().hit_width
            } else {
                scrollbar().content_gutter
            }
        )
    ]
    .spacing(3)
    .height(Fill);
    if edit {
        done_footer(content)
    } else {
        content.into()
    }
}
fn picker(a: &Clock) -> El<'_> {
    let list = zones::results(&a.query);
    let local = zones::local_id(&a.local);
    let candidate = zones::commit_target(&a.query, &list);
    let ready = candidate.filter(|p| {
        a.zones.len() < MAX_ZONES && !a.zones.contains(&p.id) && local != Some(p.id.as_str())
    });
    let add = enz_button(tr("Add"), Msg::CommitCity)
        .id(Id::new("add-match"))
        .size(ButtonSize::Lg)
        .kind(if ready.is_some() {
            Kind::Accent
        } else {
            Kind::Ghost
        })
        .aria_label(ready.map_or_else(|| tr("Add matching city"), |p| i18n::add_city(&p.city)))
        .enabled(ready.is_some())
        .into_element();
    let input = enzui_widgets::search_field::enz_search_field(&a.query, Msg::Query)
        .placeholder(tr("Search by city or IANA time zone"))
        .id(Id::new("query"))
        .responsive(false)
        .size(TextFieldSize::Lg);
    let input = if ready.is_some() {
        input.on_submit(Msg::CommitCity)
    } else {
        input
    };
    let search = container(
        row![input.into_element(), add]
            .spacing(4)
            .align_y(Alignment::Center),
    )
    .id(Id::new("search-frame"))
    .width(Fill);
    let mut top = column![
        row![
            title(tr("Add a city"), 17.),
            Space::new().width(Fill),
            link(tr("Cancel"), "done", Msg::Back)
        ]
        .align_y(Alignment::Center),
        search
    ]
    .spacing(10);
    if a.zones.len() >= MAX_ZONES {
        top = top.push(sub(tr("Remove a city first. You can keep up to 32.")))
    } else if let Some(e) = &a.warn {
        top = top.push(sub(e))
    }
    let gutter = scrollbar().hit_width;
    let picker = column![container(top).width(Fill).padding([0., gutter])]
        .spacing(10)
        .width(Length::Fill.max(580.))
        .height(Fill);
    let centered = |picker| container(picker).center_x(Fill).into();
    if list.is_empty() {
        return centered(picker.push(container(sub(tr("No matching time zones"))).center(Fill)));
    }
    let mut rows = column![].spacing(2);
    for place in list {
        let current = local == Some(place.id.as_str());
        let saved = a.zones.contains(&place.id);
        let can_add = !current && !saved && a.zones.len() < MAX_ZONES;
        let status = if current {
            tr("Local")
        } else if saved {
            tr("Added")
        } else {
            tr("Add")
        };
        let cue = if can_add && ready.is_some_and(|p| p.id == place.id) {
            sub(zones::at(a.now.utc, &place.id).map_or_else(String::new, |t| zones::offset(&t)))
        } else if can_add {
            enz_icon("plus")
                .size(16.)
                .tint_theme_tone(IconTone::Muted)
                .into_element()
        } else {
            sub(if !saved && !current {
                tr("Full")
            } else {
                status.clone()
            })
        };
        // Filtered rows must not inherit a different city's focus or press.
        let content = row![
            column![title(&place.city, 15.), sub(place.id.replace('_', " "))]
                .width(Fill)
                .spacing(1),
            cue
        ]
        .align_y(Alignment::Center)
        .spacing(8)
        .padding([7., 4.]);
        rows = rows.push(
            enz_list_row_surface(content, Msg::Add(place.id.clone()))
                .id(Id::from(format!("pick-{}", place.id)))
                .label(format!("{} {}, {}", status, place.city, place.id))
                .enabled(can_add)
                .outer_gutter(0.)
                .content_padding(4.)
                .content_height(true)
                .into_element(),
        );
    }
    centered(
        picker.push(
            enz_scroll_view(rows)
                .id(Id::new("places"))
                .inset_x(gutter)
                .into_element(),
        ),
    )
}
fn pulse(a: &Clock) -> f32 {
    if a.reduce() {
        0.
    } else {
        a.flash.map_or(0., |t| {
            (1. - a.now.ms.saturating_sub(t) as f32 / 500.).clamp(0., 1.)
        })
    }
}
fn ring<'a>(a: &Clock, size: f32, fraction: f32, value: String, top: &str, foot: String) -> El<'a> {
    let timer = a.tab == 2;
    let done = timer && a.timer.phase == Phase::Done;
    let dial = canvas(Dial::Ring {
        fraction,
        timer,
        done,
        pulse: pulse(a),
    })
    .width(size)
    .height(size);
    let font = (size * 1.16 / value.len().max(6) as f32).clamp(13., 56.);
    // A small dial has no room for both captions in large text.
    let foot = (size >= px(100.)).then(|| sub(foot));
    let labels = column![sub(top), digits(value, font), foot]
        .width(Fill)
        .align_x(Alignment::Center)
        .spacing(if size > 186. { 6 } else { 2 });
    container(
        stack![dial, container(labels).center(Fill)]
            .width(size)
            .height(size),
    )
    .center_x(Fill)
    .into()
}
fn watch(a: &Clock) -> El<'_> {
    // The buttons are pressed in quick succession, so only the window size places them.
    let beside = roomy(a);
    let small = a.window.height < 490.;
    let elapsed = a.watch.counter.read(a.now.ms);
    let flow = a.watch.counter.running();
    let laps = &a.watch.laps;
    let subtitle = if laps.len() == MAX_LAPS {
        tr("Lap limit")
    } else {
        i18n::next_lap(laps.len() + 1)
    };
    let read = if a.reduce() {
        elapsed / 1000 * 1000
    } else {
        elapsed
    };
    let fraction = (read % 60000) as f32 / 60000.;
    let size = if beside {
        (a.window.height - 240.).clamp(145., 315.)
    } else {
        ((a.window.height - 115.) * 0.50).clamp(132., (a.window.width.min(300.) - 20.).max(132.))
    };
    let state = if flow {
        tr("Running")
    } else if elapsed > 0 {
        tr("Paused")
    } else {
        tr("Stopwatch")
    };
    let dial = ring(a, size, fraction, fmt(elapsed, true), &state, subtitle);
    let primary = bar(
        if flow {
            tr("Pause")
        } else if elapsed == 0 {
            tr("Start")
        } else {
            tr("Resume")
        },
        "primary",
        Msg::WatchToggle,
        true,
    );
    let side = enz_button(
        if flow { tr("Lap") } else { tr("Reset") },
        if flow { Msg::Lap } else { Msg::WatchReset },
    )
    .id(Id::new("watch-side"))
    .enabled(if flow {
        laps.len() < MAX_LAPS
    } else {
        elapsed > 0
    })
    .fill_width(true)
    .size(ButtonSize::Xl)
    .into_element();
    let actions = container(row![side, primary].spacing(10)).width(Length::Fill.max(400.));
    let face = column![dial, actions]
        .spacing(if small { 8 } else { 15 })
        .align_x(Alignment::Center)
        .width(Fill);
    let hint = |show: bool| {
        container(sub(if !show {
            " ".into()
        } else if flow {
            tr("Press Lap to mark a split.")
        } else {
            tr("Lap times appear here.")
        }))
        .center_x(Fill)
    };
    // Rebuild the table on splits and resets, not on dial frames.
    let table = || iced::widget::lazy(laps, |_| lap_table(&a.watch));
    if beside {
        let side: El<'_> = if laps.is_empty() {
            Space::new().into()
        } else {
            table().into()
        };
        column![
            Space::new().height(((a.window.height - size - 195.) * 0.5).max(0.)),
            row![
                Space::new().width(Fill),
                container(column![face, hint(laps.is_empty())].spacing(20)).width(400.),
                container(side).width(Fill).height(Fill)
            ]
            .spacing(32)
            .height(Fill)
        ]
        .height(Fill)
        .into()
    } else {
        let below: El<'_> = if laps.is_empty() {
            hint(true).height(Fill).into()
        } else {
            table().into()
        };
        container(
            container(
                column![
                    Space::new().height(((a.window.height - 600.) * 0.35).max(0.)),
                    column![face, below]
                        .height(Fill)
                        .spacing(if small { 8 } else { 15 })
                ]
                .height(Fill),
            )
            .width(Length::Fill.max(530.)),
        )
        .center_x(Fill)
        .height(Fill)
        .into()
    }
}
fn lap_table(watch: &Watch) -> El<'static> {
    let laps = &watch.laps;
    let mut list = column![].spacing(1);
    let best = laps.iter().enumerate().map(|(i, _)| watch.split(i)).min();
    for i in (0..laps.len()).rev() {
        let split = watch.split(i);
        let best = laps.len() > 1 && Some(split) == best;
        let number = if best {
            i18n::best_lap(i + 1)
        } else {
            i18n::lap_number(i + 1)
        };
        let time = text(fmt(split, true))
            .size(px(15.))
            .font(Font::default().tabular())
            .style(move |t| text::Style {
                color: Some(if best {
                    palette(t).tone_success_fg
                } else {
                    palette(t).text
                }),
            });
        let cells = row![
            container(title(number, 14.)).width(px(58.)),
            container(time).align_right(Fill),
            container(digits(fmt(laps[i], true), px(15.))).align_right(Fill)
        ]
        .align_y(Alignment::Center);
        list = list
            .push(container(cells).width(Fill).padding([8., 4.]))
            .push(rule::horizontal(1))
    }
    let cap = row![
        container(sub(tr("Lap"))).width(58.),
        container(sub(tr("Split"))).align_right(Fill),
        container(sub(tr("Total"))).align_right(Fill)
    ]
    .padding(iced::Padding::from([3., 4.]).right(4. + scrollbar().content_gutter));
    column![
        cap,
        rule::horizontal(1),
        scroll_region("laps", list, scrollbar().content_gutter)
    ]
    .spacing(3)
    .height(Fill)
    .into()
}
fn timer(a: &Clock) -> El<'_> {
    let width = a.window.width;
    let wide = width >= 700.;
    let ready = a.timer.phase == Phase::Ready;
    let done = a.timer.phase == Phase::Done;
    let active = a.timer.phase == Phase::Running;
    let shown = if ready {
        duration(&a.draft).unwrap_or(0)
    } else {
        a.timer.remaining(a.now.ms)
    };
    let fraction = if done {
        1.
    } else if ready {
        if shown == 0 { 0. } else { 1. }
    } else if a.reduce() {
        shown.div_ceil(1000) as f32 / (a.timer.duration / 1000) as f32
    } else {
        shown as f32 / a.timer.duration as f32
    };
    let info = if active {
        let ends = jiff::Timestamp::from_millisecond(a.now.utc.as_millisecond() + shown as i64)
            .ok()
            .map(|stamp| stamp.to_zoned(a.local.clone()));
        ends.map(|z| {
            let when = zones::clock(&z, a.twelve);
            if a.now.utc.to_zoned(a.local.clone()).date() == z.date() {
                i18n::ends(&when)
            } else {
                format!("{} · {when}", z.strftime("%a"))
            }
        })
        .unwrap_or_default()
    } else if done {
        tr("Finished")
    } else if ready {
        tr("Duration")
    } else {
        tr("Remaining")
    };
    let available = a.window.height - if a.store_warning { 22. } else { 0. };
    let size = if wide {
        (available - 160.).clamp(164., 346.)
    } else if ready {
        (available - px(300.) - if a.warn.is_some() { 28. } else { 0. })
            .clamp(108., (width - 42.).clamp(108., 286.))
    } else {
        (a.window.height - 225.).clamp(150., (width - 42.).clamp(150., 340.))
    };
    let state = match a.timer.phase {
        Phase::Ready => tr("Timer"),
        Phase::Running if a.alarms.rings_timer() => tr("Running"),
        Phase::Running => tr("Close to minimize"),
        Phase::Paused => tr("Paused"),
        Phase::Done => tr("Time’s up"),
    };
    let dial = ring(a, size, fraction, fmt(shown, false), &state, info);
    let mut controls = column![]
        .spacing(if a.window.height < 470. { 8 } else { 13 })
        .align_x(Alignment::Center)
        .width(Length::Fill.max(px(408.)));
    if ready {
        let mut parts = row![].spacing(8);
        for (n, label) in [tr("Hours"), tr("Minutes"), tr("Seconds")]
            .into_iter()
            .enumerate()
        {
            let cell =
                enz_text_field_owned("", "00", a.draft[n].clone(), move |s| Msg::Field(n, s))
                    .text_size(19.)
                    .size(TextFieldSize::Lg)
                    .select_all_on_focus(true)
                    .aria_label(&label)
                    .id(Id::from(format!("field-{n}")))
                    .on_submit(Msg::TimerToggle)
                    .into_element();
            parts = parts.push(column![sub(label), cell].width(Fill).spacing(4));
        }
        controls = controls.push(parts);
        let mut presets = row![].spacing(6);
        let choices: &[u64] = if a.window.width < px(340.) {
            &[5, 10, 15]
        } else {
            &[1, 5, 10, 15, 25]
        };
        for &min in choices {
            presets = presets.push(
                enz_button(i18n::minutes(min), Msg::Preset(min * 60000))
                    .size_tokens(enzui_widgets::button::ButtonSizeTokens {
                        padding_x: 4.,
                        ..ButtonSize::Lg.tokens()
                    })
                    .kind(if shown == min * 60000 {
                        Kind::Outlined
                    } else {
                        Kind::Primary
                    })
                    .selected(shown == min * 60000)
                    .min_width(28.)
                    .fill_width(true)
                    .aria_label(i18n::set_minutes(min))
                    .id(Id::from(format!("preset-{min}")))
                    .into_element(),
            );
        }
        controls = controls.push(presets);
        if let Some(s) = &a.warn {
            controls = controls.push(text(s).size(px(13.)).style(|t| text::Style {
                color: Some(palette(t).tone_error_fg),
            }))
        }
        controls = controls.push(bar(tr("Start"), "primary", Msg::TimerToggle, true));
    } else {
        if !done && a.timer.duration <= MAX_MS - 60_000 {
            controls = controls.push(link(tr("+1 minute"), "add-minute", Msg::Minute))
        }
        controls = controls.push(
            row![
                bar(
                    if done { tr("Done") } else { tr("Reset") },
                    "timer-reset",
                    Msg::Reset,
                    false
                ),
                bar(
                    if done {
                        tr("Repeat")
                    } else if active {
                        tr("Pause")
                    } else {
                        tr("Resume")
                    },
                    "primary",
                    Msg::TimerToggle,
                    true
                )
            ]
            .spacing(9),
        );
    }
    let content: El<'_> = if roomy(a) {
        row![
            container(dial).width(size),
            container(controls).width(px(408.))
        ]
        .align_y(Alignment::Center)
        .spacing(72)
        .into()
    } else if wide {
        row![
            container(dial).width(Fill),
            container(controls).center_x(Fill)
        ]
        .align_y(Alignment::Center)
        .spacing(24)
        .into()
    } else {
        column![dial, controls]
            .align_x(Alignment::Center)
            .width(Fill)
            .spacing(if a.window.height < 470. { 7 } else { 16 })
            .into()
    };
    enz_scroll_view(
        container(content)
            .center_x(Fill)
            .height(Length::Shrink.min((available - 112.).max(0.)))
            .align_y(Alignment::Center),
    )
    .id(Id::new("timer-body"))
    .inset_x(scrollbar().hit_width)
    .into_element()
}
// The framework's bare shortcuts surface supplies its own focusable close action.
pub(crate) const HELP_DONE: &str = "enzui-shortcuts-dialog-close";
fn help(a: &Clock) -> El<'_> {
    let names = [tr("World"), tr("Stopwatch"), tr("Timer"), tr("Alarms")];
    let pages = ["Ctrl+1", "Ctrl+2", "Ctrl+3", "Ctrl+4"]
        .into_iter()
        .zip(a.tabs())
        .map(|(key, tab)| (tr("Navigation"), key, names[*tab].clone()));
    let entries = [
        (tr("Navigation"), "Ctrl+N or Ctrl+F", tr("Add a city")),
        (tr("Stopwatch & timer"), "Space", tr("Start or pause")),
        (tr("Stopwatch & timer"), "L", tr("Mark a stopwatch lap")),
        (tr("Stopwatch & timer"), "R", tr("Reset when stopped")),
        (tr("Window"), "Ctrl+/", tr("Keyboard shortcuts")),
        (tr("Window"), "Esc", tr("Go back")),
        (tr("Window"), "Ctrl+Q", tr("Close / minimize")),
    ]
    .into_iter();
    let entries = pages
        .chain(entries)
        .map(|(section, key, label)| ShortcutEntry::new(section, key, label))
        .collect();
    let dialog = enz_shortcuts_dialog(true, entries)
        .title(tr("Keyboard shortcuts"))
        .close_label(tr("Done"))
        .content_padding(12.)
        .content_spacing(10.)
        .into_surface(Some(Box::new(|| Msg::Back)));
    container(container(dialog).id(Id::new("shortcuts-card")))
        .center_x(Fill)
        .into()
}
