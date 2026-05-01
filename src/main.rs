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
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CurrentScreen {
    Main,
    Editing,
    Inspect,
    Exiting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditingField {
    Key,
    Type,
    Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueType {
    Auto,
    Str,
    Int,
    Uint,
    F64,
    Bool,
    Null,
    Timestamp,
    Counter,
}

impl ValueType {
    const ALL: [ValueType; 9] = [
        ValueType::Auto,
        ValueType::Str,
        ValueType::Int,
        ValueType::Uint,
        ValueType::F64,
        ValueType::Bool,
        ValueType::Null,
        ValueType::Timestamp,
        ValueType::Counter,
    ];

    fn as_str(self) -> &'static str {
        match self {
            ValueType::Auto => "auto",
            ValueType::Str => "str",
            ValueType::Int => "int",
            ValueType::Uint => "uint",
            ValueType::F64 => "f64",
            ValueType::Bool => "bool",
            ValueType::Null => "null",
            ValueType::Timestamp => "timestamp",
            ValueType::Counter => "counter",
        }
    }

    fn from_type_hint(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "str" | "string" => Some(ValueType::Str),
            "int" => Some(ValueType::Int),
            "uint" => Some(ValueType::Uint),
            "f64" | "float" => Some(ValueType::F64),
            "bool" | "boolean" => Some(ValueType::Bool),
            "null" => Some(ValueType::Null),
            "timestamp" => Some(ValueType::Timestamp),
            "counter" => Some(ValueType::Counter),
            _ => None,
        }
    }
}

struct App {
    current_screen: CurrentScreen,
    previous_screen: CurrentScreen,

    path_input: String,
    properties: Vec<String>,
    selected_property: usize,
    loaded_from_path: Option<String>,

    key_input: String,
    value_input: String,
    value_type: ValueType,
    currently_editing: Option<EditingField>,

    inspect_rows: Vec<String>,
    inspect_scroll: u16,

    status: String,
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

    let mut app = App {
        current_screen: CurrentScreen::Main,
        previous_screen: CurrentScreen::Main,

        path_input: initial_path.unwrap_or_default(),
        properties: Vec::new(),
        selected_property: 0,
        loaded_from_path: None,

        key_input: String::new(),
        value_input: String::new(),
        value_type: ValueType::Auto,
        currently_editing: None,

        inspect_rows: Vec::new(),
        inspect_scroll: 0,

        status: String::from("r: reload  e: new pair  Enter: edit selected  s: save  i: inspect"),
        should_quit: false,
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
    match app.current_screen {
        CurrentScreen::Main => handle_main_keys(app, code),
        CurrentScreen::Editing => handle_editing_keys(app, code),
        CurrentScreen::Inspect => handle_inspect_keys(app, code),
        CurrentScreen::Exiting => handle_exit_keys(app, code),
    }

    if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c')) {
        app.should_quit = true;
    }

    Ok(())
}

fn handle_main_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('q') => app.enter_exit_prompt(),
        KeyCode::Char('r') => app.reload_properties_from_disk(),
        KeyCode::Char('s') => app.save_properties_to_disk(),
        KeyCode::Char('i') => app.open_inspect(),
        KeyCode::Char('e') => app.start_new_pair_editing(),
        KeyCode::Enter => app.start_edit_selected_pair(),
        KeyCode::Delete => app.remove_selected_property(),
        KeyCode::Up => {
            app.selected_property = app.selected_property.saturating_sub(1);
        }
        KeyCode::Down => {
            if !app.properties.is_empty() {
                let max = app.properties.len().saturating_sub(1);
                app.selected_property = (app.selected_property + 1).min(max);
            }
        }
        KeyCode::Backspace => {
            app.path_input.pop();
            app.loaded_from_path = None;
        }
        KeyCode::Char(ch) => {
            app.path_input.push(ch);
            app.loaded_from_path = None;
        }
        _ => {}
    }
}

