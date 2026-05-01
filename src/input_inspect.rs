use crossterm::event::KeyCode;

pub enum InspectAction {
    EnterExitPrompt,
    BackToMain,
    ToggleTheme,
    ToggleMode,
    ResetVersion,
    StepVersion(isize),
    ScrollUp,
    ScrollDown,
}

pub fn map_inspect_key_to_action(code: KeyCode) -> Option<InspectAction> {
    match code {
        KeyCode::Char('q') => Some(InspectAction::EnterExitPrompt),
        KeyCode::Char('b') | KeyCode::Esc => Some(InspectAction::BackToMain),
        KeyCode::Char('T') => Some(InspectAction::ToggleTheme),
        KeyCode::Char('d') => Some(InspectAction::ToggleMode),
        KeyCode::Char('v') => Some(InspectAction::ResetVersion),
        KeyCode::Left => Some(InspectAction::StepVersion(-1)),
        KeyCode::Right => Some(InspectAction::StepVersion(1)),
        KeyCode::Up => Some(InspectAction::ScrollUp),
        KeyCode::Down => Some(InspectAction::ScrollDown),
        _ => None,
    }
}
