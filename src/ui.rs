use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::Block;

use crate::state::{App, CurrentScreen};
use crate::theme::palette;

mod dialogs;
mod inspect_view;
mod main_view;

use dialogs::{render_editing_popup, render_exit_popup, render_path_prompt_popup};
use inspect_view::render_inspect;
use main_view::render_main;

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