fn handle_editing_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Esc => {
            app.current_screen = CurrentScreen::Main;
            app.currently_editing = None;
            app.status = String::from("Editing canceled");
        }
        KeyCode::Tab => app.toggle_editing_field(),
        KeyCode::Enter => {
            if matches!(app.currently_editing, Some(EditingField::Key)) {
                app.currently_editing = Some(EditingField::Type);
            } else if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.currently_editing = Some(EditingField::Value);
            } else {
                app.commit_current_pair();
            }
        }
        KeyCode::Left => {
            if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.step_value_type(-1);
            }
        }
        KeyCode::Right => {
            if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.step_value_type(1);
            }
        }
        KeyCode::Backspace => match app.currently_editing {
            Some(EditingField::Key) => {
                app.key_input.pop();
            }
            Some(EditingField::Value) => {
                app.value_input.pop();
            }
            Some(EditingField::Type) => {}
            None => {}
        },
        KeyCode::Char(ch) => match app.currently_editing {
            Some(EditingField::Key) => app.key_input.push(ch),
            Some(EditingField::Value) => app.value_input.push(ch),
            Some(EditingField::Type) => {
                if ch == 'a' || ch == 'A' {
                    app.value_type = ValueType::Auto;
                } else if ch == 's' || ch == 'S' {
                    app.value_type = ValueType::Str;
                } else if ch == 'i' || ch == 'I' {
                    app.value_type = ValueType::Int;
                } else if ch == 'u' || ch == 'U' {
                    app.value_type = ValueType::Uint;
                } else if ch == 'f' || ch == 'F' {
                    app.value_type = ValueType::F64;
                } else if ch == 'b' || ch == 'B' {
                    app.value_type = ValueType::Bool;
                } else if ch == 'n' || ch == 'N' {
                    app.value_type = ValueType::Null;
                } else if ch == 't' || ch == 'T' {
                    app.value_type = ValueType::Timestamp;
                } else if ch == 'c' || ch == 'C' {
                    app.value_type = ValueType::Counter;
                }
            }
            None => {}
        },
        _ => {}
    }
}

fn detect_editor_value_type(raw_value: &str) -> (ValueType, String) {
    if raw_value.eq_ignore_ascii_case("null") {
        return (ValueType::Null, String::new());
    }

    if let Some((hint, typed)) = raw_value.split_once(':') {
        if let Some(value_type) = ValueType::from_type_hint(hint) {
            if value_type == ValueType::Null {
                return (ValueType::Null, String::new());
            }
            return (value_type, typed.to_string());
        }
    }

    (ValueType::Auto, raw_value.to_string())
}

fn build_property_string(key: &str, value_input: &str, value_type: ValueType) -> Result<String> {
    let raw = value_input.trim();

    let pair = match value_type {
        ValueType::Auto => format!("{key}={raw}"),
        ValueType::Str => format!("{key}=str:{raw}"),
        ValueType::Int => {
            raw.parse::<i64>().context("Expected int")?;
            format!("{key}=int:{raw}")
        }
        ValueType::Uint => {
            raw.parse::<u64>().context("Expected uint")?;
            format!("{key}=uint:{raw}")
        }
        ValueType::F64 => {
            raw.parse::<f64>().context("Expected f64")?;
            format!("{key}=f64:{raw}")
        }
        ValueType::Bool => {
            parse_bool(raw).context("Expected bool (true/false)")?;
            format!("{key}=bool:{raw}")
        }
        ValueType::Null => format!("{key}=null"),
        ValueType::Timestamp => {
            raw.parse::<i64>().context("Expected timestamp as i64")?;
            format!("{key}=timestamp:{raw}")
        }
        ValueType::Counter => {
            raw.parse::<i64>().context("Expected counter as i64")?;
            format!("{key}=counter:{raw}")
        }
    };

    parse_property(&pair).context("Resulting key/value is not valid")?;
    Ok(pair)
}

