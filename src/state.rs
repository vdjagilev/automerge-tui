use crate::domain::{EntryKind, RootEntry, ValueType};
use crate::theme::ThemeKind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CurrentScreen {
    Main,
    Editing,
    PathPrompt,
    Inspect,
    Exiting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PathPromptAction {
    Reload,
    Save,
    Inspect,
}

impl PathPromptAction {
    pub fn as_str(self) -> &'static str {
        match self {
            PathPromptAction::Reload => "reload",
            PathPromptAction::Save => "save",
            PathPromptAction::Inspect => "inspect",
        }
    }

    pub fn title_str(self) -> &'static str {
        match self {
            PathPromptAction::Reload => "Path Required (reload)",
            PathPromptAction::Save => "Path Required (save)",
            PathPromptAction::Inspect => "Path Required (inspect)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditingField {
    Key,
    Kind,
    Type,
    Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InspectMode {
    Simple,
    Debug,
}

impl InspectMode {
    pub fn as_str(self) -> &'static str {
        match self {
            InspectMode::Simple => "simple",
            InspectMode::Debug => "debug",
        }
    }
}

pub struct App {
    pub current_screen: CurrentScreen,
    pub previous_screen: CurrentScreen,

    pub path_input: String,
    pub entries: Vec<RootEntry>,
    pub nav_path: Vec<String>,
    pub nav_is_list_stack: Vec<bool>,
    pub nav_selection_stack: Vec<usize>,
    pub selected_property: usize,
    pub loaded_from_path: Option<String>,

    pub key_input: String,
    pub value_input: String,
    pub editing_kind: EntryKind,
    pub editing_index: Option<usize>,
    pub value_type: ValueType,
    pub currently_editing: Option<EditingField>,

    pub inspect_rows: Vec<String>,
    pub inspect_scroll: u16,
    pub inspect_mode: InspectMode,
    pub inspect_version_index: usize,
    pub inspect_version_count: usize,
    pub inspect_target_nav_path: Vec<String>,
    pub inspect_target_key: Option<String>,
    pub inspect_doc_bytes: Vec<u8>,

    pub path_prompt_input: String,
    pub path_prompt_action: Option<PathPromptAction>,

    pub status: String,
    pub should_quit: bool,
    pub theme_kind: ThemeKind,
}
