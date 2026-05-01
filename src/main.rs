use std::env;
use std::io;
use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::{Context, Result};
use automerge::transaction::Transactable;
use automerge::{AutoCommit, Automerge, ChangeHash, ObjType, ROOT, ReadDoc, ScalarValue, Value};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;

#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    fg: Color,
    muted: Color,
    disabled: Color,
    green: Color,
    yellow: Color,
    cyan: Color,
    orange: Color,
    purple: Color,
    selection_bg: Color,
    input_active_bg: Color,
    input_active_fg: Color,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeKind {
    Monokai,
    TokyoMidnight,
}

impl ThemeKind {
    fn as_str(self) -> &'static str {
        match self {
            ThemeKind::Monokai => "Monokai",
            ThemeKind::TokyoMidnight => "Tokyo Midnight",
        }
    }

    fn toggled(self) -> Self {
        match self {
            ThemeKind::Monokai => ThemeKind::TokyoMidnight,
            ThemeKind::TokyoMidnight => ThemeKind::Monokai,
        }
    }

    fn from_raw(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "monokai" => Some(ThemeKind::Monokai),
            "tokyo-midnight" | "tokyo_midnight" | "tokyomidnight" | "tokyo midnight" => {
                Some(ThemeKind::TokyoMidnight)
            }
            _ => None,
        }
    }

    fn as_config_value(self) -> &'static str {
        match self {
            ThemeKind::Monokai => "monokai",
            ThemeKind::TokyoMidnight => "tokyo-midnight",
        }
    }
}

const THEME_ENV_VAR: &str = "AUTOMERGE_TUI_THEME";

fn theme_config_path() -> Option<PathBuf> {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        let xdg = xdg.trim();
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("automerge-tui").join("theme"));
        }
    }

    env::var("HOME")
        .ok()
        .map(|home| PathBuf::from(home).join(".config").join("automerge-tui").join("theme"))
}

fn load_theme_from_config() -> Option<ThemeKind> {
    let path = theme_config_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    ThemeKind::from_raw(&raw)
}

fn load_initial_theme() -> ThemeKind {
    if let Ok(raw) = env::var(THEME_ENV_VAR) {
        if let Some(theme) = ThemeKind::from_raw(&raw) {
            return theme;
        }
    }

    load_theme_from_config().unwrap_or(ThemeKind::Monokai)
}

fn save_theme_to_config(theme: ThemeKind) -> Result<()> {
    let Some(path) = theme_config_path() else {
        anyhow::bail!("Could not resolve config directory");
    };

    let Some(parent) = path.parent() else {
        anyhow::bail!("Could not resolve config parent directory");
    };

    std::fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create config directory at {}", parent.display()))?;
    std::fs::write(&path, theme.as_config_value())
        .with_context(|| format!("Failed to write theme config at {}", path.display()))?;
    Ok(())
}

