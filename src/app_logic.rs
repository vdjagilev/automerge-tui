use anyhow::Result;

use crate::domain::{EntryKind, RootEntry, RootValue, ValueType};
use crate::domain_logic::{build_prop_value, normalize_list_keys, prop_value_to_editor};
use crate::inspect::{load_inspect_rows_from_bytes, load_inspect_rows_from_path};
use crate::persistence::{
    build_preview_doc_bytes, create_file_with_props, load_editable_properties_from_path,
};
use crate::state::{App, CurrentScreen, EditingField, InspectMode, PathPromptAction};
use crate::theme::save_theme_to_config;

impl App {
    pub(crate) fn current_entries(&self) -> Option<&Vec<RootEntry>> {
        entries_at_path(&self.entries, &self.nav_path)
    }

    pub(crate) fn current_entries_mut(&mut self) -> Option<&mut Vec<RootEntry>> {
        let path = self.nav_path.clone();
        entries_mut_at_path(&mut self.entries, &path)
    }

    pub(crate) fn in_list_level(&self) -> bool {
        self.nav_is_list_stack.last().copied().unwrap_or(false)
    }

    pub(crate) fn navigate_up_level(&mut self) {
        if self.nav_path.pop().is_some() {
            self.nav_is_list_stack.pop();
            self.selected_property = self.nav_selection_stack.pop().unwrap_or(0);
            self.status = String::from("Moved up one level");
        }
    }

    pub(crate) fn enter_exit_prompt(&mut self) {
        self.previous_screen = self.current_screen;
        self.current_screen = CurrentScreen::Exiting;
    }

    pub(crate) fn toggle_theme(&mut self) {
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

    pub(crate) fn request_path_for(&mut self, action: PathPromptAction) {
        self.path_prompt_action = Some(action);
        self.path_prompt_input = self.path_input.clone();
        self.current_screen = CurrentScreen::PathPrompt;
        self.status = format!("Enter file path to {}", action.as_str());
    }

    pub(crate) fn submit_path_prompt(&mut self) {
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

    pub(crate) fn start_new_pair_editing(&mut self) {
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

    pub(crate) fn start_edit_selected_pair(&mut self) {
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

    pub(crate) fn toggle_editing_field(&mut self) {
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

    pub(crate) fn step_editing_kind(&mut self, delta: isize) {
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

    pub(crate) fn step_value_type(&mut self, delta: isize) {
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

    pub(crate) fn commit_current_pair(&mut self) {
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

    pub(crate) fn remove_selected_property(&mut self) {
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

    pub(crate) fn reload_properties_from_disk(&mut self) {
        let path = self.path_input.trim();
        if path.is_empty() {
            self.request_path_for(PathPromptAction::Reload);
            return;
        }

        self.reload_properties_from_disk_with_current_path();
    }

    pub(crate) fn reload_properties_from_disk_with_current_path(&mut self) {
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

    pub(crate) fn save_properties_to_disk(&mut self) {
        let path = self.path_input.trim();
        if path.is_empty() {
            self.request_path_for(PathPromptAction::Save);
            return;
        }

        self.save_properties_to_disk_with_current_path();
    }

    pub(crate) fn save_properties_to_disk_with_current_path(&mut self) {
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

    pub(crate) fn open_inspect(&mut self) {
        let path = self.path_input.trim().to_string();
        if path.is_empty() {
            self.request_path_for(PathPromptAction::Inspect);
            return;
        }

        self.open_inspect_with_current_path();
    }

    pub(crate) fn open_inspect_with_current_path(&mut self) {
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

    pub(crate) fn refresh_inspect_rows(&mut self) -> Result<Vec<String>> {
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

    pub(crate) fn toggle_inspect_mode(&mut self) {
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

    pub(crate) fn reset_inspect_version(&mut self) {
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

    pub(crate) fn step_inspect_version(&mut self, delta: isize) {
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

#[cfg(test)]
mod tests {
    use crate::domain::{EntryKind, RootEntry, RootValue, ValueType};
    use crate::state::{App, CurrentScreen, EditingField, InspectMode};
    use crate::theme::ThemeKind;

    fn test_app() -> App {
        App {
            current_screen: CurrentScreen::Main,
            previous_screen: CurrentScreen::Main,
            path_input: String::new(),
            entries: vec![RootEntry {
                key: String::from("obj"),
                value: RootValue::Map(Vec::new()),
            }],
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
            status: String::new(),
            should_quit: false,
            theme_kind: ThemeKind::Monokai,
        }
    }

    #[test]
    fn navigate_up_level_restores_previous_selection() {
        let mut app = test_app();
        app.nav_path = vec![String::from("obj")];
        app.nav_is_list_stack = vec![false];
        app.nav_selection_stack = vec![7];
        app.selected_property = 0;

        app.navigate_up_level();

        assert!(app.nav_path.is_empty());
        assert_eq!(app.selected_property, 7);
        assert_eq!(app.status, "Moved up one level");
    }

    #[test]
    fn toggle_editing_field_scalar_path_progresses_key_kind_type_value() {
        let mut app = test_app();
        app.currently_editing = Some(EditingField::Key);
        app.editing_kind = EntryKind::Scalar;

        app.toggle_editing_field();
        assert!(app.currently_editing == Some(EditingField::Kind));

        app.toggle_editing_field();
        assert!(app.currently_editing == Some(EditingField::Type));

        app.toggle_editing_field();
        assert!(app.currently_editing == Some(EditingField::Value));
    }

    #[test]
    fn step_value_type_wraps_around() {
        let mut app = test_app();
        app.value_type = ValueType::Auto;

        app.step_value_type(-1);
        assert!(app.value_type == ValueType::Counter);

        app.step_value_type(1);
        assert!(app.value_type == ValueType::Auto);
    }
}
