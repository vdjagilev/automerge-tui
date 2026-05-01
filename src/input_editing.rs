use crossterm::event::KeyCode;

use crate::domain::{EntryKind, ValueType};
use crate::state::{App, EditingField};

pub enum EditingAction {
    Cancel,
    ToggleField,
    SubmitOrAdvance,
    StepKind(isize),
    StepType(isize),
    BackspaceKey,
    BackspaceValue,
    SetKind(EntryKind),
    SetType(ValueType),
    AppendKey(char),
    AppendValue(char),
}

pub fn map_editing_key_to_action(app: &App, code: KeyCode) -> Option<EditingAction> {
    match code {
        KeyCode::Esc => Some(EditingAction::Cancel),
        KeyCode::Tab => Some(EditingAction::ToggleField),
        KeyCode::Enter => Some(EditingAction::SubmitOrAdvance),
        KeyCode::Left if matches!(app.currently_editing, Some(EditingField::Type)) => {
            Some(EditingAction::StepType(-1))
        }
        KeyCode::Left if matches!(app.currently_editing, Some(EditingField::Kind)) => {
            Some(EditingAction::StepKind(-1))
        }
        KeyCode::Right if matches!(app.currently_editing, Some(EditingField::Type)) => {
            Some(EditingAction::StepType(1))
        }
        KeyCode::Right if matches!(app.currently_editing, Some(EditingField::Kind)) => {
            Some(EditingAction::StepKind(1))
        }
        KeyCode::Backspace if matches!(app.currently_editing, Some(EditingField::Key)) => {
            Some(EditingAction::BackspaceKey)
        }
        KeyCode::Backspace if matches!(app.currently_editing, Some(EditingField::Value)) => {
            Some(EditingAction::BackspaceValue)
        }
        KeyCode::Char(ch) if matches!(app.currently_editing, Some(EditingField::Key)) => {
            Some(EditingAction::AppendKey(ch))
        }
        KeyCode::Char(ch) if matches!(app.currently_editing, Some(EditingField::Value)) => {
            Some(EditingAction::AppendValue(ch))
        }
        KeyCode::Char(ch) if matches!(app.currently_editing, Some(EditingField::Kind)) => {
            match ch.to_ascii_lowercase() {
                's' => Some(EditingAction::SetKind(EntryKind::Scalar)),
                't' => Some(EditingAction::SetKind(EntryKind::Text)),
                'm' => Some(EditingAction::SetKind(EntryKind::Map)),
                'l' => Some(EditingAction::SetKind(EntryKind::List)),
                _ => None,
            }
        }
        KeyCode::Char(ch) if matches!(app.currently_editing, Some(EditingField::Type)) => {
            match ch.to_ascii_lowercase() {
                'a' => Some(EditingAction::SetType(ValueType::Auto)),
                's' => Some(EditingAction::SetType(ValueType::Str)),
                'i' => Some(EditingAction::SetType(ValueType::Int)),
                'u' => Some(EditingAction::SetType(ValueType::Uint)),
                'f' => Some(EditingAction::SetType(ValueType::F64)),
                'b' => Some(EditingAction::SetType(ValueType::Bool)),
                'n' => Some(EditingAction::SetType(ValueType::Null)),
                't' => Some(EditingAction::SetType(ValueType::Timestamp)),
                'c' => Some(EditingAction::SetType(ValueType::Counter)),
                _ => None,
            }
        }
        _ => None,
    }
}