fn handle_inspect_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('q') => app.enter_exit_prompt(),
        KeyCode::Char('b') | KeyCode::Esc => app.current_screen = CurrentScreen::Main,
        KeyCode::Up => {
            app.inspect_scroll = app.inspect_scroll.saturating_sub(1);
        }
        KeyCode::Down => {
            let max = app.inspect_rows.len().saturating_sub(1) as u16;
            app.inspect_scroll = app.inspect_scroll.saturating_add(1).min(max);
        }
        _ => {}
    }
}

fn handle_exit_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('y') => app.should_quit = true,
        KeyCode::Char('n') | KeyCode::Char('q') | KeyCode::Esc => {
            app.current_screen = app.previous_screen;
        }
        _ => {}
    }
}

impl App {
    fn enter_exit_prompt(&mut self) {
        self.previous_screen = self.current_screen;
        self.current_screen = CurrentScreen::Exiting;
    }

    fn start_new_pair_editing(&mut self) {
        self.key_input.clear();
        self.value_input.clear();
        self.value_type = ValueType::Auto;
        self.currently_editing = Some(EditingField::Key);
        self.current_screen = CurrentScreen::Editing;
    }

    fn start_edit_selected_pair(&mut self) {
        let Some(prop) = self.properties.get(self.selected_property).cloned() else {
            self.status = String::from("No property selected");
            return;
        };

        let Some((key, value)) = split_property(&prop) else {
            self.status = String::from("Selected property is invalid");
            return;
        };

        self.key_input = key.to_string();
        let (detected_type, editor_value) = detect_editor_value_type(value);
        self.value_type = detected_type;
        self.value_input = editor_value;
        self.currently_editing = Some(EditingField::Value);
        self.current_screen = CurrentScreen::Editing;
    }

    fn toggle_editing_field(&mut self) {
        self.currently_editing = match self.currently_editing {
            Some(EditingField::Key) => Some(EditingField::Type),
            Some(EditingField::Type) => Some(EditingField::Value),
            Some(EditingField::Value) => Some(EditingField::Key),
            None => Some(EditingField::Key),
        };
    }

    fn step_value_type(&mut self, delta: isize) {
        let current_idx = ValueType::ALL
            .iter()
            .position(|t| *t == self.value_type)
            .unwrap_or(0);
        let len = ValueType::ALL.len() as isize;
        let mut next = current_idx as isize + delta;
        if next < 0 {
            next = len - 1;
        }
        if next >= len {
            next = 0;
        }
        self.value_type = ValueType::ALL[next as usize];
    }

    fn commit_current_pair(&mut self) {
        let key = self.key_input.trim();
        if key.is_empty() {
            self.status = String::from("Key cannot be empty");
            return;
        }

        let pair = match build_property_string(key, &self.value_input, self.value_type) {
            Ok(pair) => pair,
            Err(err) => {
                self.status = format!("Validation failed: {err}");
                return;
            }
        };

        if let Some(idx) = self.properties.iter().position(|p| property_key(p) == key) {
            self.properties[idx] = pair;
            self.selected_property = idx;
            self.status = format!("Updated property '{key}'");
        } else {
            self.properties.push(pair);
            self.selected_property = self.properties.len().saturating_sub(1);
            self.status = format!("Added property '{key}'");
        }

        self.key_input.clear();
        self.value_input.clear();
        self.currently_editing = None;
        self.loaded_from_path = None;
        self.current_screen = CurrentScreen::Main;
    }

    fn remove_selected_property(&mut self) {
        if self.properties.is_empty() {
            self.status = String::from("No property to remove");
            return;
        }

        let idx = self.selected_property.min(self.properties.len() - 1);
        let removed_key = property_key(&self.properties[idx]).to_string();
        self.properties.remove(idx);
        if self.selected_property > 0 {
            self.selected_property -= 1;
        }
        self.loaded_from_path = None;
        self.status = format!("Removed property '{removed_key}'");
    }