fn palette(theme: ThemeKind) -> Palette {
    match theme {
        ThemeKind::Monokai => Palette {
            bg: Color::Rgb(39, 40, 34),
            fg: Color::Rgb(248, 248, 242),
            muted: Color::Rgb(117, 113, 94),
            disabled: Color::Rgb(97, 94, 84),
            green: Color::Rgb(166, 226, 46),
            yellow: Color::Rgb(230, 219, 116),
            cyan: Color::Rgb(102, 217, 239),
            orange: Color::Rgb(253, 151, 31),
            purple: Color::Rgb(174, 129, 255),
            selection_bg: Color::Rgb(73, 72, 62),
            input_active_bg: Color::Rgb(230, 219, 116),
            input_active_fg: Color::Rgb(39, 40, 34),
        },
        ThemeKind::TokyoMidnight => Palette {
            bg: Color::Rgb(26, 27, 38),
            fg: Color::Rgb(192, 202, 245),
            muted: Color::Rgb(86, 95, 137),
            disabled: Color::Rgb(65, 72, 104),
            green: Color::Rgb(158, 206, 106),
            yellow: Color::Rgb(224, 175, 104),
            cyan: Color::Rgb(125, 207, 255),
            orange: Color::Rgb(255, 158, 100),
            purple: Color::Rgb(187, 154, 247),
            selection_bg: Color::Rgb(41, 46, 66),
            input_active_bg: Color::Rgb(41, 46, 66),
            input_active_fg: Color::Rgb(224, 175, 104),
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CurrentScreen {
    Main,
    Editing,
    PathPrompt,
    Inspect,
    Exiting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathPromptAction {
    Reload,
    Save,
    Inspect,
}

impl PathPromptAction {
    fn as_str(self) -> &'static str {
        match self {
            PathPromptAction::Reload => "reload",
            PathPromptAction::Save => "save",
            PathPromptAction::Inspect => "inspect",
        }
    }

    fn title_str(self) -> &'static str {
        match self {
            PathPromptAction::Reload => "Path Required (reload)",
            PathPromptAction::Save => "Path Required (save)",
            PathPromptAction::Inspect => "Path Required (inspect)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditingField {
    Key,
    Kind,
    Type,
    Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Scalar,
    Text,
    Map,
    List,
}

impl EntryKind {
    const ALL: [EntryKind; 4] = [EntryKind::Scalar, EntryKind::Text, EntryKind::Map, EntryKind::List];

    fn as_str(self) -> &'static str {
        match self {
            EntryKind::Scalar => "scalar",
            EntryKind::Text => "text",
            EntryKind::Map => "map",
            EntryKind::List => "list",
        }
    }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectMode {
    Simple,
    Debug,
}

impl InspectMode {
    fn as_str(self) -> &'static str {
        match self {
            InspectMode::Simple => "simple",
            InspectMode::Debug => "debug",
        }
    }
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
}

struct App {
    current_screen: CurrentScreen,
    previous_screen: CurrentScreen,

    path_input: String,
    entries: Vec<RootEntry>,
    nav_path: Vec<String>,
    nav_is_list_stack: Vec<bool>,
    nav_selection_stack: Vec<usize>,
    selected_property: usize,
    loaded_from_path: Option<String>,

    key_input: String,
    value_input: String,
    editing_kind: EntryKind,
    editing_index: Option<usize>,
    value_type: ValueType,
    currently_editing: Option<EditingField>,

    inspect_rows: Vec<String>,
    inspect_scroll: u16,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
    inspect_version_count: usize,
    inspect_target_nav_path: Vec<String>,
    inspect_target_key: Option<String>,
    inspect_doc_bytes: Vec<u8>,

    path_prompt_input: String,
    path_prompt_action: Option<PathPromptAction>,

    status: String,
    should_quit: bool,
    theme_kind: ThemeKind,
}

#[derive(Clone)]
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

#[derive(Clone)]
enum RootValue {
    Scalar(PropValue),
    Map(Vec<RootEntry>),
    List(Vec<RootEntry>),
    Text(String),
    Table(Vec<RootEntry>),
}

#[derive(Clone)]
struct RootEntry {
    key: String,
    value: RootValue,
}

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

fn load_inspect_rows_from_path(
    path: &str,
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    load_inspect_rows_from_bytes(
        &bytes,
        nav_path,
        selected_key,
        inspect_mode,
        inspect_version_index,
    )
}

fn load_inspect_rows_from_bytes(
    bytes: &[u8],
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let doc = Automerge::load(&bytes).context("Failed to decode Automerge document")?;
    load_inspect_rows_from_doc(&doc, nav_path, selected_key, inspect_mode, inspect_version_index)
}

fn load_inspect_rows_from_doc(
    doc: &Automerge,
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let changes = doc.get_changes(&[]);
    let version_count = changes.len() + 1;
    let version_idx = inspect_version_index.min(changes.len());
    let selected_change_pos = if version_idx == 0 {
        None
    } else {
        Some(changes.len() - version_idx)
    };
    let version_heads: Option<Vec<ChangeHash>> = if version_idx == 0 {
        None
    } else {
        selected_change_pos.map(|pos| vec![changes[pos].hash()])
    };
    let version_label = if version_idx == 0 {
        String::from("current-heads")
    } else {
        format!("change-{}", version_idx)
    };

    let mut rows = Vec::new();
    rows.push(format!(
        "=== Automerge Inspect ({}, {}) ===",
        inspect_mode.as_str(),
        version_label
    ));

    let mut target_segments = nav_path.to_vec();
    if let Some(key) = selected_key {
        target_segments.push(key.to_string());
    }
    let target_path = if target_segments.is_empty() {
        String::from("root")
    } else {
        format!("root/{}", target_segments.join("/"))
    };
    rows.push(format!("Target path: {target_path}"));
    rows.push(format!("Version index: {version_idx}/{}", changes.len()));

    let stats = doc.stats();
    rows.push(format!("Doc stats: ops={}", stats.num_ops));

    let heads = version_heads.clone().unwrap_or_else(|| doc.get_heads());
    rows.push(format!("Heads ({}):", heads.len()));
    for head in &heads {
        rows.push(format!("  {:?}", head));
    }

    rows.push(format!("Changes available: {}", changes.len()));

    if let Some(selected_key) = selected_key {
        rows.push(String::new());
        rows.push(String::from("--- Highlighted Value Snapshot ---"));

        let parent_obj = resolve_obj_at_heads(&doc, nav_path, version_heads.as_deref())?;
        match parent_obj {
            Some(parent_obj) => {
                let current = if let Some(heads) = version_heads.as_deref() {
                    get_prop_at_dynamic(doc, &parent_obj, selected_key, heads)?
                } else {
                    get_prop_dynamic(doc, &parent_obj, selected_key)?
                };
                let all_conflicts = if let Some(heads) = version_heads.as_deref() {
                    get_all_prop_at_dynamic(doc, &parent_obj, selected_key, heads)?
                } else {
                    get_all_prop_dynamic(doc, &parent_obj, selected_key)?
                };

                if let Some((value, exid)) = current {
                    rows.push(format!("Selected key: {selected_key}"));
                    rows.push(format!("Resolved id: {exid}"));
                    rows.push(format!("Value: {}", format_value(value)));
                } else {
                    rows.push(format!("Selected key '{selected_key}' not found at chosen version"));
                }
                rows.push(format!("Conflict values: {}", all_conflicts.len()));
                for (idx, (value, exid)) in all_conflicts.iter().enumerate() {
                    rows.push(format!("  conflict[{idx}] id={exid} value={}", format_value(value.clone())));
                }
            }
            None => {
                rows.push(String::from("Could not resolve parent path for highlighted selection"));
            }
        }

        if inspect_mode == InspectMode::Debug {
            rows.push(String::new());
            rows.push(String::from("--- Highlighted Value Timeline (By Change Head) ---"));

            let mut previous_snapshot = String::new();
            let mut has_previous = false;
            for (idx, change) in changes.iter().enumerate().rev() {
                let one_head = [change.hash()];
                let snapshot = value_snapshot_for_heads(doc, nav_path, selected_key, &one_head)?;
                let changed = !has_previous || snapshot != previous_snapshot;
                let marker = if changed { "*" } else { " " };
                let display_version = changes.len() - idx;
                let selected_marker = if version_idx == display_version {
                    "<selected>"
                } else {
                    ""
                };

                rows.push(format!(
                    "{} v#{} {} hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={}",
                    marker,
                    display_version,
                    selected_marker,
                    change.hash(),
                    change.seq(),
                    change.actor_id(),
                    change.timestamp(),
                    change.deps().len(),
                    change.start_op(),
                    change.max_op(),
                    change.len(),
                ));
                rows.push(format!("    value={snapshot}"));
                if let Some(message) = change.message() {
                    rows.push(format!("    message={message}"));
                }
                if !change.deps().is_empty() {
                    rows.push(format!("    deps={:?}", change.deps()));
                }

                previous_snapshot = snapshot;
                has_previous = true;
            }
        }
    } else {
        rows.push(String::new());
        rows.push(String::from("No highlighted entry at this level; showing root summary."));
        if let Some(heads) = version_heads.as_deref() {
            rows.extend(read_root_rows_at(doc, heads)?);
        } else {
            rows.extend(read_root_rows(doc)?);
        }
    }

    if inspect_mode == InspectMode::Debug {
        rows.push(String::new());
        rows.push(String::from("--- Full Change Metadata ---"));
        for (idx, change) in changes.iter().enumerate().rev() {
            let display_version = changes.len() - idx;
            let selected_marker = if version_idx == display_version {
                " <selected>"
            } else {
                ""
            };
            rows.push(format!(
                "v#{}{} hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={} raw_bytes={} extra_bytes={}",
                display_version,
                selected_marker,
                change.hash(),
                change.seq(),
                change.actor_id(),
                change.timestamp(),
                change.deps().len(),
                change.start_op(),
                change.max_op(),
                change.len(),
                change.raw_bytes().len(),
                change.extra_bytes().len(),
            ));
            if let Some(message) = change.message() {
                rows.push(format!("  message={message}"));
            }
            if !change.deps().is_empty() {
                rows.push(format!("  deps={:?}", change.deps()));
            }
        }
    } else if version_idx > 0 {
        if let Some(pos) = selected_change_pos {
            let change = &changes[pos];
            rows.push(String::new());
            rows.push(String::from("--- Selected Version Metadata ---"));
            rows.push(format!(
                "hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={}",
                change.hash(),
                change.seq(),
                change.actor_id(),
                change.timestamp(),
                change.deps().len(),
                change.start_op(),
                change.max_op(),
                change.len(),
            ));
            if let Some(message) = change.message() {
                rows.push(format!("message={message}"));
            }
        }
    }

    Ok((rows, version_count))
}

fn build_preview_doc_bytes(path: &str, entries: &[RootEntry]) -> Result<Vec<u8>> {
    let mut doc = if std::path::Path::new(path).exists() {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read existing Automerge file at {path}"))?;
        AutoCommit::load(&bytes)
            .with_context(|| format!("Failed to decode existing Automerge file at {path}"))?
    } else {
        AutoCommit::new()
    };

    sync_root_keys(&mut doc, entries)?;
    for entry in entries {
        put_root_entry(&mut doc, entry)?;
    }

    Ok(doc.save())
}

fn create_file_with_props(path: &str, entries: &[RootEntry]) -> Result<()> {
    let mut doc = if std::path::Path::new(path).exists() {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read existing Automerge file at {path}"))?;
        AutoCommit::load(&bytes)
            .with_context(|| format!("Failed to decode existing Automerge file at {path}"))?
    } else {
        AutoCommit::new()
    };

    sync_root_keys(&mut doc, entries)?;

    for entry in entries {
        put_root_entry(&mut doc, entry)?;
    }

    let bytes = doc.save();
    std::fs::write(path, bytes).with_context(|| format!("Failed to write Automerge file at {path}"))?;
    Ok(())
}

fn sync_root_keys(doc: &mut AutoCommit, entries: &[RootEntry]) -> Result<()> {
    let desired_keys: HashSet<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
    let existing_keys: Vec<String> = doc
        .map_range(ROOT, ..)
        .map(|item| item.key.to_string())
        .collect();

    for key in existing_keys {
        if !desired_keys.contains(key.as_str()) {
            doc.delete(ROOT, key.as_str())?;
        }
    }

    Ok(())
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

fn put_root_entry(doc: &mut AutoCommit, entry: &RootEntry) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => put_root_value(doc, &entry.key, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Map)
                .with_context(|| format!("Failed to create map '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::List)
                .with_context(|| format!("Failed to create list '{}'", entry.key))?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(_text) => {
            let text_obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Text)
                .with_context(|| format!("Failed to create text '{}'", entry.key))?;
            if let RootValue::Text(text) = &entry.value {
                doc.splice_text(&text_obj, 0, 0, text)
                    .with_context(|| format!("Failed to write text '{}'", entry.key))?;
            }
        }
        RootValue::Table(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Table)
                .with_context(|| format!("Failed to create table '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_entry_in_map(doc: &mut AutoCommit, parent: &automerge::ObjId, entry: &RootEntry) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => put_scalar_in_map(doc, parent, &entry.key, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Map)
                .with_context(|| format!("Failed to create nested map '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::List)
                .with_context(|| format!("Failed to create nested list '{}'", entry.key))?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(text) => {
            let text_obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Text)
                .with_context(|| format!("Failed to create nested text '{}'", entry.key))?;
            doc.splice_text(&text_obj, 0, 0, text)
                .with_context(|| format!("Failed to write nested text '{}'", entry.key))?;
        }
        RootValue::Table(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Table)
                .with_context(|| format!("Failed to create nested table '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_entry_in_list(
    doc: &mut AutoCommit,
    parent: &automerge::ObjId,
    index: usize,
    entry: &RootEntry,
) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => insert_scalar_in_list(doc, parent, index, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::Map)
                .context("Failed to insert map into list")?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::List)
                .context("Failed to insert list into list")?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(text) => {
            let text_obj = doc
                .insert_object(parent, index, ObjType::Text)
                .context("Failed to insert text into list")?;
            doc.splice_text(&text_obj, 0, 0, text)
                .context("Failed to write text inserted into list")?;
        }
        RootValue::Table(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::Table)
                .context("Failed to insert table into list")?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_scalar_in_map(
    doc: &mut AutoCommit,
    obj: &automerge::ObjId,
    key: &str,
    value: PropValue,
) -> Result<()> {
    match value {
        PropValue::Null => doc.put(obj, key, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.put(obj, key, v)?,
        PropValue::Int(v) => doc.put(obj, key, v)?,
        PropValue::Uint(v) => doc.put(obj, key, v)?,
        PropValue::Float(v) => doc.put(obj, key, v)?,
        PropValue::Timestamp(v) => doc.put(obj, key, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.put(obj, key, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.put(obj, key, v)?,
    }
    Ok(())
}

fn insert_scalar_in_list(
    doc: &mut AutoCommit,
    obj: &automerge::ObjId,
    index: usize,
    value: PropValue,
) -> Result<()> {
    match value {
        PropValue::Null => doc.insert(obj, index, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.insert(obj, index, v)?,
        PropValue::Int(v) => doc.insert(obj, index, v)?,
        PropValue::Uint(v) => doc.insert(obj, index, v)?,
        PropValue::Float(v) => doc.insert(obj, index, v)?,
        PropValue::Timestamp(v) => doc.insert(obj, index, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.insert(obj, index, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.insert(obj, index, v)?,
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
    match code {
        KeyCode::Char('q') => app.enter_exit_prompt(),
        KeyCode::Char('r') => app.reload_properties_from_disk(),
        KeyCode::Char('s') => app.save_properties_to_disk(),
        KeyCode::Char('i') => app.open_inspect(),
        KeyCode::Char('T') => app.toggle_theme(),
        KeyCode::Char('p') => app.request_path_for(PathPromptAction::Save),
        KeyCode::Char('e') => app.start_new_pair_editing(),
        KeyCode::Enter => app.start_edit_selected_pair(),
        KeyCode::Delete => app.remove_selected_property(),
        KeyCode::Char('b') => app.navigate_up_level(),
        KeyCode::Esc => {
            if !app.nav_path.is_empty() {
                app.navigate_up_level();
            }
        }
        KeyCode::Up => {
            app.selected_property = app.selected_property.saturating_sub(1);
        }
        KeyCode::Down => {
            if app.current_entries().is_some_and(|entries| !entries.is_empty()) {
                let max = app.current_entries().map(|entries| entries.len().saturating_sub(1)).unwrap_or(0);
                app.selected_property = (app.selected_property + 1).min(max);
            }
        }
        KeyCode::Backspace => {
            if !app.nav_path.is_empty() {
                app.navigate_up_level();
            } else {
                app.path_input.pop();
                app.loaded_from_path = None;
            }
        }
        KeyCode::Char(ch) => {
            if app.nav_path.is_empty() {
                app.path_input.push(ch);
                app.loaded_from_path = None;
            }
        }
        _ => {}
    }
}

fn handle_editing_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Esc => {
            app.current_screen = CurrentScreen::Main;
            app.currently_editing = None;
            app.editing_index = None;
            app.editing_kind = EntryKind::Scalar;
            app.status = String::from("Editing canceled");
        }
        KeyCode::Tab => app.toggle_editing_field(),
        KeyCode::Enter => {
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
        KeyCode::Left => {
            if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.step_value_type(-1);
            } else if matches!(app.currently_editing, Some(EditingField::Kind)) {
                app.step_editing_kind(-1);
            }
        }
        KeyCode::Right => {
            if matches!(app.currently_editing, Some(EditingField::Type)) {
                app.step_value_type(1);
            } else if matches!(app.currently_editing, Some(EditingField::Kind)) {
                app.step_editing_kind(1);
            }
        }
        KeyCode::Backspace => match app.currently_editing {
            Some(EditingField::Key) => {
                app.key_input.pop();
            }
            Some(EditingField::Value) => {
                app.value_input.pop();
            }
            Some(EditingField::Kind) => {}
            Some(EditingField::Type) => {}
            None => {}
        },
        KeyCode::Char(ch) => match app.currently_editing {
            Some(EditingField::Key) => app.key_input.push(ch),
            Some(EditingField::Value) => app.value_input.push(ch),
            Some(EditingField::Kind) => {
                if ch == 's' || ch == 'S' {
                    app.editing_kind = EntryKind::Scalar;
                } else if ch == 't' || ch == 'T' {
                    app.editing_kind = EntryKind::Text;
                } else if ch == 'm' || ch == 'M' {
                    app.editing_kind = EntryKind::Map;
                } else if ch == 'l' || ch == 'L' {
                    app.editing_kind = EntryKind::List;
                }
            }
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

fn build_prop_value(value_input: &str, value_type: ValueType) -> Result<PropValue> {
    let raw = value_input.trim();

    let value = match value_type {
        ValueType::Auto => infer_value(raw),
        ValueType::Str => PropValue::Str(raw.to_string()),
        ValueType::Int => PropValue::Int(raw.parse::<i64>().context("Expected int")?),
        ValueType::Uint => PropValue::Uint(raw.parse::<u64>().context("Expected uint")?),
        ValueType::F64 => PropValue::Float(raw.parse::<f64>().context("Expected f64")?),
        ValueType::Bool => PropValue::Bool(parse_bool(raw).context("Expected bool (true/false)")?),
        ValueType::Null => PropValue::Null,
        ValueType::Timestamp => {
            PropValue::Timestamp(raw.parse::<i64>().context("Expected timestamp as i64")?)
        }
        ValueType::Counter => {
            PropValue::Counter(raw.parse::<i64>().context("Expected counter as i64")?)
        }
    };

    Ok(value)
}

fn prop_value_to_editor(value: &PropValue) -> (ValueType, String) {
    match value {
        PropValue::Null => (ValueType::Null, String::new()),
        PropValue::Bool(v) => (ValueType::Bool, v.to_string()),
        PropValue::Int(v) => (ValueType::Int, v.to_string()),
        PropValue::Uint(v) => (ValueType::Uint, v.to_string()),
        PropValue::Float(v) => (ValueType::F64, v.to_string()),
        PropValue::Timestamp(v) => (ValueType::Timestamp, v.to_string()),
        PropValue::Counter(v) => (ValueType::Counter, v.to_string()),
        PropValue::Str(v) => (ValueType::Str, v.clone()),
    }
}

fn handle_inspect_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char('q') => app.enter_exit_prompt(),
        KeyCode::Char('b') | KeyCode::Esc => app.current_screen = CurrentScreen::Main,
        KeyCode::Char('T') => app.toggle_theme(),
        KeyCode::Char('d') => app.toggle_inspect_mode(),
        KeyCode::Char('v') => app.reset_inspect_version(),
        KeyCode::Left => app.step_inspect_version(-1),
        KeyCode::Right => app.step_inspect_version(1),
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

fn handle_path_prompt_keys(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Esc => {
            app.current_screen = CurrentScreen::Main;
            app.path_prompt_action = None;
            app.status = String::from("Path prompt canceled");
        }
        KeyCode::Enter => {
            app.submit_path_prompt();
        }
        KeyCode::Backspace => {
            app.path_prompt_input.pop();
        }
        KeyCode::Char(ch) => {
            app.path_prompt_input.push(ch);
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
    fn current_entries(&self) -> Option<&Vec<RootEntry>> {
        entries_at_path(&self.entries, &self.nav_path)
    }

    fn current_entries_mut(&mut self) -> Option<&mut Vec<RootEntry>> {
        let path = self.nav_path.clone();
        entries_mut_at_path(&mut self.entries, &path)
    }

    fn in_list_level(&self) -> bool {
        self.nav_is_list_stack.last().copied().unwrap_or(false)
    }

    fn navigate_up_level(&mut self) {
        if self.nav_path.pop().is_some() {
            self.nav_is_list_stack.pop();
            self.selected_property = self.nav_selection_stack.pop().unwrap_or(0);
            self.status = String::from("Moved up one level");
        }
    }

    fn enter_exit_prompt(&mut self) {
        self.previous_screen = self.current_screen;
        self.current_screen = CurrentScreen::Exiting;
    }

    fn toggle_theme(&mut self) {
        self.theme_kind = self.theme_kind.toggled();
        match save_theme_to_config(self.theme_kind) {
            Ok(()) => {
                self.status = format!("Theme switched to {}", self.theme_kind.as_str());
            }
            Err(err) => {
                self.status = format!(
                    "Theme switched to {} (not persisted: {err})",
                    self.theme_kind.as_str()
                );
            }
        }
    }

    fn request_path_for(&mut self, action: PathPromptAction) {
        self.path_prompt_action = Some(action);
        self.path_prompt_input = self.path_input.clone();
        self.current_screen = CurrentScreen::PathPrompt;
        self.status = format!("Enter file path to {}", action.as_str());
    }

    fn submit_path_prompt(&mut self) {
        let path = self.path_prompt_input.trim();
        if path.is_empty() {
            self.status = String::from("Path is required");
            return;
        }

        self.path_input = path.to_string();
        self.loaded_from_path = None;

        let action = self.path_prompt_action;
        self.path_prompt_action = None;
        self.current_screen = CurrentScreen::Main;

        match action {
            Some(PathPromptAction::Reload) => self.reload_properties_from_disk_with_current_path(),
            Some(PathPromptAction::Save) => self.save_properties_to_disk_with_current_path(),
            Some(PathPromptAction::Inspect) => self.open_inspect_with_current_path(),
            None => {
                self.status = String::from("No action selected for path prompt");
            }
        }
    }

    fn start_new_pair_editing(&mut self) {
        self.key_input.clear();
        self.value_input.clear();
        self.editing_kind = EntryKind::Scalar;
        self.editing_index = None;
        self.value_type = ValueType::Auto;
        self.currently_editing = if self.in_list_level() {
            Some(EditingField::Kind)
        } else {
            Some(EditingField::Key)
        };
        self.current_screen = CurrentScreen::Editing;
    }

    fn start_edit_selected_pair(&mut self) {
        let Some(entry) = self
            .current_entries()
            .and_then(|entries| entries.get(self.selected_property))
            .cloned()
        else {
            self.status = String::from("No property selected");
            return;
        };

        self.key_input = entry.key.clone();
        match entry.value {
            RootValue::Scalar(value) => {
                let (detected_type, editor_value) = prop_value_to_editor(&value);
                self.editing_kind = EntryKind::Scalar;
                self.editing_index = Some(self.selected_property);
                self.value_type = detected_type;
                self.value_input = editor_value;
                self.currently_editing = if self.in_list_level() {
                    Some(EditingField::Kind)
                } else {
                    Some(EditingField::Value)
                };
                self.current_screen = CurrentScreen::Editing;
            }
            RootValue::Text(text) => {
                self.editing_kind = EntryKind::Text;
                self.editing_index = Some(self.selected_property);
                self.value_type = ValueType::Str;
                self.value_input = text;
                self.currently_editing = if self.in_list_level() {
                    Some(EditingField::Kind)
                } else {
                    Some(EditingField::Value)
                };
                self.current_screen = CurrentScreen::Editing;
            }
            RootValue::Map(_) | RootValue::Table(_) => {
                self.nav_selection_stack.push(self.selected_property);
                self.nav_path.push(entry.key.clone());
                self.nav_is_list_stack.push(false);
                self.selected_property = 0;
                self.status = String::from("Drilled into map/table");
            }
            RootValue::List(_) => {
                self.nav_selection_stack.push(self.selected_property);
                self.nav_path.push(entry.key.clone());
                self.nav_is_list_stack.push(true);
                self.selected_property = 0;
                self.status = String::from("Drilled into list");
            }
        }
    }

    fn toggle_editing_field(&mut self) {
        let in_list = self.in_list_level();
        self.currently_editing = match self.currently_editing {
            Some(EditingField::Key) => Some(EditingField::Kind),
            Some(EditingField::Kind) => {
                if self.editing_kind == EntryKind::Scalar {
                    Some(EditingField::Type)
                } else if self.editing_kind == EntryKind::Text {
                    Some(EditingField::Value)
                } else if in_list {
                    Some(EditingField::Kind)
                } else {
                    Some(EditingField::Key)
                }
            }
            Some(EditingField::Type) => Some(EditingField::Value),
            Some(EditingField::Value) => {
                if in_list {
                    Some(EditingField::Kind)
                } else {
                    Some(EditingField::Key)
                }
            }
            None => {
                if in_list {
                    Some(EditingField::Kind)
                } else {
                    Some(EditingField::Key)
                }
            }
        };
    }

    fn step_editing_kind(&mut self, delta: isize) {
        let current_idx = EntryKind::ALL
            .iter()
            .position(|k| *k == self.editing_kind)
            .unwrap_or(0);
        let len = EntryKind::ALL.len() as isize;
        let mut next = current_idx as isize + delta;
        if next < 0 {
            next = len - 1;
        }
        if next >= len {
            next = 0;
        }
        self.editing_kind = EntryKind::ALL[next as usize];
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
        let is_list_level = self.in_list_level();
        let key = self.key_input.trim().to_string();

        let new_value = match self.editing_kind {
            EntryKind::Scalar => match build_prop_value(&self.value_input, self.value_type) {
                Ok(value) => RootValue::Scalar(value),
                Err(err) => {
                    self.status = format!("Validation failed: {err}");
                    return;
                }
            },
            EntryKind::Text => RootValue::Text(self.value_input.clone()),
            EntryKind::Map => RootValue::Map(Vec::new()),
            EntryKind::List => RootValue::List(Vec::new()),
        };

        if !is_list_level && key.is_empty() {
            self.status = String::from("Key cannot be empty");
            return;
        }

        let edit_index = self.editing_index;
        let selected_property = self.selected_property;

        let Some(entries) = self.current_entries_mut() else {
            self.status = String::from("Could not access current level");
            return;
        };

        let (final_key, final_idx, action_word) = if is_list_level {
            if let Some(idx) = edit_index {
                if idx >= entries.len() {
                    self.status = String::from("Selected list item no longer exists");
                    return;
                }
                entries[idx].value = new_value;
                (String::new(), idx, "Updated")
            } else {
                let insert_idx = if entries.is_empty() {
                    0
                } else {
                    (selected_property + 1).min(entries.len())
                };
                entries.insert(
                    insert_idx,
                    RootEntry {
                        key: String::new(),
                        value: new_value,
                    },
                );
                (String::new(), insert_idx, "Inserted")
            }
        } else {
            if let Some(idx) = edit_index {
                if idx >= entries.len() {
                    self.status = String::from("Selected map entry no longer exists");
                    return;
                }

                if let Some(dup_idx) = entries
                    .iter()
                    .enumerate()
                    .find(|(i, e)| *i != idx && e.key == key)
                    .map(|(i, _)| i)
                {
                    entries[dup_idx] = RootEntry {
                        key: key.clone(),
                        value: new_value,
                    };
                    entries.remove(idx);
                    (key.clone(), dup_idx, "Updated")
                } else {
                    entries[idx] = RootEntry {
                        key: key.clone(),
                        value: new_value,
                    };
                    (key.clone(), idx, "Updated")
                }
            } else if let Some(idx) = entries.iter().position(|e| e.key == key) {
                entries[idx] = RootEntry {
                    key: key.clone(),
                    value: new_value,
                };
                (key.clone(), idx, "Updated")
            } else {
                entries.push(RootEntry {
                    key: key.clone(),
                    value: new_value,
                });
                (key.clone(), entries.len().saturating_sub(1), "Added")
            }
        };

        if is_list_level {
            normalize_list_keys(entries);
        }

        self.selected_property = final_idx;
        if is_list_level {
            self.status = format!("{action_word} list item at index {final_idx}");
        } else {
            self.status = format!("{action_word} property '{final_key}'");
        }

        self.key_input.clear();
        self.value_input.clear();
        self.editing_kind = EntryKind::Scalar;
        self.editing_index = None;
        self.currently_editing = None;
        self.loaded_from_path = None;
        self.current_screen = CurrentScreen::Main;
    }

    fn remove_selected_property(&mut self) {
        let is_list_level = self.in_list_level();
        let selected = self.selected_property;
        let Some(entries) = self.current_entries_mut() else {
            self.status = String::from("Could not access current level");
            return;
        };

        if entries.is_empty() {
            self.status = String::from("No property to remove");
            return;
        }

        let idx = selected.min(entries.len() - 1);
        let removed_key = entries[idx].key.clone();
        entries.remove(idx);
        if is_list_level {
            normalize_list_keys(entries);
        }
        if self.selected_property > 0 {
            self.selected_property -= 1;
        }
        self.loaded_from_path = None;
        self.status = format!("Removed property '{removed_key}'");
    }

    fn reload_properties_from_disk(&mut self) {
        let path = self.path_input.trim();
        if path.is_empty() {
            self.request_path_for(PathPromptAction::Reload);
            return;
        }

        self.reload_properties_from_disk_with_current_path();
    }

    fn reload_properties_from_disk_with_current_path(&mut self) {
        let path = self.path_input.trim();

        match load_editable_properties_from_path(path) {
            Ok((entries, skipped)) => {
                self.entries = entries;
                self.nav_path.clear();
                self.nav_is_list_stack.clear();
                self.nav_selection_stack.clear();
                self.selected_property = self.entries.len().saturating_sub(1);
                self.loaded_from_path = Some(path.to_string());
                self.status = if skipped > 0 {
                    format!("Loaded {} entries ({skipped} unsupported skipped)", self.entries.len())
                } else {
                    format!("Loaded {} entries", self.entries.len())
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
            self.request_path_for(PathPromptAction::Save);
            return;
        }

        self.save_properties_to_disk_with_current_path();
    }

    fn save_properties_to_disk_with_current_path(&mut self) {
        let path = self.path_input.trim();

        match create_file_with_props(path, &self.entries) {
            Ok(()) => {
                self.loaded_from_path = Some(path.to_string());
                self.status = format!("Saved {} entries", self.entries.len());
            }
            Err(err) => {
                self.status = format!("Save failed: {err}");
            }
        }
    }

    fn open_inspect(&mut self) {
        let path = self.path_input.trim().to_string();
        if path.is_empty() {
            self.request_path_for(PathPromptAction::Inspect);
            return;
        }

        self.open_inspect_with_current_path();
    }

    fn open_inspect_with_current_path(&mut self) {
        let path = self.path_input.trim().to_string();

        let selected_key = self
            .current_entries()
            .and_then(|entries| entries.get(self.selected_property))
            .map(|entry| entry.key.clone());

        self.inspect_target_nav_path = self.nav_path.clone();
        self.inspect_target_key = selected_key;
        self.inspect_version_index = 0;

        let preview_bytes = match build_preview_doc_bytes(&path, &self.entries) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.status = format!("Inspect prep failed: {err}");
                return;
            }
        };
        self.inspect_doc_bytes = preview_bytes;

        match self.refresh_inspect_rows() {
            Ok(rows) => {
                self.inspect_rows = rows;
                self.inspect_scroll = 0;
                self.current_screen = CurrentScreen::Inspect;
                self.status = String::from("Inspecting highlighted entry (read-only preview)");
            }
            Err(err) => {
                self.status = format!("Inspect failed: {err}");
            }
        }
    }

    fn refresh_inspect_rows(&mut self) -> Result<Vec<String>> {
        let (rows, version_count) = if self.inspect_doc_bytes.is_empty() {
            let path = self.path_input.trim();
            load_inspect_rows_from_path(
                path,
                &self.inspect_target_nav_path,
                self.inspect_target_key.as_deref(),
                self.inspect_mode,
                self.inspect_version_index,
            )?
        } else {
            load_inspect_rows_from_bytes(
                &self.inspect_doc_bytes,
                &self.inspect_target_nav_path,
                self.inspect_target_key.as_deref(),
                self.inspect_mode,
                self.inspect_version_index,
            )?
        };

        self.inspect_version_count = version_count;
        if self.inspect_version_count > 0 {
            self.inspect_version_index = self
                .inspect_version_index
                .min(self.inspect_version_count.saturating_sub(1));
        } else {
            self.inspect_version_index = 0;
        }
        Ok(rows)
    }

    fn toggle_inspect_mode(&mut self) {
        self.inspect_mode = match self.inspect_mode {
            InspectMode::Simple => InspectMode::Debug,
            InspectMode::Debug => InspectMode::Simple,
        };

        match self.refresh_inspect_rows() {
            Ok(rows) => {
                self.inspect_rows = rows;
                self.inspect_scroll = 0;
                self.status = format!("Inspect mode: {}", self.inspect_mode.as_str());
            }
            Err(err) => {
                self.status = format!("Inspect refresh failed: {err}");
            }
        }
    }

    fn reset_inspect_version(&mut self) {
        self.inspect_version_index = 0;
        match self.refresh_inspect_rows() {
            Ok(rows) => {
                self.inspect_rows = rows;
                self.inspect_scroll = 0;
                self.status = String::from("Inspect version reset to current heads");
            }
            Err(err) => {
                self.status = format!("Inspect refresh failed: {err}");
            }
        }
    }

    fn step_inspect_version(&mut self, delta: isize) {
        if self.inspect_version_count <= 1 {
            self.status = String::from("No historical versions available");
            return;
        }

        let max_idx = self.inspect_version_count.saturating_sub(1) as isize;
        let mut next = self.inspect_version_index as isize + delta;
        if next < 0 {
            next = 0;
        }
        if next > max_idx {
            next = max_idx;
        }

        if next as usize == self.inspect_version_index {
            return;
        }

        self.inspect_version_index = next as usize;
        match self.refresh_inspect_rows() {
            Ok(rows) => {
                self.inspect_rows = rows;
                self.inspect_scroll = 0;
                if self.inspect_version_index == 0 {
                    self.status = String::from("Inspecting current heads");
                } else {
                    self.status = format!("Inspecting change version {}", self.inspect_version_index);
                }
            }
            Err(err) => {
                self.status = format!("Inspect refresh failed: {err}");
            }
        }
    }
}

fn load_editable_properties_from_path(path: &str) -> Result<(Vec<RootEntry>, usize)> {
    if !std::path::Path::new(path).exists() {
        return Ok((Vec::new(), 0));
    }

    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    let doc = Automerge::load(&bytes)
        .with_context(|| format!("Failed to decode Automerge file at {path}"))?;

    Ok(load_map_entries(&doc, &ROOT))
}

fn load_map_entries(doc: &Automerge, obj: &automerge::ObjId) -> (Vec<RootEntry>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;

    for item in doc.map_range(obj, ..) {
        let key = item.key.to_string();
        let id = item.id();
        let (value, item_skipped) = load_value_from_doc(doc, item.value.into_value(), id);
        skipped += item_skipped;
        if let Some(value) = value {
            entries.push(RootEntry { key, value });
        }
    }

    entries.sort_by(|a, b| a.key.cmp(&b.key));
    (entries, skipped)
}

fn load_list_entries(doc: &Automerge, obj: &automerge::ObjId) -> (Vec<RootEntry>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;

    for item in doc.list_range(obj, ..) {
        let key = format!("[{}]", item.index);
        let id = item.id();
        let (value, item_skipped) = load_value_from_doc(doc, item.value.into_value(), id);
        skipped += item_skipped;
        if let Some(value) = value {
            entries.push(RootEntry { key, value });
        }
    }

    (entries, skipped)
}

fn load_value_from_doc(
    doc: &Automerge,
    value: Value<'_>,
    id: automerge::ObjId,
) -> (Option<RootValue>, usize) {
    match value {
        Value::Scalar(scalar) => {
            let converted = scalar_to_root_value(scalar.into_owned());
            let skipped = usize::from(converted.is_none());
            (converted.map(RootValue::Scalar), skipped)
        }
        Value::Object(obj_type) => match obj_type {
            ObjType::Map => {
                let (children, skipped) = load_map_entries(doc, &id);
                (Some(RootValue::Map(children)), skipped)
            }
            ObjType::Table => {
                let (children, skipped) = load_map_entries(doc, &id);
                (Some(RootValue::Table(children)), skipped)
            }
            ObjType::List => {
                let (children, skipped) = load_list_entries(doc, &id);
                (Some(RootValue::List(children)), skipped)
            }
            ObjType::Text => {
                let text = doc.text(&id).unwrap_or_default();
                (Some(RootValue::Text(text)), 0)
            }
        },
    }
}

fn scalar_to_root_value(value: ScalarValue) -> Option<PropValue> {
    match value {
        ScalarValue::Null => Some(PropValue::Null),
        ScalarValue::Boolean(v) => Some(PropValue::Bool(v)),
        ScalarValue::Bytes(_) => None,
        ScalarValue::Counter(v) => {
            let n: i64 = v.into();
            Some(PropValue::Counter(n))
        }
        ScalarValue::F64(v) => Some(PropValue::Float(v)),
        ScalarValue::Int(v) => Some(PropValue::Int(v)),
        ScalarValue::Str(v) => Some(PropValue::Str(v.to_string())),
        ScalarValue::Timestamp(v) => Some(PropValue::Timestamp(v)),
        ScalarValue::Uint(v) => Some(PropValue::Uint(v)),
        ScalarValue::Unknown { .. } => None,
    }
}

fn root_entry_display(entry: &RootEntry) -> String {
    let value_text = match &entry.value {
        RootValue::Scalar(v) => match v {
            PropValue::Null => "null".to_string(),
            PropValue::Bool(v) => v.to_string(),
            PropValue::Int(v) => format!("int:{v}"),
            PropValue::Uint(v) => format!("uint:{v}"),
            PropValue::Float(v) => format!("f64:{v}"),
            PropValue::Timestamp(v) => format!("timestamp:{v}"),
            PropValue::Counter(v) => format!("counter:{v}"),
            PropValue::Str(v) => format!("str:{v}"),
        },
        RootValue::Map(children) => format!("<Map:{}>", children.len()),
        RootValue::List(children) => format!("<List:{}>", children.len()),
        RootValue::Text(text) => format!("<Text:{} chars>", text.len()),
        RootValue::Table(children) => format!("<Table:{}>", children.len()),
    };
    format!("{}={}", entry.key, value_text)
}

fn entries_at_path<'a>(entries: &'a Vec<RootEntry>, path: &[String]) -> Option<&'a Vec<RootEntry>> {
    if path.is_empty() {
        return Some(entries);
    }

    let (head, tail) = path.split_first()?;
    let entry = entries.iter().find(|e| &e.key == head)?;
    match &entry.value {
        RootValue::Map(children) | RootValue::List(children) | RootValue::Table(children) => {
            entries_at_path(children, tail)
        }
        _ => None,
    }
}

fn entries_mut_at_path<'a>(
    entries: &'a mut Vec<RootEntry>,
    path: &[String],
) -> Option<&'a mut Vec<RootEntry>> {
    if path.is_empty() {
        return Some(entries);
    }

    let (head, tail) = path.split_first()?;
    let entry = entries.iter_mut().find(|e| &e.key == head)?;
    match &mut entry.value {
        RootValue::Map(children) | RootValue::List(children) | RootValue::Table(children) => {
            entries_mut_at_path(children, tail)
        }
        _ => None,
    }
}

fn normalize_list_keys(entries: &mut [RootEntry]) {
    for (idx, entry) in entries.iter_mut().enumerate() {
        entry.key = format!("[{idx}]");
    }
}

fn parse_list_index_key(key: &str) -> Option<usize> {
    key.strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .and_then(|v| v.parse::<usize>().ok())
}

fn get_prop_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
) -> Result<Option<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get(obj, index)?)
    } else {
        Ok(doc.get(obj, key)?)
    }
}

fn get_prop_at_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
    heads: &[ChangeHash],
) -> Result<Option<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_at(obj, index, heads)?)
    } else {
        Ok(doc.get_at(obj, key, heads)?)
    }
}

fn get_all_prop_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
) -> Result<Vec<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_all(obj, index)?)
    } else {
        Ok(doc.get_all(obj, key)?)
    }
}

fn get_all_prop_at_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
    heads: &[ChangeHash],
) -> Result<Vec<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_all_at(obj, index, heads)?)
    } else {
        Ok(doc.get_all_at(obj, key, heads)?)
    }
}

