use std::env;
use std::io;

use anyhow::{Context, Result};
use automerge::transaction::Transactable;
use automerge::{AutoCommit, Automerge, ROOT, ReadDoc, ScalarValue, Value};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Terminal;

struct InspectState {
    rows: Vec<String>,
    scroll: u16,
    path: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupMode {
    Inspect,
    Create,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupFocus {
    Mode,
    Path,
    Property,
}

struct SetupState {
    mode: SetupMode,
    focus: SetupFocus,
    path_input: String,
    property_input: String,
    properties: Vec<String>,
    selected_property: usize,
    loaded_from_path: Option<String>,
    status: String,
}

enum AppView {
    Setup,
    Inspect,
}

enum UiAction {
    None,
    Quit,
    ShowSetup,
    ShowInspect(InspectState),
}

struct App {
    view: AppView,
    setup: SetupState,
    inspect: Option<InspectState>,
    should_quit: bool,
}

enum PropValue {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    Timestamp(i64),
    Counter(i64),
    Str(String),
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let initial_path = parse_initial_path(&args);

    let mut setup = SetupState {
        mode: SetupMode::Inspect,
        focus: SetupFocus::Path,
        path_input: initial_path.clone().unwrap_or_default(),
        property_input: String::new(),
        properties: Vec::new(),
        selected_property: 0,
        loaded_from_path: None,
        status: String::from("Tab to switch field, Ctrl+S to run, q to quit"),
    };

    if let Some(path) = initial_path {
        match load_editable_properties_from_path(&path) {
            Ok((properties, skipped)) => {
                setup.properties = properties;
                setup.selected_property = setup.properties.len().saturating_sub(1);
                setup.loaded_from_path = Some(path);
                setup.status = if skipped > 0 {
                    format!(
                        "Loaded {} properties from startup file ({skipped} unsupported root values skipped)",
                        setup.properties.len()
                    )
                } else {
                    format!(
                        "Loaded {} properties from startup file",
                        setup.properties.len()
                    )
                };
            }
            Err(err) => {
                setup.status = format!("Could not preload startup file properties: {err}");
            }
        }
    }

    let mut app = App {
        view: AppView::Setup,
        setup,
        inspect: None,
        should_quit: false,
    };

    run_tui(&mut app)
}

fn parse_initial_path(args: &[String]) -> Option<String> {
    match args {
        [single] if single != "inspect" && single != "create" => Some(single.clone()),
        [command, path] if command == "inspect" || command == "create" => Some(path.clone()),
        _ => None,
    }
}

fn load_rows_from_path(path: &str) -> Result<Vec<String>> {
    let bytes = std::fs::read(&path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    let doc = Automerge::load(&bytes).context("Failed to decode Automerge document")?;
    read_root_rows(&doc)
}

fn create_file_with_props(path: &str, props: &[String]) -> Result<()> {
    let mut doc = if std::path::Path::new(path).exists() {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read existing Automerge file at {path}"))?;
        AutoCommit::load(&bytes)
            .with_context(|| format!("Failed to decode existing Automerge file at {path}"))?
    } else {
        AutoCommit::new()
    };

    for prop in props {
        let (key, value) = parse_property(prop)?;
        put_root_value(&mut doc, &key, value)?;
    }

    let bytes = doc.save();
    std::fs::write(path, bytes).with_context(|| format!("Failed to write Automerge file at {path}"))?;
    Ok(())
}

fn parse_property(raw: &str) -> Result<(String, PropValue)> {
    let (key, value_raw) = raw
        .split_once('=')
        .with_context(|| format!("Invalid property '{raw}'. Expected key=value"))?;

    if key.is_empty() {
        anyhow::bail!("Invalid property '{raw}'. Key cannot be empty");
    }

    if let Some((type_hint, typed_value)) = value_raw.split_once(':') {
        let value = parse_typed_value(type_hint, typed_value)
            .with_context(|| format!("Invalid typed value in '{raw}'"))?;
        return Ok((key.to_string(), value));
    }

    Ok((key.to_string(), infer_value(value_raw)))
}

fn parse_typed_value(type_hint: &str, raw: &str) -> Result<PropValue> {
    match type_hint.to_ascii_lowercase().as_str() {
        "str" | "string" => Ok(PropValue::Str(raw.to_string())),
        "int" => Ok(PropValue::Int(raw.parse().context("int parse failed")?)),
        "uint" => Ok(PropValue::Uint(raw.parse().context("uint parse failed")?)),
        "f64" | "float" => Ok(PropValue::Float(raw.parse().context("float parse failed")?)),
        "bool" | "boolean" => Ok(PropValue::Bool(parse_bool(raw)?)),
        "null" => Ok(PropValue::Null),
        "timestamp" => Ok(PropValue::Timestamp(
            raw.parse().context("timestamp parse failed")?,
        )),
        "counter" => Ok(PropValue::Counter(
            raw.parse().context("counter parse failed")?,
        )),
        other => anyhow::bail!("Unsupported type hint '{other}'"),
    }
}

fn infer_value(raw: &str) -> PropValue {
    if raw.eq_ignore_ascii_case("null") {
        return PropValue::Null;
    }
    if let Ok(v) = parse_bool(raw) {
        return PropValue::Bool(v);
    }
    if let Ok(v) = raw.parse::<i64>() {
        return PropValue::Int(v);
    }
    if let Ok(v) = raw.parse::<f64>() {
        return PropValue::Float(v);
    }

    let stripped = strip_matching_quotes(raw);
    PropValue::Str(stripped.to_string())
}

fn parse_bool(raw: &str) -> Result<bool> {
    if raw.eq_ignore_ascii_case("true") {
        Ok(true)
    } else if raw.eq_ignore_ascii_case("false") {
        Ok(false)
    } else {
        anyhow::bail!("boolean must be true or false")
    }
}

fn strip_matching_quotes(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if raw.len() >= 2 {
        let first = bytes[0] as char;
        let last = bytes[raw.len() - 1] as char;
        if (first == '"' && last == '"') || (first == '\'' && last == '\'') {
            return &raw[1..raw.len() - 1];
        }
    }
    raw
}

fn put_root_value(doc: &mut AutoCommit, key: &str, value: PropValue) -> Result<()> {
    match value {
        PropValue::Null => doc.put(ROOT, key, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.put(ROOT, key, v)?,
        PropValue::Int(v) => doc.put(ROOT, key, v)?,
        PropValue::Uint(v) => doc.put(ROOT, key, v)?,
        PropValue::Float(v) => doc.put(ROOT, key, v)?,
        PropValue::Timestamp(v) => doc.put(ROOT, key, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.put(ROOT, key, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.put(ROOT, key, v)?,
    }
    Ok(())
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
        terminal.draw(|frame| render(frame.area(), frame, app))?;

        if let Event::Key(key) = event::read().context("Failed to read terminal event")? {
            if key.kind == KeyEventKind::Press {
                handle_key_event(app, key.code, key.modifiers)?;
            }
        }
    }

    Ok(())
}

fn handle_key_event(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
    let action = match app.view {
        AppView::Setup => handle_setup_keys(&mut app.setup, code, modifiers)?,
        AppView::Inspect => {
            if let Some(inspect) = app.inspect.as_mut() {
                handle_inspect_keys(inspect, code)
            } else {
                UiAction::ShowSetup
            }
        }
    };

    match action {
        UiAction::None => {}
        UiAction::Quit => app.should_quit = true,
        UiAction::ShowSetup => app.view = AppView::Setup,
        UiAction::ShowInspect(inspect) => {
            app.inspect = Some(inspect);
            app.view = AppView::Inspect;
        }
    }

    Ok(())
}

fn handle_inspect_keys(inspect: &mut InspectState, code: KeyCode) -> UiAction {
    match code {
        KeyCode::Char('q') => UiAction::Quit,
        KeyCode::Char('b') => UiAction::ShowSetup,
        KeyCode::Down => {
            let max_scroll = inspect.rows.len().saturating_sub(1) as u16;
            inspect.scroll = inspect.scroll.saturating_add(1).min(max_scroll);
            UiAction::None
        }
        KeyCode::Up => {
            inspect.scroll = inspect.scroll.saturating_sub(1);
            UiAction::None
        }
        _ => UiAction::None,
    }
}

fn handle_setup_keys(
    setup: &mut SetupState,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> Result<UiAction> {
    if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('l')) {
        load_properties_into_setup(setup, true);
        return Ok(UiAction::None);
    }

    if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('s')) {
        return execute_setup_action(setup);
    }

    match code {
        KeyCode::Char('q') => return Ok(UiAction::Quit),
        KeyCode::Tab => setup.focus = next_focus(setup.focus, setup.mode),
        KeyCode::BackTab => setup.focus = prev_focus(setup.focus, setup.mode),
        KeyCode::Left if setup.focus == SetupFocus::Mode => setup.mode = SetupMode::Inspect,
        KeyCode::Right if setup.focus == SetupFocus::Mode => {
            setup.mode = SetupMode::Create;
            load_properties_into_setup(setup, false);
        }
        KeyCode::Enter => {
            if setup.mode == SetupMode::Create
                && setup.focus == SetupFocus::Property
                && !setup.property_input.trim().is_empty()
            {
                add_property_from_input(setup)?;
            } else {
                return execute_setup_action(setup);
            }
        }
        KeyCode::Delete if setup.mode == SetupMode::Create && setup.focus == SetupFocus::Property => {
            if !setup.properties.is_empty() {
                let idx = setup.selected_property.min(setup.properties.len() - 1);
                setup.properties.remove(idx);
                if setup.selected_property > 0 {
                    setup.selected_property -= 1;
                }
                setup.status = String::from("Removed selected property");
            }
        }
        KeyCode::Up if setup.mode == SetupMode::Create && setup.focus == SetupFocus::Property => {
            if !setup.properties.is_empty() {
                setup.selected_property = setup.selected_property.saturating_sub(1);
            }
        }
        KeyCode::Down if setup.mode == SetupMode::Create && setup.focus == SetupFocus::Property => {
            if !setup.properties.is_empty() {
                let max = setup.properties.len().saturating_sub(1);
                setup.selected_property = (setup.selected_property + 1).min(max);
            }
        }
        KeyCode::Backspace => match setup.focus {
            SetupFocus::Path => {
                setup.path_input.pop();
                if setup.mode == SetupMode::Create {
                    setup.loaded_from_path = None;
                    setup.status = String::from("Path changed. Press Ctrl+L to load properties from file");
                }
            }
            SetupFocus::Property if setup.mode == SetupMode::Create => {
                setup.property_input.pop();
            }
            _ => {}
        },
        KeyCode::Char(ch) => match setup.focus {
            SetupFocus::Path => {
                setup.path_input.push(ch);
                if setup.mode == SetupMode::Create {
                    setup.loaded_from_path = None;
                    setup.status = String::from("Path changed. Press Ctrl+L to load properties from file");
                }
            }
            SetupFocus::Property if setup.mode == SetupMode::Create => setup.property_input.push(ch),
            SetupFocus::Mode => {
                if ch == 'i' || ch == 'I' {
                    setup.mode = SetupMode::Inspect;
                } else if ch == 'c' || ch == 'C' {
                    setup.mode = SetupMode::Create;
                    load_properties_into_setup(setup, false);
                }
            }
            _ => {}
        },
        _ => {}
    }

    Ok(UiAction::None)
}

fn add_property_from_input(setup: &mut SetupState) -> Result<()> {
    let prop = setup.property_input.trim().to_string();
    parse_property(&prop)?;
    setup.properties.push(prop);
    setup.property_input.clear();
    setup.selected_property = setup.properties.len().saturating_sub(1);
    setup.loaded_from_path = None;
    setup.status = String::from("Property added");
    Ok(())
}

fn load_properties_into_setup(setup: &mut SetupState, force: bool) {
    if setup.mode != SetupMode::Create {
        return;
    }

    let path = setup.path_input.trim();
    if path.is_empty() {
        setup.status = String::from("Path is required before loading properties");
        return;
    }

    if !force {
        if !setup.properties.is_empty() {
            return;
        }
        if setup.loaded_from_path.as_deref() == Some(path) {
            return;
        }
    }

    match load_editable_properties_from_path(path) {
        Ok((properties, skipped)) => {
            setup.properties = properties;
            setup.selected_property = setup.properties.len().saturating_sub(1);
            setup.loaded_from_path = Some(path.to_string());
            setup.status = if skipped > 0 {
                format!("Loaded {} properties ({skipped} unsupported root values skipped)", setup.properties.len())
            } else {
                format!("Loaded {} properties", setup.properties.len())
            };
        }
        Err(err) => {
            setup.status = format!("Could not load properties: {err}");
        }
    }
}

fn load_editable_properties_from_path(path: &str) -> Result<(Vec<String>, usize)> {
    if !std::path::Path::new(path).exists() {
        return Ok((Vec::new(), 0));
    }

    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    let doc = Automerge::load(&bytes)
        .with_context(|| format!("Failed to decode Automerge file at {path}"))?;

    let mut properties = Vec::new();
    let mut skipped = 0usize;

    for entry in doc.map_range(ROOT, ..) {
        let key = entry.key.to_string();
        match entry.value.into_value() {
            Value::Object(_) => skipped += 1,
            Value::Scalar(scalar) => {
                if let Some(prop) = scalar_to_editable_property(&key, scalar.into_owned()) {
                    properties.push(prop);
                } else {
                    skipped += 1;
                }
            }
        }
    }

    properties.sort();
    Ok((properties, skipped))
}

fn scalar_to_editable_property(key: &str, value: ScalarValue) -> Option<String> {
    match value {
        ScalarValue::Null => Some(format!("{key}=null")),
        ScalarValue::Boolean(v) => Some(format!("{key}={v}")),
        ScalarValue::Bytes(_) => None,
        ScalarValue::Counter(v) => {
            let n: i64 = v.into();
            Some(format!("{key}=counter:{n}"))
        }
        ScalarValue::F64(v) => Some(format!("{key}=f64:{v}")),
        ScalarValue::Int(v) => Some(format!("{key}={v}")),
        ScalarValue::Str(v) => Some(format!("{key}=str:{v}")),
        ScalarValue::Timestamp(v) => Some(format!("{key}=timestamp:{v}")),
        ScalarValue::Uint(v) => Some(format!("{key}=uint:{v}")),
        ScalarValue::Unknown { .. } => None,
    }
}

fn execute_setup_action(setup: &mut SetupState) -> Result<UiAction> {
    let path = setup.path_input.trim();
    if path.is_empty() {
        setup.status = String::from("Path is required");
        return Ok(UiAction::None);
    }

    match setup.mode {
        SetupMode::Inspect => {
            if !setup.properties.is_empty() {
                if let Err(err) = create_file_with_props(path, &setup.properties) {
                    setup.status = format!("Inspect failed while applying staged properties: {err}");
                    return Ok(UiAction::None);
                }
            }

            let rows = match load_rows_from_path(path) {
                Ok(rows) => rows,
                Err(err) => {
                    setup.status = format!("Inspect failed: {err}");
                    return Ok(UiAction::None);
                }
            };
            Ok(UiAction::ShowInspect(InspectState {
                rows,
                scroll: 0,
                path: path.to_string(),
            }))
        }
        SetupMode::Create => {
            if let Err(err) = create_file_with_props(path, &setup.properties) {
                setup.status = format!("Create failed: {err}");
                return Ok(UiAction::None);
            }

            let rows = match load_rows_from_path(path) {
                Ok(rows) => rows,
                Err(err) => {
                    setup.status = format!("Created but inspect failed: {err}");
                    return Ok(UiAction::None);
                }
            };

            Ok(UiAction::ShowInspect(InspectState {
                rows,
                scroll: 0,
                path: path.to_string(),
            }))
        }
    }
}

fn next_focus(current: SetupFocus, mode: SetupMode) -> SetupFocus {
    match (current, mode) {
        (SetupFocus::Mode, SetupMode::Create) => SetupFocus::Path,
        (SetupFocus::Mode, SetupMode::Inspect) => SetupFocus::Path,
        (SetupFocus::Path, SetupMode::Create) => SetupFocus::Property,
        (SetupFocus::Path, SetupMode::Inspect) => SetupFocus::Mode,
        (SetupFocus::Property, _) => SetupFocus::Mode,
    }
}

fn prev_focus(current: SetupFocus, mode: SetupMode) -> SetupFocus {
    match (current, mode) {
        (SetupFocus::Mode, SetupMode::Create) => SetupFocus::Property,
        (SetupFocus::Mode, SetupMode::Inspect) => SetupFocus::Path,
        (SetupFocus::Path, _) => SetupFocus::Mode,
        (SetupFocus::Property, _) => SetupFocus::Path,
    }
}

fn render(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    match app.view {
        AppView::Setup => render_setup(area, frame, &app.setup),
        AppView::Inspect => {
            if let Some(inspect) = &app.inspect {
                render_inspect(area, frame, inspect);
            } else {
                render_setup(area, frame, &app.setup);
            }
        }
    }
}

fn render_setup(area: Rect, frame: &mut ratatui::Frame, setup: &SetupState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(2),
        ])
        .split(area);

    let mode_text = match setup.mode {
        SetupMode::Inspect => "Mode: Inspect",
        SetupMode::Create => "Mode: Create/Update",
    };
    let mode_style = if setup.focus == SetupFocus::Mode {
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };

    let mode_block = Paragraph::new(mode_text)
        .style(mode_style)
        .block(Block::default().borders(Borders::ALL).title("Action"));
    frame.render_widget(mode_block, chunks[0]);

    let path_style = if setup.focus == SetupFocus::Path {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default()
    };
    let path_block = Paragraph::new(setup.path_input.as_str())
        .style(path_style)
        .block(Block::default().borders(Borders::ALL).title("Document Path"));
    frame.render_widget(path_block, chunks[1]);

    let prop_help = if setup.mode == SetupMode::Create {
        "Property Input (key=value or key=type:value, Enter to add)"
    } else {
        "Property Input (switch to Create mode to use)"
    };
    let prop_style = if setup.focus == SetupFocus::Property && setup.mode == SetupMode::Create {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let prop_block = Paragraph::new(setup.property_input.as_str())
        .style(prop_style)
        .block(Block::default().borders(Borders::ALL).title(prop_help));
    frame.render_widget(prop_block, chunks[2]);

    let list_lines: Vec<Line<'_>> = if setup.properties.is_empty() {
        vec![Line::from("(no properties yet)")]
    } else {
        setup
            .properties
            .iter()
            .enumerate()
            .map(|(idx, prop)| {
                if idx == setup.selected_property {
                    Line::styled(format!("> {prop}"), Style::default().fg(Color::Cyan))
                } else {
                    Line::from(format!("  {prop}"))
                }
            })
            .collect()
    };
    let props_block = Paragraph::new(list_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title("Properties (loaded/editable, Delete removes selected)"),
    );
    frame.render_widget(props_block, chunks[3]);

    let hint = "Tab/Shift+Tab switch fields | Left/Right mode | Ctrl+L load existing props | Ctrl+S run | q quit | In inspect: b back";
    let status = format!("{} | {}", hint, setup.status);
    frame.render_widget(Paragraph::new(status), chunks[4]);
}

fn render_inspect(area: Rect, frame: &mut ratatui::Frame, inspect: &InspectState) {
    let title = format!("Automerge Inspector - {} (q quit, b back)", inspect.path);
    let lines: Vec<Line<'_>> = if inspect.rows.is_empty() {
        vec![Line::from("(root object is empty)")]
    } else {
        inspect
            .rows
            .iter()
            .map(|row| Line::from(row.as_str()))
            .collect()
    };

    let paragraph = Paragraph::new(lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(title)
                .title_style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .scroll((inspect.scroll, 0));

    frame.render_widget(paragraph, area);
}

fn read_root_rows(doc: &Automerge) -> Result<Vec<String>> {
    let mut rows = Vec::new();

    for entry in doc.map_range(ROOT, ..) {
        let key = entry.key.to_string();
        let id = entry.id();
        let value_text = format_value(entry.value.into_value());
        rows.push(format!("{key}: {value_text} [{id}]"));
    }

    rows.sort();
    Ok(rows)
}

fn format_value(value: Value<'_>) -> String {
    match value {
        Value::Object(obj_type) => format!("<{obj_type:?}>"),
        Value::Scalar(scalar) => format_scalar(scalar.into_owned()),
    }
}

fn format_scalar(value: ScalarValue) -> String {
    match value {
        ScalarValue::Null => "null (Null)".to_string(),
        ScalarValue::Boolean(v) => format!("{v} (Bool)"),
        ScalarValue::Bytes(v) => format!("{} bytes (Bytes)", v.len()),
        ScalarValue::Counter(v) => format!("{} (Counter)", v),
        ScalarValue::F64(v) => format!("{v} (F64)"),
        ScalarValue::Int(v) => format!("{v} (Int)"),
        ScalarValue::Str(v) => format!("\"{v}\" (Str)"),
        ScalarValue::Timestamp(v) => format!("{v} (Timestamp ms)"),
        ScalarValue::Uint(v) => format!("{v} (Uint)"),
        ScalarValue::Unknown { type_code, bytes } => {
            format!("unknown type {type_code} ({} bytes)", bytes.len())
        }
    }
}