    fn reload_properties_from_disk(&mut self) {
        let path = self.path_input.trim();
        if path.is_empty() {
            self.status = String::from("Path is required");
            return;
        }

        match load_editable_properties_from_path(path) {
            Ok((properties, skipped)) => {
                self.properties = properties;
                self.selected_property = self.properties.len().saturating_sub(1);
                self.loaded_from_path = Some(path.to_string());
                self.status = if skipped > 0 {
                    format!("Loaded {} properties ({skipped} unsupported skipped)", self.properties.len())
                } else {
                    format!("Loaded {} properties", self.properties.len())
                };
            }
            Err(err) => {
                self.status = format!("Reload failed: {err}");
            }
        }
    }

    fn save_properties_to_disk(&mut self) {
        let path = self.path_input.trim();
        if path.is_empty() {
            self.status = String::from("Path is required");
            return;
        }

        match create_file_with_props(path, &self.properties) {
            Ok(()) => {
                self.loaded_from_path = Some(path.to_string());
                self.status = format!("Saved {} properties", self.properties.len());
            }
            Err(err) => {
                self.status = format!("Save failed: {err}");
            }
        }
    }

    fn open_inspect(&mut self) {
        let path = self.path_input.trim().to_string();
        if path.is_empty() {
            self.status = String::from("Path is required");
            return;
        }

        if let Err(err) = create_file_with_props(&path, &self.properties) {
            self.status = format!("Could not apply staged properties: {err}");
            return;
        }

        match load_rows_from_path(&path) {
            Ok(rows) => {
                self.inspect_rows = rows;
                self.inspect_scroll = 0;
                self.current_screen = CurrentScreen::Inspect;
                self.status = String::from("Inspecting document");
            }
            Err(err) => {
                self.status = format!("Inspect failed: {err}");
            }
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

fn render(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    match app.current_screen {
        CurrentScreen::Main | CurrentScreen::Editing => render_main(area, frame, app),
        CurrentScreen::Inspect => render_inspect(area, frame, app),
        CurrentScreen::Exiting => match app.previous_screen {
            CurrentScreen::Inspect => render_inspect(area, frame, app),
            _ => render_main(area, frame, app),
        },
    }

    if app.current_screen == CurrentScreen::Editing {
        render_editing_popup(area, frame, app);
    }

    if app.current_screen == CurrentScreen::Exiting {
        render_exit_popup(area, frame);
    }
}

fn render_main(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
        .split(area);

    let title = Paragraph::new(Line::from(vec![
        Span::styled("Automerge Editor", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
        Span::raw(" | Path: "),
        Span::styled(app.path_input.as_str(), Style::default().fg(Color::Yellow)),
    ]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(title, chunks[0]);

    let list_items: Vec<ListItem<'_>> = if app.properties.is_empty() {
        vec![ListItem::new(Line::from("(no properties yet)"))]
    } else {
        app.properties
            .iter()
            .map(|p| ListItem::new(Line::from(p.as_str())))
            .collect()
    };

    let list = List::new(list_items)
        .block(Block::default().borders(Borders::ALL).title("Properties"))
        .highlight_style(Style::default().fg(Color::Black).bg(Color::LightGreen).add_modifier(Modifier::BOLD))
        .highlight_symbol("> ");

    let mut list_state = ListState::default();
    if !app.properties.is_empty() {
        list_state.select(Some(app.selected_property.min(app.properties.len() - 1)));
    }
    frame.render_stateful_widget(list, chunks[1], &mut list_state);

    let footer_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let mode_line = Line::from(vec![
        Span::styled("Main Mode", Style::default().fg(Color::Green)),
        Span::raw(" | "),
        Span::styled(app.status.as_str(), Style::default().fg(Color::Cyan)),
    ]);
    let mode_footer = Paragraph::new(mode_line).block(Block::default().borders(Borders::ALL));
    frame.render_widget(mode_footer, footer_chunks[0]);

    let hint_line = Line::from(vec![Span::styled(
        "q:quit e:new Enter:edit del:remove s:save r:reload i:inspect",
        Style::default().fg(Color::LightRed),
    )]);
    let key_footer = Paragraph::new(hint_line).block(Block::default().borders(Borders::ALL));
    frame.render_widget(key_footer, footer_chunks[1]);
}

fn render_inspect(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1), Constraint::Length(3)])
        .split(area);

    let title = Paragraph::new(Line::from(vec![
        Span::styled("Automerge Inspect", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
        Span::raw(" | Path: "),
        Span::styled(app.path_input.as_str(), Style::default().fg(Color::Cyan)),
    ]))
    .block(Block::default().borders(Borders::ALL));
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
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Root Fields")
                .title_style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .scroll((app.inspect_scroll, 0));

    frame.render_widget(paragraph, chunks[1]);

    let footer_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let mode_footer = Paragraph::new(Line::from(vec![
        Span::styled("Inspect Mode", Style::default().fg(Color::Yellow)),
        Span::raw(" | "),
        Span::styled(app.status.as_str(), Style::default().fg(Color::Cyan)),
    ]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(mode_footer, footer_chunks[0]);

    let key_footer = Paragraph::new(Line::from(vec![Span::styled(
        "b/esc:back  q:quit  up/down:scroll",
        Style::default().fg(Color::LightRed),
    )]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(key_footer, footer_chunks[1]);
}

fn render_editing_popup(area: Rect, frame: &mut ratatui::Frame, app: &App) {
    let popup_area = centered_rect(70, 30, area);
    frame.render_widget(Clear, popup_area);

    let popup_block = Block::default()
        .title("Edit Property")
        .borders(Borders::ALL)
        .style(Style::default().bg(Color::DarkGray));
    frame.render_widget(popup_block, popup_area);

    let popup_chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(popup_area);

    let mut key_block = Block::default().title("Key").borders(Borders::ALL);
    let mut type_block = Block::default().title("Type").borders(Borders::ALL);
    let mut value_block = Block::default().title("Value").borders(Borders::ALL);
    let active_style = Style::default().bg(Color::LightYellow).fg(Color::Black);

    match app.currently_editing {
        Some(EditingField::Key) => key_block = key_block.style(active_style),
        Some(EditingField::Type) => type_block = type_block.style(active_style),
        Some(EditingField::Value) => value_block = value_block.style(active_style),
        None => {}
    }

    let key_paragraph = Paragraph::new(app.key_input.as_str()).block(key_block);
    frame.render_widget(key_paragraph, popup_chunks[0]);

    let type_paragraph = Paragraph::new(format!("< {} >   (Left/Right)", app.value_type.as_str()))
        .block(type_block);
    frame.render_widget(type_paragraph, popup_chunks[1]);

    let value_paragraph = Paragraph::new(app.value_input.as_str()).block(value_block);
    frame.render_widget(value_paragraph, popup_chunks[2]);

    let help = Paragraph::new("Tab: switch field | Enter: next/save | Left/Right: type | Esc: cancel")
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(help, popup_chunks[3]);
}

fn render_exit_popup(area: Rect, frame: &mut ratatui::Frame) {
    let popup_area = centered_rect(40, 20, area);
    frame.render_widget(Clear, popup_area);

    let popup = Paragraph::new("Exit without further changes? (y/n)")
        .style(Style::default().fg(Color::White).bg(Color::DarkGray))
        .block(Block::default().title("Confirm Exit").borders(Borders::ALL));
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

fn split_property(prop: &str) -> Option<(&str, &str)> {
    prop.split_once('=')
}

fn property_key(prop: &str) -> &str {
    split_property(prop).map(|(k, _)| k).unwrap_or("")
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
