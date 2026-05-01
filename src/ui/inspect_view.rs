use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::state::App;
use crate::theme::palette;

pub fn render_inspect(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
        .split(area);

    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            "Automerge Inspect",
            Style::default().fg(theme.yellow).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" | Path: "),
        Span::styled(app.path_input.as_str(), Style::default().fg(theme.cyan)),
        Span::raw(" | Mode: "),
        Span::styled(app.inspect_mode.as_str(), Style::default().fg(theme.green)),
        Span::raw(" | Version: "),
        Span::styled(
            format!("{}/{}", app.inspect_version_index, app.inspect_version_count.saturating_sub(1)),
            Style::default().fg(theme.purple),
        ),
        Span::raw(" | Theme: "),
        Span::styled(app.theme_kind.as_str(), Style::default().fg(theme.purple)),
    ]))
    .style(Style::default().fg(theme.fg).bg(theme.bg))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.muted)),
    );
    frame.render_widget(title, chunks[0]);

    let lines: Vec<Line<'_>> = if app.inspect_rows.is_empty() {
        vec![Line::from("(root object is empty)")]
    } else {
        app.inspect_rows
            .iter()
            .map(|row| Line::from(row.as_str()))
            .collect()
    };

    let paragraph = Paragraph::new(lines)
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Root Fields")
                .title_style(Style::default().fg(theme.fg).add_modifier(Modifier::BOLD))
                .border_style(Style::default().fg(theme.muted)),
        )
        .scroll((app.inspect_scroll, 0));

    frame.render_widget(paragraph, chunks[1]);

    let footer_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let mode_footer = Paragraph::new(Line::from(vec![
        Span::styled("Inspect Mode", Style::default().fg(theme.yellow)),
        Span::raw(" | "),
        Span::styled(app.status.as_str(), Style::default().fg(theme.cyan)),
    ]))
    .style(Style::default().fg(theme.fg).bg(theme.bg))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.muted)),
    );
    frame.render_widget(mode_footer, footer_chunks[0]);

    let key_footer = Paragraph::new(Line::from(vec![Span::styled(
        "b/esc:back  q:quit  up/down:scroll  left/right:version  d:mode  v:current T:theme",
        Style::default().fg(theme.orange),
    )]))
    .style(Style::default().fg(theme.fg).bg(theme.bg))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.muted)),
    );
    frame.render_widget(key_footer, footer_chunks[1]);
}