fn resolve_obj_at_heads(
    doc: &Automerge,
    nav_path: &[String],
    heads: Option<&[ChangeHash]>,
) -> Result<Option<automerge::ObjId>> {
    let mut current = ROOT;

    for segment in nav_path {
        let value = if let Some(heads) = heads {
            get_prop_at_dynamic(doc, &current, segment, heads)?
        } else {
            get_prop_dynamic(doc, &current, segment)?
        };

        match value {
            Some((Value::Object(_), id)) => current = id,
            Some((_, _)) => return Ok(None),
            None => return Ok(None),
        }
    }

    Ok(Some(current))
}

fn value_snapshot_for_heads(
    doc: &Automerge,
    nav_path: &[String],
    selected_key: &str,
    heads: &[ChangeHash],
) -> Result<String> {
    let Some(parent_obj) = resolve_obj_at_heads(doc, nav_path, Some(heads))? else {
        return Ok(String::from("<parent-missing>"));
    };

    let Some((value, id)) = get_prop_at_dynamic(doc, &parent_obj, selected_key, heads)? else {
        return Ok(String::from("<missing>"));
    };

    Ok(format!("id={id} value={}", format_value(value)))
}

fn render(area: Rect, frame: &mut ratatui::Frame, app: &App) {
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

fn read_root_rows_at(doc: &Automerge, heads: &[ChangeHash]) -> Result<Vec<String>> {
    let mut rows = Vec::new();

    for entry in doc.map_range_at(ROOT, .., heads) {
        let key = entry.key.to_string();
        let id = entry.id();
        let value_text = format_value(entry.value.into_value());
        rows.push(format!("{key}: {value_text} [{id}]"));
    }

    rows.sort();
    Ok(rows)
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
