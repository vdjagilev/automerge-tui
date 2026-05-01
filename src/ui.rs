use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::domain::EntryKind;
use crate::domain_logic::root_entry_display;
use crate::state::{App, CurrentScreen, EditingField};
use crate::theme::palette;

pub fn render(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);
    frame.render_widget(Block::default().style(Style::default().bg(theme.bg)), area);

    match app.current_screen {
        CurrentScreen::Main | CurrentScreen::Editing | CurrentScreen::PathPrompt => {
            render_main(area, frame, app)
        }
        CurrentScreen::Inspect => render_inspect(area, frame, app),
        CurrentScreen::Exiting => match app.previous_screen {
            CurrentScreen::Inspect => render_inspect(area, frame, app),
            _ => render_main(area, frame, app),
        },
    }

    if app.current_screen == CurrentScreen::Editing {
        render_editing_popup(area, frame, app);
    }

    if app.current_screen == CurrentScreen::PathPrompt {
        render_path_prompt_popup(area, frame, app);
    }

    if app.current_screen == CurrentScreen::Exiting {
        render_exit_popup(area, frame, app);
    }
}

fn render_main(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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

fn render_inspect(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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

fn render_editing_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);

    let popup_area = centered_rect(80, 70, area);
    frame.render_widget(Clear, popup_area);

    let popup_block = Block::default()
        .title("Edit Property")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted))
        .title_style(Style::default().fg(theme.fg).add_modifier(Modifier::BOLD))
        .style(Style::default().bg(theme.bg).fg(theme.fg));
    frame.render_widget(popup_block, popup_area);

    let popup_chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(2),
            Constraint::Length(3),
        ])
        .split(popup_area);

    let base_border = Style::default().fg(theme.muted);
    let active_border = Style::default().fg(theme.purple).add_modifier(Modifier::BOLD);
    let active_title = Style::default().fg(theme.purple).add_modifier(Modifier::BOLD);
    let base_text = Style::default().fg(theme.fg);
    let active_input = Style::default()
        .bg(theme.selection_bg)
        .fg(theme.yellow)
        .add_modifier(Modifier::BOLD);

    let mut key_block = Block::default()
        .title(if app.in_list_level() { "Key (auto index)" } else { "Key" })
        .borders(Borders::ALL)
        .border_style(base_border)
        .title_style(base_text);
    let mut kind_block = Block::default()
        .title("Kind")
        .borders(Borders::ALL)
        .border_style(base_border)
        .title_style(base_text);
    let mut type_block = Block::default()
        .title("Type")
        .borders(Borders::ALL)
        .border_style(base_border)
        .title_style(base_text);
    let mut value_block = Block::default()
        .title("Value")
        .borders(Borders::ALL)
        .border_style(base_border)
        .title_style(base_text);

    let mut key_style = base_text;
    let mut kind_style = base_text;
    let mut type_style = base_text;
    let mut value_style = base_text;

    if app.in_list_level() {
        key_block = key_block.style(Style::default().fg(theme.disabled));
        key_style = Style::default().fg(theme.disabled);
    }

    match app.currently_editing {
        Some(EditingField::Key) => {
            key_block = key_block.border_style(active_border).title_style(active_title);
            key_style = active_input;
        }
        Some(EditingField::Kind) => {
            kind_block = kind_block.border_style(active_border).title_style(active_title);
            kind_style = active_input;
        }
        Some(EditingField::Type) => {
            type_block = type_block.border_style(active_border).title_style(active_title);
            type_style = active_input;
        }
        Some(EditingField::Value) => {
            value_block = value_block.border_style(active_border).title_style(active_title);
            value_style = active_input;
        }
        None => {}
    }

    let key_paragraph = Paragraph::new(app.key_input.as_str()).style(key_style).block(key_block);
    frame.render_widget(key_paragraph, popup_chunks[0]);

    let kind_paragraph = Paragraph::new(format!("< {} >   (Left/Right, s/t/m/l)", app.editing_kind.as_str()))
        .style(kind_style)
        .block(kind_block);
    frame.render_widget(kind_paragraph, popup_chunks[1]);

    let type_text = if app.editing_kind == EntryKind::Scalar {
        format!("< {} >   (Left/Right)", app.value_type.as_str())
    } else {
        String::from("(scalar only)")
    };
    let type_paragraph = Paragraph::new(type_text).style(type_style).block(type_block);
    frame.render_widget(type_paragraph, popup_chunks[2]);

    let value_text = if app.editing_kind == EntryKind::Scalar || app.editing_kind == EntryKind::Text {
        app.value_input.clone()
    } else {
        String::from("(not used for map/list)")
    };
    let value_paragraph = Paragraph::new(value_text).style(value_style).block(value_block);
    frame.render_widget(value_paragraph, popup_chunks[3]);

    let help = Paragraph::new("Tab: switch field | Enter: next/save | Left/Right: kind/type | Esc: cancel")
        .style(base_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted)),
        );
    frame.render_widget(help, popup_chunks[4]);
}

fn render_path_prompt_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);

    let popup_area = centered_rect(70, 40, area);
    frame.render_widget(Clear, popup_area);

    let title = if let Some(action) = app.path_prompt_action {
        action.title_str().to_string()
    } else {
        String::from("Path Required")
    };

    let popup_block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.muted))
        .title_style(Style::default().fg(theme.fg).add_modifier(Modifier::BOLD))
        .style(Style::default().bg(theme.bg).fg(theme.fg));
    frame.render_widget(popup_block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(1),
        ])
        .split(popup_area);

    let input = Paragraph::new(app.path_prompt_input.as_str())
        .style(Style::default().fg(theme.input_active_fg).bg(theme.input_active_bg))
        .block(
            Block::default()
                .title("Document Path")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.yellow))
                .title_style(Style::default().fg(theme.fg)),
        );
    frame.render_widget(input, chunks[0]);

    let help = Paragraph::new("Enter: confirm | Esc: cancel | Backspace: delete")
        .style(Style::default().fg(theme.fg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted)),
        );
    frame.render_widget(help, chunks[1]);

    let note = Paragraph::new("Path is required before save/reload/inspect can run.")
        .style(Style::default().fg(theme.fg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted)),
        );
    frame.render_widget(note, chunks[2]);
}

fn render_exit_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let theme = palette(app.theme_kind);

    let popup_area = centered_rect(40, 20, area);
    frame.render_widget(Clear, popup_area);

    let popup = Paragraph::new("Exit without further changes? (y/n)")
        .style(Style::default().fg(theme.fg).bg(theme.bg))
        .block(
            Block::default()
                .title("Confirm Exit")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.muted))
                .title_style(Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)),
        );
    frame.render_widget(popup, popup_area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
