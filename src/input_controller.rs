use anyhow::Result;
use crossterm::event::{KeyCode, KeyModifiers};

use crate::domain::EntryKind;
use crate::input_dialog::{
    map_exit_key_to_action, map_path_prompt_key_to_action, ExitKeyAction, PathPromptKeyAction,
};
use crate::input_editing::{map_editing_key_to_action, EditingAction};
use crate::input_main::{map_main_key_to_action, MainAction};
use crate::input_inspect::{map_inspect_key_to_action, InspectAction};
use crate::state::{App, CurrentScreen, EditingField, PathPromptAction};

pub fn handle_key_event(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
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
                let max = app
                    .current_entries()
                    .map(|entries| entries.len().saturating_sub(1))
                    .unwrap_or(0);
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

#[cfg(test)]
mod tests {
    use super::handle_key_event;
    use crossterm::event::{KeyCode, KeyModifiers};

    use crate::domain::{EntryKind, RootEntry, RootValue, ValueType};
    use crate::state::{App, CurrentScreen, EditingField, InspectMode, PathPromptAction};
    use crate::theme::ThemeKind;

    fn test_app() -> App {
        App {
            current_screen: CurrentScreen::Main,
            previous_screen: CurrentScreen::Main,
            path_input: String::new(),
            entries: vec![RootEntry {
                key: String::from("alpha"),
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
            inspect_rows: vec![String::from("a"), String::from("b"), String::from("c")],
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
    fn main_char_appends_path_input() {
        let mut app = test_app();
        handle_key_event(&mut app, KeyCode::Char('x'), KeyModifiers::NONE).unwrap();
        assert_eq!(app.path_input, "x");
    }

    #[test]
    fn main_escape_navigates_up_when_nested() {
        let mut app = test_app();
        app.nav_path = vec![String::from("alpha")];
        app.nav_is_list_stack = vec![false];
        app.nav_selection_stack = vec![3];
        app.selected_property = 0;

        handle_key_event(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();

        assert!(app.nav_path.is_empty());
        assert_eq!(app.selected_property, 3);
        assert_eq!(app.status, "Moved up one level");
    }

    #[test]
    fn editing_escape_cancels_and_returns_main() {
        let mut app = test_app();
        app.current_screen = CurrentScreen::Editing;
        app.currently_editing = Some(EditingField::Key);
        app.editing_index = Some(0);
        app.editing_kind = EntryKind::List;

        handle_key_event(&mut app, KeyCode::Esc, KeyModifiers::NONE).unwrap();

        assert!(app.current_screen == CurrentScreen::Main);
        assert!(app.currently_editing.is_none());
        assert!(app.editing_index.is_none());
        assert!(app.editing_kind == EntryKind::Scalar);
    }

    #[test]
    fn inspect_scroll_moves_with_arrows() {
        let mut app = test_app();
        app.current_screen = CurrentScreen::Inspect;

        handle_key_event(&mut app, KeyCode::Down, KeyModifiers::NONE).unwrap();
        handle_key_event(&mut app, KeyCode::Down, KeyModifiers::NONE).unwrap();
        handle_key_event(&mut app, KeyCode::Up, KeyModifiers::NONE).unwrap();

        assert_eq!(app.inspect_scroll, 1);
    }

    #[test]
    fn path_prompt_submit_empty_keeps_prompt_and_sets_error() {
        let mut app = test_app();
        app.current_screen = CurrentScreen::PathPrompt;
        app.path_prompt_action = Some(PathPromptAction::Save);
        app.path_prompt_input = String::from("   ");

        handle_key_event(&mut app, KeyCode::Enter, KeyModifiers::NONE).unwrap();

        assert!(app.current_screen == CurrentScreen::PathPrompt);
        assert_eq!(app.status, "Path is required");
    }

    #[test]
    fn exit_cancel_returns_previous_screen() {
        let mut app = test_app();
        app.current_screen = CurrentScreen::Exiting;
        app.previous_screen = CurrentScreen::Inspect;

        handle_key_event(&mut app, KeyCode::Char('n'), KeyModifiers::NONE).unwrap();

        assert!(app.current_screen == CurrentScreen::Inspect);
    }

    #[test]
    fn ctrl_c_marks_should_quit() {
        let mut app = test_app();
        handle_key_event(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL).unwrap();
        assert!(app.should_quit);
    }
}
