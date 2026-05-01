use std::env;
use std::io;

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

mod domain;
mod domain_logic;
mod app_logic;
mod input_controller;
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
use input_controller::handle_key_event;
use state::{App, CurrentScreen, InspectMode};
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

