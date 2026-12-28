//! The Alarms page and its editor.
use crate::{
    alarms::{AlarmMsg, Listed, MAX_ALARMS, SOUNDS},
    app::{Clock, Msg},
    i18n::{self, tr},
    view::{El, digits, link, px, scroll_region, scrollbar, sub, title},
    zones,
};
use enzui_widgets::{
    button::{ButtonKind as Kind, ButtonSize, ButtonSizeTokens, enz_button},
    combo_box::enz_combo_box,
    icon::{IconTone, enz_icon},
    list_row_surface::{TrailingVisibility, enz_list_row_surface},
    switch::switch,
    text_field::{TextFieldSize, enz_text_field_owned},
    theme_lookup::palette,
    time_field::enz_time_field,
};
use iced::advanced::widget::Id;
use iced::widget::{Space, column, container, row, rule};
use iced::{Alignment, Fill, Length};

fn msg(msg: AlarmMsg) -> Msg {
    Msg::Alarm(msg)
}
fn repeats(days: u8) -> String {
    match days {
        0 => tr("Once"),
        0b111_1111 => tr("Every day"),
        0b001_1111 => tr("Weekdays"),
        0b110_0000 => tr("Weekends"),
        _ => i18n::weekdays()
            .into_iter()
            .filter(|day| days & (1 << day.index) != 0)
            .map(|day| day.short)
            .collect::<Vec<_>>()
            .join(", "),
    }
}
fn detail(a: &Clock, (alarm, next, snoozed): &Listed) -> String {
    let next = (*next > 0)
        .then(|| jiff::Timestamp::from_millisecond(*next).ok())
        .flatten()
        .map(|at| at.to_zoned(a.local.clone()));
    let when = match next {
        Some(next) if *snoozed => i18n::snoozed_until(&zones::clock(&next, a.twelve)),
        Some(next) if alarm.days == 0 => {
            zones::relation(&a.now.utc.to_zoned(a.local.clone()), &next)
        }
        _ => repeats(alarm.days),
    };
    if alarm.label.is_empty() {
        when
    } else {
        format!("{}  ·  {when}", alarm.label)
    }
}
pub fn page(a: &Clock) -> El<'_> {
    let alarms = a.alarms.list.as_deref().unwrap_or_default();
    let header = row![
        title(tr("Alarms"), 16.),
        Space::new().width(Fill),
        enz_button(tr("Add"), msg(AlarmMsg::New))
            .kind(Kind::Primary)
            .icon("plus")
            .id(Id::new("add-alarm"))
            .size(ButtonSize::Lg)
            .enabled(alarms.len() < MAX_ALARMS)
            .aria_label(tr("Add an alarm"))
            .into_element()
    ]
    .align_y(Alignment::Center);
    let mut page = column![header].spacing(3).height(Fill);
    if a.alarms.failed {
        page = page.push(sub(tr("The change could not be saved. Try again.")));
    }
    if a.alarms.muted && a.alarms.any_on() {
        page = page.push(
            row![
                enz_icon("volume-x")
                    .size(16.)
                    .tint_theme_tone(IconTone::Muted)
                    .into_element(),
                sub(tr("Sound is muted, so you won’t hear alarms."))
            ]
            .spacing(8)
            .padding([4., 5.])
            .align_y(Alignment::Center),
        );
    }
    page = page.push(if alarms.is_empty() {
        container(
            column![
                title(tr("No alarms"), 18.),
                sub(tr("Add one to be woken up or reminded."))
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .center(Fill)
        .into()
    } else {
        list(a, alarms)
    });
    page.push(
        container(sub(tr(
            "Alarms ring while you’re signed in and the computer is awake.",
        )))
        .center_x(Fill)
        .padding([4., 0.]),
    )
    .into()
}
fn list<'a>(a: &'a Clock, alarms: &'a [Listed]) -> El<'a> {
    let mut rows = column![].width(Fill);
    for (n, entry) in alarms.iter().enumerate() {
        let alarm = &entry.0;
        let id = alarm.id;
        let time = i18n::clock_time(alarm.hour as i8, alarm.minute as i8, a.twelve);
        let detail = detail(a, entry);
        let label = format!("{time}, {detail}");
        let enabled = alarm.enabled;
        let time = container(digits(time, px(26.))).style(move |theme| container::Style {
            text_color: Some(if enabled {
                palette(theme).text
            } else {
                palette(theme).text_muted
            }),
            ..Default::default()
        });
        let toggle = switch(enabled, move |on| msg(AlarmMsg::Toggle(id, on)))
            .label(label.clone())
            .id(Id::from(format!("alarm-on-{id}")));
        if n > 0 {
            rows = rows.push(rule::horizontal(1));
        }
        rows = rows.push(
            enz_list_row_surface(
                container(column![time, sub(detail)].spacing(2).width(Fill)).padding([8., 0.]),
                msg(AlarmMsg::Open(id)),
            )
            .id(Id::from(format!("alarm-{id}")))
            .label(label)
            .outer_gutter(0.)
            .content_padding(5.)
            .content_height(true)
            .trailing(toggle)
            .trailing_visibility(TrailingVisibility::Always)
            .into_element(),
        );
    }
    scroll_region("alarms", rows, scrollbar().content_gutter)
}
fn labelled<'a>(label: String, field: impl Into<El<'a>>) -> El<'a> {
    column![sub(label), field.into()]
        .spacing(4)
        .width(Fill)
        .into()
}
pub fn editor(a: &Clock) -> El<'_> {
    let Some(draft) = &a.alarms.draft else {
        return Space::new().into();
    };
    let alarm = &draft.alarm;
    let format = a.time_format();
    let example = format.format(alarm.time());
    let mut time = enz_time_field(&draft.time, alarm.time(), |event| {
        msg(AlarmMsg::Time(event))
    })
    .format(format)
    .step_minutes(5)
    .size(TextFieldSize::Lg)
    .aria_label(tr("Time"))
    .id(Id::new("alarm-time"));
    if draft.refused {
        time = time.error(i18n::time_example(&example));
    }
    let days = row(i18n::weekdays().into_iter().map(|day| {
        let on = alarm.days & (1 << day.index) != 0;
        enz_button(day.narrow, msg(AlarmMsg::Day(day.index)))
            .size_tokens(ButtonSizeTokens {
                padding_x: 4.,
                ..ButtonSize::Lg.tokens()
            })
            .kind(if on { Kind::Accent } else { Kind::Primary })
            .selected(on)
            .min_width(28.)
            .fill_width(true)
            .aria_label(day.name)
            .id(Id::from(format!("alarm-day-{}", day.index)))
            .into_element()
    }))
    .spacing(6);
    let label = enz_text_field_owned("", tr("Alarm"), alarm.label.clone(), |label| {
        msg(AlarmMsg::Label(label))
    })
    .size(TextFieldSize::Lg)
    .aria_label(tr("Label"))
    .id(Id::new("alarm-label"))
    .on_submit(msg(AlarmMsg::Save))
    .into_element();
    let selected = SOUNDS.iter().position(|(key, _)| *key == alarm.sound);
    let sound = enz_combo_box(
        "",
        SOUNDS.iter().map(|(_, name)| tr(name)).collect(),
        selected.map(|index| tr(SOUNDS[index].1)),
        |_| msg(AlarmMsg::Sound(0)),
    )
    .on_select_index(|index| msg(AlarmMsg::Sound(index)))
    .selected_index(selected)
    .size(TextFieldSize::Lg)
    .aria_label(tr("Sound"))
    .id(Id::new("alarm-sound"))
    .width(Fill);
    let fields = column![
        labelled(tr("Time"), time.into_element()),
        labelled(format!("{} · {}", tr("Repeats"), repeats(alarm.days)), days),
        labelled(tr("Label"), label),
        labelled(tr("Sound"), sound),
    ]
    .spacing(14)
    .width(Fill);
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    if alarm.id != 0 {
        actions = actions.push(link(
            tr("Delete alarm"),
            "delete-alarm",
            msg(AlarmMsg::Delete),
        ));
    }
    actions = actions
        .push(Space::new().width(Fill))
        .push(
            enz_button(tr("Cancel"), Msg::Back)
                .kind(Kind::Quiet)
                .size(ButtonSize::Lg)
                .id(Id::new("done"))
                .into_element(),
        )
        .push(
            enz_button(tr("Save"), msg(AlarmMsg::Save))
                .kind(Kind::Accent)
                .size(ButtonSize::Lg)
                .id(Id::new("save-alarm"))
                .into_element(),
        );
    container(
        column![
            title(
                if alarm.id == 0 {
                    tr("New alarm")
                } else {
                    tr("Edit alarm")
                },
                17.
            ),
            scroll_region("alarm-fields", fields, scrollbar().content_gutter),
            actions
        ]
        .spacing(10)
        .width(Length::Fill.max(520.)),
    )
    .center_x(Fill)
    .height(Fill)
    .into()
}
