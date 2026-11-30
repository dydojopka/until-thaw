use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::locale::{SettingsStrings, Strings};

use super::{draw_pixels, theme};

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
    let [heading, header_rule, _, body, notice_area] = Layout::vertical([
        Length(2),
        Length(1),
        Length(1),
        Fill(1),
        Length(if notice.is_some() { 2 } else { 0 }),
    ])
    .areas(content);

    let title = Line::from_iter([
        Span::styled("█  ", theme::ACCENT),
        Span::styled(
            strings.settings.title.to_uppercase(),
            Style::new().fg(theme::TEXT).bold(),
        ),
    ]);
    frame.render_widget(Paragraph::new(title), heading);
    frame.render_widget(
        Block::new()
            .borders(Borders::TOP)
            .border_style(theme::BORDER),
        header_rule,
    );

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

    if let Some(notice) = notice {
        frame.render_widget(
            Paragraph::new(notice)
                .style(theme::HIGHLIGHT)
                .wrap(Wrap { trim: true }),
            notice_area,
        );
    }
}

fn draw_option(frame: &mut Frame, area: Rect, ascii_fill: bool, strings: &SettingsStrings) {
    use Constraint::{Fill, Length};

    let [selection, _] = Layout::vertical([Length(3), Fill(1)]).areas(area);
    frame.render_widget(
        Block::new()
            .borders(Borders::LEFT)
            .border_style(theme::ACCENT),
        selection,
    );

    let [label, divider, value] =
        Layout::horizontal([Fill(5), Length(1), Fill(3)]).areas(selection.inner(Margin::new(3, 1)));
    let (state, color) = if ascii_fill {
        (&strings.enabled, theme::HIGHLIGHT)
    } else {
        (&strings.disabled, theme::SECONDARY)
    };
    frame.render_widget(
        Paragraph::new(strings.ascii_fill.as_str()).style(theme::TEXT),
        label,
    );
    frame.render_widget(Paragraph::new("│").style(theme::BORDER), divider);
    frame.render_widget(
        Paragraph::new(Line::styled(state.as_str(), Style::new().fg(color).bold()).right_aligned()),
        value,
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
        Span::styled("── ", theme::BORDER),
        Span::styled(title, theme::SECONDARY),
        Span::raw(" "),
    ]);
    let panel = Block::new()
        .borders(Borders::ALL)
        .border_style(theme::BORDER)
        .title(caption);
    let inner = panel.inner(area);
    frame.render_widget(panel, area);

    if let Some(pixels) = pixels {
        draw_pixels(frame, inner, pixels, ascii_fill);
    } else {
        frame.render_widget(
            Paragraph::new(message)
                .style(theme::SECONDARY)
                .centered()
                .wrap(Wrap { trim: true }),
            inner
                .inner(Margin::new(2, 0))
                .centered_vertically(Constraint::Length(2)),
        );
    }
}
