use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::domain::EntryKind;
use crate::state::{App, EditingField};
use crate::theme::palette;

pub fn render_editing_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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

pub fn render_path_prompt_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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

pub fn render_exit_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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
