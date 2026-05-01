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
5. Open inspect screen to browse root values.

## Data Scope (Current)

- Editing supports nested map/list containers via drill-down navigation.
- Popup editing supports entry kind selection: scalar, text, map, list.
- List levels use automatic `[index]` keys and normalize indexes after mutations.
- Text objects are loaded, editable in the popup, and preserved on save.
- Inspect view displays readable root entries with value type and object id context.
- Unsupported property types are skipped during editable prefill.
