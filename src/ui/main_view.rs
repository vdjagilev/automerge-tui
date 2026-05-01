use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};

use crate::domain_logic::root_entry_display;
use crate::state::App;
use crate::theme::palette;

pub fn render_main(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
        .split(area);

    let breadcrumb = if app.nav_path.is_empty() {
        "root".to_string()
    } else {
        format!("root/{}", app.nav_path.join("/"))
    };

    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            "Automerge Editor",
            Style::default().fg(theme.green).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" | Path: "),
        Span::styled(app.path_input.as_str(), Style::default().fg(theme.yellow)),
        Span::raw(" | Level: "),
        Span::styled(breadcrumb, Style::default().fg(theme.cyan)),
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

    let entries = app.current_entries();
    let list_items: Vec<ListItem<'_>> = if entries.is_none() || entries.is_some_and(|e| e.is_empty()) {
        vec![ListItem::new(Line::from("(no properties yet)"))]
    } else {
        entries
            .unwrap_or(&app.entries)
            .iter()
            .map(|entry| ListItem::new(Line::from(root_entry_display(entry))))
            .collect()
    };

    let list = List::new(list_items)
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Properties")
                .border_style(Style::default().fg(theme.muted))
                .title_style(Style::default().fg(theme.fg)),
        )
        .highlight_style(
            Style::default()
                .fg(theme.fg)
                .bg(theme.selection_bg)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");

    let mut list_state = ListState::default();
    if let Some(entries) = entries {
        if !entries.is_empty() {
            list_state.select(Some(app.selected_property.min(entries.len() - 1)));
        }
    }
    frame.render_stateful_widget(list, chunks[1], &mut list_state);

    let footer_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let mode_line = Line::from(vec![
        Span::styled("Main Mode", Style::default().fg(theme.green)),
        Span::raw(" | "),
        Span::styled(app.status.as_str(), Style::default().fg(theme.cyan)),
    ]);
    let mode_footer = Paragraph::new(mode_line)
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted)),
        );
    frame.render_widget(mode_footer, footer_chunks[0]);

    let hint_line = Line::from(vec![Span::styled(
        "q:quit p:path e:new Enter:edit/drill del:remove b/esc:up s:save r:reload i:inspect T:theme",
        Style::default().fg(theme.orange),
    )]);
    let key_footer = Paragraph::new(hint_line)
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted)),
        );
    frame.render_widget(key_footer, footer_chunks[1]);
}
