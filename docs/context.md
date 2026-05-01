# Project Context

This project is a terminal UI (TUI) for inspecting and editing Automerge CRDT documents.

## Core Stack

- Rust (Cargo project)
- ratatui for UI rendering
- crossterm for terminal events and screen handling
- automerge for CRDT document load/save and traversal
- anyhow for error handling

## Current Product Direction

- Main focus: local-file Automerge document editing and inspection.
- UI style target: similar flow to the ratatui JSON editor tutorial.
- Reliability target: state-machine-first navigation to avoid accidental state loss.

## Current User Flows

1. Load a document path in the main screen.
2. Reload existing editable root properties from disk.
3. Add/edit/delete staged entries in UI (scalar, text, map, list).
4. Drill into nested map/list entries and edit at the current level.
5. Save staged properties to disk.
6. Open inspect screen for current-heads or versioned history snapshots.

## Current Code Organization

- `src/main.rs`: startup, terminal lifecycle, and main event loop orchestration.
- `src/state.rs`: `App` state and mode enums (`CurrentScreen`, `InspectMode`, etc.).
- `src/domain.rs` + `src/domain_logic.rs`: data model and pure parsing/transform helpers.
- `src/persistence.rs`: Automerge save/load/preview-byte behavior.
- `src/inspect.rs`: inspect row generation with mode-aware and version-aware metadata.
- `src/app_logic.rs`: app state transitions and screen-level behavior methods.
- `src/input_controller.rs` + mode mappers: centralized key dispatch by screen/mode.
- `src/ui.rs` + `src/ui/*`: render coordination and screen/dialog subviews.

## Data Scope (Current)

- Editing supports nested map/list containers via drill-down navigation.
- Popup editing supports entry kind selection: scalar, text, map, list.
- List levels use automatic `[index]` keys and normalize indexes after mutations.
- Text objects are loaded, editable in the popup, and preserved on save.
- Inspect view displays readable root entries with value type and object id context.
- Inspect supports `simple` and `debug` modes and version stepping over document change heads.
- Unsupported property types are skipped during editable prefill.

## Test Coverage Baseline

- `domain_logic` tests cover parser/value helper behavior.
- `input_controller` tests cover mode-specific key dispatch and critical transitions.
- `app_logic` tests cover selected state transitions (navigation/editing/value-type stepping).
- `persistence` tests cover roundtrip load/save, stale-key pruning, and preview-bytes behavior.
- `inspect` tests cover version counting, historical selected-value snapshots, and clamped version index handling.
