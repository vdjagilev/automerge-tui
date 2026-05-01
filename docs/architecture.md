# Architecture Notes

## High-Level Design

The app is state-driven and screen-based. UI rendering and input handling are determined by explicit mode enums, with orchestration in `main` and behavior split into dedicated modules.

## Module Boundaries

- `main`: bootstraps terminal runtime, owns loop, delegates render and key handling.
- `ui` layer: screen/dialog rendering only.
- `input_controller` + mode mappers: translates key events into mode-specific actions.
- `app_logic`: mutates `App` state and executes transitions.
- `persistence`: read/write/preview Automerge document operations.
- `inspect`: derives inspect rows from bytes/path with mode + version context.
- `domain`/`domain_logic`: shared data structures and pure conversion/parsing utilities.

## State Model

- `CurrentScreen`: main navigation state.
  - Main
  - Editing
  - PathPrompt
  - Inspect
  - Exiting
- `EditingField`: focused field in the edit popup.
  - Key
  - Kind
  - Type
  - Value

App state stores:

- Document path input
- In-memory staged entries (`RootEntry`) with recursive `RootValue` variants
- Selection index for properties list
- Navigation stacks for nested drill-down (`nav_path`, selection stack, list-level stack)
- Editing popup buffers (key input, value input, kind, scalar type, optional edit index)
- Inspect rows, scroll, mode, and version state (`inspect_mode`, `inspect_version_index`, `inspect_version_count`)
- Path prompt action/input for path-required flows (reload/save/inspect)
- Status messages

## Persistence Model

- Save writes staged properties into the target Automerge file.
- Save prunes root keys not present in staged entries to avoid stale data.
- Text objects are recreated with their existing text content preserved.
- If the file exists, it is loaded and updated.
- If the file does not exist, a new Automerge document is created.
- Inspect preview can build bytes from staged entries without writing to disk.

## Rendering Model

- Main screen: title/path, property list, status/help footer.
- Editing popup: centered modal with Key, Kind, Type (scalar-only), and Value fields.
- Path prompt: centered modal used when save/reload/inspect is requested with empty path.
- Inspect screen: root entries with scrolling.
- Exit popup: confirmation modal.

## Event Handling Model

- Input is routed by current screen via centralized controller dispatch.
- Main-screen keybinds handle navigation, drill-down, and staged CRUD behavior.
- Editing-screen keybinds handle field focus and commit/cancel behavior.
- Path-prompt keybinds handle path entry and action continuation/cancel.
- Inspect-screen keybinds handle scroll/back/mode toggle/version stepping behavior.
- Exit-screen keybinds handle confirm/cancel.

## Why This Structure

- Prevents lost state when moving between screens.
- Makes keybind behavior deterministic.
- Keeps future features (tree navigation/history) additive.
- Supports targeted tests at layer boundaries without requiring full TUI execution.
