# automerge-tui

A terminal UI for loading, inspecting, and editing Automerge CRDT documents. Just a vibe-coded stuff.

![Main view](docs/screen1.png)

![Inspect and history view](docs/screen2.png)

![Dialog view](docs/screen3.png)

## What This Project Is About

automerge-tui is a local-first command line app that lets you work with Automerge files in an interactive TUI.

You can:
- load an Automerge document from disk
- view and edit root and nested values
- work with scalar, map, list, and text values
- inspect document state and historical versions
- save updated content back to disk

The app is designed around explicit state transitions and mode-specific input handling, so behavior stays predictable while editing.

## Tech Stack

- Rust
- ratatui (terminal UI)
- crossterm (terminal events)
- automerge (CRDT engine)
- anyhow (error handling)

## High-Level Structure

- `src/main.rs`: app bootstrap, terminal lifecycle, run loop
- `src/state.rs`: app state and screen/mode enums
- `src/app_logic.rs`: state transitions and user actions
- `src/input_controller.rs`: key event dispatch by mode
- `src/ui.rs` and `src/ui/*`: rendering logic
- `src/persistence.rs`: load/save/preview Automerge docs
- `src/inspect.rs`: inspect rows, metadata, version views
- `src/domain.rs` and `src/domain_logic.rs`: core data types and parsing helpers

## Run Locally

Requirements:
- Rust toolchain (stable)

Build and run:

```bash
cargo run
```

Run tests:

```bash
cargo test
```

Check compile status:

```bash
cargo check
```

## Current Status

The codebase is modularized and covered by focused tests for:
- input dispatch and mode transitions
- app-level navigation/editing transitions
- persistence roundtrip and key synchronization
- inspect version reporting and historical snapshots

## Project Goals

- reliable state-machine behavior
- clear, mode-specific key handling
- safe persistence behavior without silent data loss
- extensible foundation for deeper inspect/history features
