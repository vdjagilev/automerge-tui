use crossterm::event::KeyCode;

use crate::state::App;

pub enum MainAction {
    EnterExitPrompt,
    ReloadFromDisk,
    SaveToDisk,
    OpenInspect,
    ToggleTheme,
    RequestPathPrompt,
    StartNewPairEditing,
    StartEditSelectedPair,
    RemoveSelectedProperty,
    NavigateUpLevel,
    MoveSelectionUp,
    MoveSelectionDown,
    BackspacePath,
    AppendPathChar(char),
}

pub fn map_main_key_to_action(app: &App, code: KeyCode) -> Option<MainAction> {
    match code {
        KeyCode::Char('q') => Some(MainAction::EnterExitPrompt),
        KeyCode::Char('r') => Some(MainAction::ReloadFromDisk),
        KeyCode::Char('s') => Some(MainAction::SaveToDisk),
        KeyCode::Char('i') => Some(MainAction::OpenInspect),
        KeyCode::Char('T') => Some(MainAction::ToggleTheme),
        KeyCode::Char('p') => Some(MainAction::RequestPathPrompt),
        KeyCode::Char('e') => Some(MainAction::StartNewPairEditing),
        KeyCode::Enter => Some(MainAction::StartEditSelectedPair),
        KeyCode::Delete => Some(MainAction::RemoveSelectedProperty),
        KeyCode::Char('b') => Some(MainAction::NavigateUpLevel),
        KeyCode::Esc if !app.nav_path.is_empty() => Some(MainAction::NavigateUpLevel),
        KeyCode::Up => Some(MainAction::MoveSelectionUp),
        KeyCode::Down => Some(MainAction::MoveSelectionDown),
        KeyCode::Backspace if !app.nav_path.is_empty() => Some(MainAction::NavigateUpLevel),
        KeyCode::Backspace => Some(MainAction::BackspacePath),
        KeyCode::Char(ch) if app.nav_path.is_empty() => Some(MainAction::AppendPathChar(ch)),
        _ => None,
    }
}
