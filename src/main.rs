use std::env;
use std::io;

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

mod domain;
mod domain_logic;
mod app_logic;
mod input_dialog;
mod input_editing;
mod input_main;
mod input_inspect;
mod inspect;
mod persistence;
mod state;
mod theme;
mod ui;

use domain::{EntryKind, ValueType};
use input_dialog::{
    map_exit_key_to_action, map_path_prompt_key_to_action, ExitKeyAction, PathPromptKeyAction,
};
use input_editing::{map_editing_key_to_action, EditingAction};
use input_main::{map_main_key_to_action, MainAction};
use input_inspect::{map_inspect_key_to_action, InspectAction};
use state::{App, CurrentScreen, EditingField, InspectMode, PathPromptAction};
use theme::load_initial_theme;

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let initial_path = parse_initial_path(&args);

    let initial_theme = load_initial_theme();

    let mut app = App {
        current_screen: CurrentScreen::Main,
        previous_screen: CurrentScreen::Main,

        path_input: initial_path.unwrap_or_default(),
        entries: Vec::new(),
        nav_path: Vec::new(),
        nav_is_list_stack: Vec::new(),
        nav_selection_stack: Vec::new(),
        selected_property: 0,
        loaded_from_path: None,

        key_input: String::new(),
        value_input: String::new(),
        editing_kind: EntryKind::Scalar,
        editing_index: None,
        value_type: ValueType::Auto,
        currently_editing: None,

        inspect_rows: Vec::new(),
        inspect_scroll: 0,
        inspect_mode: InspectMode::Debug,
        inspect_version_index: 0,
        inspect_version_count: 1,
        inspect_target_nav_path: Vec::new(),
        inspect_target_key: None,
        inspect_doc_bytes: Vec::new(),

        path_prompt_input: String::new(),
        path_prompt_action: None,

        status: String::from("r: reload  e: new pair  Enter: edit selected  s: save  i: inspect"),
        should_quit: false,
        theme_kind: initial_theme,
    };

    if !app.path_input.is_empty() {
        app.reload_properties_from_disk();
    }

    run_tui(&mut app)
}

fn parse_initial_path(args: &[String]) -> Option<String> {
    match args {
        [single] if single != "inspect" && single != "create" => Some(single.clone()),
        [command, path] if command == "inspect" || command == "create" => Some(path.clone()),
        _ => None,
    }
}

fn run_tui(app: &mut App) -> Result<()> {
    enable_raw_mode().context("Failed to enable terminal raw mode")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen).context("Failed to enter alternate screen")?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).context("Failed to initialize terminal")?;

    let result = run_tui_loop(&mut terminal, app);

    disable_raw_mode().context("Failed to disable terminal raw mode")?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)
        .context("Failed to leave alternate screen")?;
    terminal.show_cursor().context("Failed to show cursor")?;

    result
}

fn run_tui_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| ui::render(frame.area(), frame, app))?;

        if let Event::Key(key) = event::read().context("Failed to read terminal event")? {
            if key.kind == KeyEventKind::Press {
                handle_key_event(app, key.code, key.modifiers)?;
            }
        }
    }

    Ok(())
}

fn handle_key_event(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
    match app.current_screen {
        CurrentScreen::Main => handle_main_keys(app, code),
        CurrentScreen::Editing => handle_editing_keys(app, code),
        CurrentScreen::PathPrompt => handle_path_prompt_keys(app, code),
        CurrentScreen::Inspect => handle_inspect_keys(app, code),
        CurrentScreen::Exiting => handle_exit_keys(app, code),
    }

    if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c')) {
        app.should_quit = true;
    }

    Ok(())
}

fn handle_main_keys(app: &mut App, code: KeyCode) {
    let Some(action) = map_main_key_to_action(app, code) else {
        return;
    };

    match action {
        MainAction::EnterExitPrompt => app.enter_exit_prompt(),
        MainAction::ReloadFromDisk => app.reload_properties_from_disk(),
        MainAction::SaveToDisk => app.save_properties_to_disk(),
        MainAction::OpenInspect => app.open_inspect(),
        MainAction::ToggleTheme => app.toggle_theme(),
        MainAction::RequestPathPrompt => app.request_path_for(PathPromptAction::Save),
        MainAction::StartNewPairEditing => app.start_new_pair_editing(),
        MainAction::StartEditSelectedPair => app.start_edit_selected_pair(),
        MainAction::RemoveSelectedProperty => app.remove_selected_property(),
        MainAction::NavigateUpLevel => app.navigate_up_level(),
        MainAction::MoveSelectionUp => {
            app.selected_property = app.selected_property.saturating_sub(1);
        }
        MainAction::MoveSelectionDown => {
            if app.current_entries().is_some_and(|entries| !entries.is_empty()) {
                let max = app.current_entries().map(|entries| entries.len().saturating_sub(1)).unwrap_or(0);
                app.selected_property = (app.selected_property + 1).min(max);
            }
        }
        MainAction::BackspacePath => {
            app.path_input.pop();
            app.loaded_from_path = None;
        }
        MainAction::AppendPathChar(ch) => {
            app.path_input.push(ch);
            app.loaded_from_path = None;
        }
    }
}

