use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::locale::{SettingsStrings, Strings};

const RULE: Color = Color::Rgb(63, 73, 83);
const TEXT: Color = Color::Rgb(222, 228, 232);
const SECONDARY: Color = Color::Rgb(151, 165, 178);
const ENABLED: Color = Color::Rgb(167, 201, 217);
const ACCENT: Color = Color::Rgb(190, 106, 107);

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    pixels: Option<&[u8]>,
    ascii_fill: bool,
    strings: &Strings,
    notice: Option<&str>,
    scene_unavailable: bool,
) {
    use Constraint::{Fill, Length, Max};

    let content = area.inner(Margin::new(6, 2)).centered(Max(156), Max(44));
    let [
        heading,
        header_rule,
        _,
        body,
        _,
        footer_rule,
        controls,
        notice_area,
    ] = Layout::vertical([
        Length(2),
        Length(1),
        Length(1),
        Fill(1),
        Length(1),
        Length(1),
        Length(1),
        Length(2),
    ])
    .areas(content);

    let title = Line::from_iter([
        Span::styled("█  ", ACCENT),
        Span::styled(
            strings.settings.title.to_uppercase(),
            Style::new().fg(TEXT).bold(),
        ),
    ]);
    frame.render_widget(Paragraph::new(title), heading);
    for rule in [header_rule, footer_rule] {
        frame.render_widget(Block::new().borders(Borders::TOP).border_style(RULE), rule);
    }

    let option_width = (content.width / 3 + 6).min(48);
    let [option, _, preview] =
        Layout::horizontal([Length(option_width), Length(5), Fill(1)]).areas(body);
    draw_option(frame, option, ascii_fill, &strings.settings);
    let preview_message = if scene_unavailable {
        &strings.menu.scene_unavailable
    } else {
        &strings.loading
    };
    draw_preview(
        frame,
        preview,
        pixels,
        ascii_fill,
        &strings.settings.preview,
        preview_message,
    );

    frame.render_widget(
        Paragraph::new(strings.settings.controls.as_str()).style(SECONDARY),
        controls,
    );
    if let Some(notice) = notice {
        frame.render_widget(
            Paragraph::new(notice)
                .style(ACCENT)
                .wrap(Wrap { trim: true }),
            notice_area,
        );
    }
}

fn draw_option(frame: &mut Frame, area: Rect, ascii_fill: bool, strings: &SettingsStrings) {
    use Constraint::{Fill, Length};

    let [selection, _, description] = Layout::vertical([Length(3), Length(1), Fill(1)]).areas(area);
    frame.render_widget(
        Block::new().borders(Borders::LEFT).border_style(ACCENT),
        selection,
    );

    let [label, divider, value] =
        Layout::horizontal([Fill(5), Length(1), Fill(3)]).areas(selection.inner(Margin::new(3, 1)));
    let (state, color) = if ascii_fill {
        (&strings.enabled, ENABLED)
    } else {
        (&strings.disabled, SECONDARY)
    };
    frame.render_widget(
        Paragraph::new(strings.ascii_fill.as_str()).style(TEXT),
        label,
    );
    frame.render_widget(Paragraph::new("│").style(RULE), divider);
    frame.render_widget(
        Paragraph::new(Line::styled(state.as_str(), Style::new().fg(color).bold()).right_aligned()),
        value,
    );
    frame.render_widget(
        Paragraph::new(strings.description.as_str())
            .style(SECONDARY)
            .wrap(Wrap { trim: true }),
        description.inner(Margin::new(3, 0)),
    );
}

fn draw_preview(
    frame: &mut Frame,
    area: Rect,
    pixels: Option<&[u8]>,
    ascii_fill: bool,
    title: &str,
    message: &str,
) {
    let caption = Line::from_iter([
        Span::styled("── ", RULE),
        Span::styled(title, SECONDARY),
        Span::raw(" "),
    ]);
    let panel = Block::new()
        .borders(Borders::ALL)
        .border_style(RULE)
        .title(caption);
    let inner = panel.inner(area);
    frame.render_widget(panel, area);

    if let Some(pixels) = pixels {
        super::draw_pixels(frame, inner, pixels, ascii_fill);
    } else {
        frame.render_widget(
            Paragraph::new(message)
                .style(SECONDARY)
                .centered()
                .wrap(Wrap { trim: true }),
            inner
                .inner(Margin::new(2, 0))
                .centered_vertically(Constraint::Length(2)),
        );
    }
}
