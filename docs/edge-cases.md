# Edge Cases and Expectations

## File and IO

1. Empty path input.
- Expect validation error and no save/inspect action.

2. Non-existent file on reload.
- Expect empty properties list; should not crash.

3. Existing file is not valid Automerge binary.
- Expect decode error surfaced in status.

4. File permissions prevent read/write.
- Expect actionable status error.

5. Inspect requested from staged unsaved edits.
- Expect preview-byte inspect path to avoid writing file contents.

## Property Parsing

1. Missing '=' in property pair.
- Reject and keep editing mode active.

2. Empty key (e.g., '=value').
- Reject as invalid.

3. Explicit type parse failures (`int:abc`, `bool:maybe`).
- Reject and show parse error.

4. Duplicate keys.
- Last edit should replace existing staged key entry.

5. Strings with ':' characters.
- Typed format uses first ':' after '=' as type separator.
- Recommend `str:` prefix for clarity when ambiguous.

## UI and Navigation

1. Back from inspect to main.
- Staged properties should remain intact.

2. Switching screens repeatedly.
- No implicit reset of edit buffers unless user commits/cancels.

3. Selection bounds after delete.
- Selected index should clamp safely.

4. Very long property values.
- UI should remain usable; text may clip/wrap depending on widget.

5. Terminal resize while popup visible.
- Popup should remain centered relative to new area.

6. Path-required actions triggered with empty path.
- Enter path-prompt mode and preserve requested action context (reload/save/inspect).

7. Ctrl+C in any mode.
- Set `should_quit` and exit loop without destructive side effects.

## Data Coverage Limits (Current)

1. Nested map/list entries are editable via drill-down.
- List levels should keep keys auto-indexed (`[0]`, `[1]`, ...) after add/delete.

2. Bytes/unknown scalar types may be skipped in editable prefill.
- Inspect view should still surface them where possible.

3. Text objects are preserved during load/save.
- Direct text editing uses the popup Value field when kind is `text`.

## Future Feature Risk Areas

1. Nested tree editing
- Must define stable path addressing and object identity handling.

2. History view
- Must avoid expensive full recompute on every key event.

3. Rich rendering (markdown/binary)
- Must separate display transforms from persisted CRDT values.
