# Architecture Notes

## High-Level Design

The app is state-driven and screen-based. UI rendering and input handling are determined by explicit mode enums.

## State Model

- `CurrentScreen`: main navigation state.
  - Main
  - Editing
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
- Inspect rows and scroll offset
- Status messages

## Persistence Model

- Save writes staged properties into the target Automerge file.
- Save prunes root keys not present in staged entries to avoid stale data.
- Text objects are recreated with their existing text content preserved.
- If the file exists, it is loaded and updated.
- If the file does not exist, a new Automerge document is created.

## Rendering Model

- Main screen: title/path, property list, status/help footer.
- Editing popup: centered modal with Key, Kind, Type (scalar-only), and Value fields.
- Inspect screen: root entries with scrolling.
- Exit popup: confirmation modal.

## Event Handling Model

- Input is routed by current screen.
- Main-screen keybinds handle navigation and CRUD-like staging behavior.
- Editing-screen keybinds handle field focus and commit/cancel behavior.
- Inspect-screen keybinds handle scroll/back behavior.
- Exit-screen keybinds handle confirm/cancel.

## Why This Structure

- Prevents lost state when moving between screens.
- Makes keybind behavior deterministic.
- Keeps future features (tree navigation/history) additive.
