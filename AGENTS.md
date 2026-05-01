# Agents Guide

This file defines the required context and development guardrails for contributors (human or AI agents) working on this repository.

## Read This First (Required)

Before making changes, read these files in order:

1. docs/context.md
2. docs/architecture.md
3. docs/edge-cases.md

These documents are the primary context source for ongoing development.

## Development Rules

1. Preserve state-machine behavior.
- Do not reintroduce screen transitions that recreate app state and lose user edits.

2. Keep UI behavior mode-specific.
- Main, Editing popup, Inspect, and Exit confirmation should have explicit key handling.

3. Avoid silent data loss.
- If parsing fails, keep user input and show a status error.

4. Keep Automerge operations explicit.
- Saving should be intentional and status-visible.
- Loading/prefill should report skipped unsupported values.

5. Keep changes incremental.
- Prefer small, testable updates over large rewrites.

6. Protect behavior with focused tests.
- For changes in mode dispatch, transitions, persistence, or inspect versioning, update/add targeted tests in `input_controller`, `app_logic`, `persistence`, or `inspect`.
- Validate with `cargo test` and `cargo check` before considering work complete.

## Coding Priorities

1. Correctness of state transitions and persistence.
2. UX consistency with JSON-editor-like interaction.
3. Clear status messages for user actions and failures.
4. Extensibility for nested inspection/history features.

## Suggested Next Implementation Areas

1. Inline edit-in-place for selected property row.
2. Nested object tree navigation in inspect view.
3. Document history/change timeline screen.
4. Better handling and visualization of bytes/unknown scalar values.
