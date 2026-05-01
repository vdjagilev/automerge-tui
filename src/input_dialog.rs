use crossterm::event::KeyCode;

pub enum PathPromptKeyAction {
    Cancel,
    Submit,
    Backspace,
    AppendChar(char),
}

pub enum ExitKeyAction {
    ConfirmExit,
    CancelExit,
}

pub fn map_path_prompt_key_to_action(code: KeyCode) -> Option<PathPromptKeyAction> {
    match code {
        KeyCode::Esc => Some(PathPromptKeyAction::Cancel),
        KeyCode::Enter => Some(PathPromptKeyAction::Submit),
        KeyCode::Backspace => Some(PathPromptKeyAction::Backspace),
        KeyCode::Char(ch) => Some(PathPromptKeyAction::AppendChar(ch)),
        _ => None,
    }
}

pub fn map_exit_key_to_action(code: KeyCode) -> Option<ExitKeyAction> {
    match code {
        KeyCode::Char('y') => Some(ExitKeyAction::ConfirmExit),
        KeyCode::Char('n') | KeyCode::Char('q') | KeyCode::Esc => Some(ExitKeyAction::CancelExit),
        _ => None,
    }
}