fn handle_editing_keys(app: &mut App, code: KeyCode) {
    let Some(action) = map_editing_key_to_action(app, code) else {
        return;
    };

    match action {
        EditingAction::Cancel => {
            app.current_screen = CurrentScreen::Main;
            app.currently_editing = None;
            app.editing_index = None;
            app.editing_kind = EntryKind::Scalar;
            app.status = String::from("Editing canceled");
        }
        EditingAction::ToggleField => app.toggle_editing_field(),
        EditingAction::SubmitOrAdvance => {
            if matches!(app.currently_editing, Some(EditingField::Key)) {
                app.currently_editing = Some(EditingField::Kind);
            } else if matches!(app.currently_editing, Some(EditingField::Kind)) {
                if app.editing_kind == EntryKind::Scalar {
                    app.currently_editing = Some(EditingField::Type);
                } else if app.editing_kind == EntryKind::Text {
                    app.currently_editing = Some(EditingField::Value);
                } else {
                    app.commit_current_pair();
                }
            } else if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.currently_editing = Some(EditingField::Value);
            } else {
                app.commit_current_pair();
            }
        }
        EditingAction::StepKind(delta) => app.step_editing_kind(delta),
        EditingAction::StepType(delta) => app.step_value_type(delta),
        EditingAction::BackspaceKey => {
            app.key_input.pop();
        }
        EditingAction::BackspaceValue => {
            app.value_input.pop();
        }
        EditingAction::SetKind(kind) => {
            app.editing_kind = kind;
        }
        EditingAction::SetType(value_type) => {
            app.value_type = value_type;
        }
        EditingAction::AppendKey(ch) => {
            app.key_input.push(ch);
        }
        EditingAction::AppendValue(ch) => {
            app.value_input.push(ch);
        }
    }
}

fn handle_inspect_keys(app: &mut App, code: KeyCode) {
    let Some(action) = map_inspect_key_to_action(code) else {
        return;
    };

    match action {
        InspectAction::EnterExitPrompt => app.enter_exit_prompt(),
        InspectAction::BackToMain => app.current_screen = CurrentScreen::Main,
        InspectAction::ToggleTheme => app.toggle_theme(),
        InspectAction::ToggleMode => app.toggle_inspect_mode(),
        InspectAction::ResetVersion => app.reset_inspect_version(),
        InspectAction::StepVersion(delta) => app.step_inspect_version(delta),
        InspectAction::ScrollUp => {
            app.inspect_scroll = app.inspect_scroll.saturating_sub(1);
        }
        InspectAction::ScrollDown => {
            let max = app.inspect_rows.len().saturating_sub(1) as u16;
            app.inspect_scroll = app.inspect_scroll.saturating_add(1).min(max);
        }
    }
}

fn handle_path_prompt_keys(app: &mut App, code: KeyCode) {
    let Some(action) = map_path_prompt_key_to_action(code) else {
        return;
    };

    match action {
        PathPromptKeyAction::Cancel => {
            app.current_screen = CurrentScreen::Main;
            app.path_prompt_action = None;
            app.status = String::from("Path prompt canceled");
        }
        PathPromptKeyAction::Submit => {
            app.submit_path_prompt();
        }
        PathPromptKeyAction::Backspace => {
            app.path_prompt_input.pop();
        }
        PathPromptKeyAction::AppendChar(ch) => {
            app.path_prompt_input.push(ch);
        }
    }
}

fn handle_exit_keys(app: &mut App, code: KeyCode) {
    let Some(action) = map_exit_key_to_action(code) else {
        return;
    };

    match action {
        ExitKeyAction::ConfirmExit => app.should_quit = true,
        ExitKeyAction::CancelExit => {
            app.current_screen = app.previous_screen;
        }
    }
}

