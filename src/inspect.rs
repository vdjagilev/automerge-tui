use anyhow::{Context, Result};
use automerge::{Automerge, ChangeHash, ROOT, ReadDoc, ScalarValue, Value};

use crate::domain_logic::parse_list_index_key;
use crate::state::InspectMode;

pub fn load_inspect_rows_from_path(
    path: &str,
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    load_inspect_rows_from_bytes(
        &bytes,
        nav_path,
        selected_key,
        inspect_mode,
        inspect_version_index,
    )
}

pub fn load_inspect_rows_from_bytes(
    bytes: &[u8],
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let doc = Automerge::load(&bytes).context("Failed to decode Automerge document")?;
    load_inspect_rows_from_doc(&doc, nav_path, selected_key, inspect_mode, inspect_version_index)
}

fn load_inspect_rows_from_doc(
    doc: &Automerge,
    nav_path: &[String],
    selected_key: Option<&str>,
    inspect_mode: InspectMode,
    inspect_version_index: usize,
) -> Result<(Vec<String>, usize)> {
    let changes = doc.get_changes(&[]);
    let version_count = changes.len() + 1;
    let version_idx = inspect_version_index.min(changes.len());
    let selected_change_pos = if version_idx == 0 {
        None
    } else {
        Some(changes.len() - version_idx)
    };
    let version_heads: Option<Vec<ChangeHash>> = if version_idx == 0 {
        None
    } else {
        selected_change_pos.map(|pos| vec![changes[pos].hash()])
    };
    let version_label = if version_idx == 0 {
        String::from("current-heads")
    } else {
        format!("change-{}", version_idx)
    };

    let mut rows = Vec::new();
    rows.push(format!(
        "=== Automerge Inspect ({}, {}) ===",
        inspect_mode.as_str(),
        version_label
    ));

    let mut target_segments = nav_path.to_vec();
    if let Some(key) = selected_key {
        target_segments.push(key.to_string());
    }
    let target_path = if target_segments.is_empty() {
        String::from("root")
    } else {
        format!("root/{}", target_segments.join("/"))
    };
    rows.push(format!("Target path: {target_path}"));
    rows.push(format!("Version index: {version_idx}/{}", changes.len()));

    let stats = doc.stats();
    rows.push(format!("Doc stats: ops={}", stats.num_ops));

    let heads = version_heads.clone().unwrap_or_else(|| doc.get_heads());
    rows.push(format!("Heads ({}):", heads.len()));
    for head in &heads {
        rows.push(format!("  {:?}", head));
    }

    rows.push(format!("Changes available: {}", changes.len()));

    if let Some(selected_key) = selected_key {
        rows.push(String::new());
        rows.push(String::from("--- Highlighted Value Snapshot ---"));

        let parent_obj = resolve_obj_at_heads(doc, nav_path, version_heads.as_deref())?;
        match parent_obj {
            Some(parent_obj) => {
                let current = if let Some(heads) = version_heads.as_deref() {
                    get_prop_at_dynamic(doc, &parent_obj, selected_key, heads)?
                } else {
                    get_prop_dynamic(doc, &parent_obj, selected_key)?
                };
                let all_conflicts = if let Some(heads) = version_heads.as_deref() {
                    get_all_prop_at_dynamic(doc, &parent_obj, selected_key, heads)?
                } else {
                    get_all_prop_dynamic(doc, &parent_obj, selected_key)?
                };

                if let Some((value, exid)) = current {
                    rows.push(format!("Selected key: {selected_key}"));
                    rows.push(format!("Resolved id: {exid}"));
                    rows.push(format!("Value: {}", format_value(value)));
                } else {
                    rows.push(format!("Selected key '{selected_key}' not found at chosen version"));
                }
                rows.push(format!("Conflict values: {}", all_conflicts.len()));
                for (idx, (value, exid)) in all_conflicts.iter().enumerate() {
                    rows.push(format!("  conflict[{idx}] id={exid} value={}", format_value(value.clone())));
                }
            }
            None => {
                rows.push(String::from("Could not resolve parent path for highlighted selection"));
            }
        }

        if inspect_mode == InspectMode::Debug {
            rows.push(String::new());
            rows.push(String::from("--- Highlighted Value Timeline (By Change Head) ---"));

            let mut previous_snapshot = String::new();
            let mut has_previous = false;
            for (idx, change) in changes.iter().enumerate().rev() {
                let one_head = [change.hash()];
                let snapshot = value_snapshot_for_heads(doc, nav_path, selected_key, &one_head)?;
                let changed = !has_previous || snapshot != previous_snapshot;
                let marker = if changed { "*" } else { " " };
                let display_version = changes.len() - idx;
                let selected_marker = if version_idx == display_version {
                    "<selected>"
                } else {
                    ""
                };

                rows.push(format!(
                    "{} v#{} {} hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={}",
                    marker,
                    display_version,
                    selected_marker,
                    change.hash(),
                    change.seq(),
                    change.actor_id(),
                    change.timestamp(),
                    change.deps().len(),
                    change.start_op(),
                    change.max_op(),
                    change.len(),
                ));
                rows.push(format!("    value={snapshot}"));
                if let Some(message) = change.message() {
                    rows.push(format!("    message={message}"));
                }
                if !change.deps().is_empty() {
                    rows.push(format!("    deps={:?}", change.deps()));
                }

                previous_snapshot = snapshot;
                has_previous = true;
            }
        }
    } else {
        rows.push(String::new());
        rows.push(String::from("No highlighted entry at this level; showing root summary."));
        if let Some(heads) = version_heads.as_deref() {
            rows.extend(read_root_rows_at(doc, heads)?);
        } else {
            rows.extend(read_root_rows(doc)?);
        }
    }

    if inspect_mode == InspectMode::Debug {
        rows.push(String::new());
        rows.push(String::from("--- Full Change Metadata ---"));
        for (idx, change) in changes.iter().enumerate().rev() {
            let display_version = changes.len() - idx;
            let selected_marker = if version_idx == display_version {
                " <selected>"
            } else {
                ""
            };
            rows.push(format!(
                "v#{}{} hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={} raw_bytes={} extra_bytes={}",
                display_version,
                selected_marker,
                change.hash(),
                change.seq(),
                change.actor_id(),
                change.timestamp(),
                change.deps().len(),
                change.start_op(),
                change.max_op(),
                change.len(),
                change.raw_bytes().len(),
                change.extra_bytes().len(),
            ));
            if let Some(message) = change.message() {
                rows.push(format!("  message={message}"));
            }
            if !change.deps().is_empty() {
                rows.push(format!("  deps={:?}", change.deps()));
            }
        }
    } else if version_idx > 0 {
        if let Some(pos) = selected_change_pos {
            let change = &changes[pos];
            rows.push(String::new());
            rows.push(String::from("--- Selected Version Metadata ---"));
            rows.push(format!(
                "hash={:?} seq={} actor={} ts={} deps={} start_op={} max_op={} ops={}",
                change.hash(),
                change.seq(),
                change.actor_id(),
                change.timestamp(),
                change.deps().len(),
                change.start_op(),
                change.max_op(),
                change.len(),
            ));
            if let Some(message) = change.message() {
                rows.push(format!("message={message}"));
            }
        }
    }

    Ok((rows, version_count))
}

fn get_prop_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
) -> Result<Option<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get(obj, index)?)
    } else {
        Ok(doc.get(obj, key)?)
    }
}

fn get_prop_at_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
    heads: &[ChangeHash],
) -> Result<Option<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_at(obj, index, heads)?)
    } else {
        Ok(doc.get_at(obj, key, heads)?)
    }
}

fn get_all_prop_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
) -> Result<Vec<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_all(obj, index)?)
    } else {
        Ok(doc.get_all(obj, key)?)
    }
}

fn get_all_prop_at_dynamic<'a>(
    doc: &'a Automerge,
    obj: &automerge::ObjId,
    key: &str,
    heads: &[ChangeHash],
) -> Result<Vec<(Value<'a>, automerge::ObjId)>> {
    if let Some(index) = parse_list_index_key(key) {
        Ok(doc.get_all_at(obj, index, heads)?)
    } else {
        Ok(doc.get_all_at(obj, key, heads)?)
    }
}

fn resolve_obj_at_heads(
    doc: &Automerge,
    nav_path: &[String],
    heads: Option<&[ChangeHash]>,
) -> Result<Option<automerge::ObjId>> {
    let mut current = ROOT;

    for segment in nav_path {
        let value = if let Some(heads) = heads {
            get_prop_at_dynamic(doc, &current, segment, heads)?
        } else {
            get_prop_dynamic(doc, &current, segment)?
        };

        match value {
            Some((Value::Object(_), id)) => current = id,
            Some((_, _)) => return Ok(None),
            None => return Ok(None),
        }
    }

    Ok(Some(current))
}

fn value_snapshot_for_heads(
    doc: &Automerge,
    nav_path: &[String],
    selected_key: &str,
    heads: &[ChangeHash],
) -> Result<String> {
    let Some(parent_obj) = resolve_obj_at_heads(doc, nav_path, Some(heads))? else {
        return Ok(String::from("<parent-missing>"));
    };

    let Some((value, id)) = get_prop_at_dynamic(doc, &parent_obj, selected_key, heads)? else {
        return Ok(String::from("<missing>"));
    };

    Ok(format!("id={id} value={}", format_value(value)))
}

fn read_root_rows_at(doc: &Automerge, heads: &[ChangeHash]) -> Result<Vec<String>> {
    let mut rows = Vec::new();

    for entry in doc.map_range_at(ROOT, .., heads) {
        let key = entry.key.to_string();
        let id = entry.id();
        let value_text = format_value(entry.value.into_value());
        rows.push(format!("{key}: {value_text} [{id}]"));
    }

    rows.sort();
    Ok(rows)
}

fn read_root_rows(doc: &Automerge) -> Result<Vec<String>> {
    let mut rows = Vec::new();

    for entry in doc.map_range(ROOT, ..) {
        let key = entry.key.to_string();
        let id = entry.id();
        let value_text = format_value(entry.value.into_value());
        rows.push(format!("{key}: {value_text} [{id}]"));
    }

    rows.sort();
    Ok(rows)
}

fn format_value(value: Value<'_>) -> String {
    match value {
        Value::Object(obj_type) => format!("<{obj_type:?}>"),
        Value::Scalar(scalar) => format_scalar(scalar.into_owned()),
    }
}

fn format_scalar(value: ScalarValue) -> String {
    match value {
        ScalarValue::Null => "null (Null)".to_string(),
        ScalarValue::Boolean(v) => format!("{v} (Bool)"),
        ScalarValue::Bytes(v) => format!("{} bytes (Bytes)", v.len()),
        ScalarValue::Counter(v) => format!("{} (Counter)", v),
        ScalarValue::F64(v) => format!("{v} (F64)"),
        ScalarValue::Int(v) => format!("{v} (Int)"),
        ScalarValue::Str(v) => format!("\"{v}\" (Str)"),
        ScalarValue::Timestamp(v) => format!("{v} (Timestamp ms)"),
        ScalarValue::Uint(v) => format!("{v} (Uint)"),
        ScalarValue::Unknown { type_code, bytes } => {
            format!("unknown type {type_code} ({} bytes)", bytes.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use automerge::transaction::Transactable;
    use automerge::{AutoCommit, ROOT};

    use super::load_inspect_rows_from_bytes;
    use crate::state::InspectMode;

    fn doc_bytes_with_scalar_versions() -> Vec<u8> {
        let mut doc = AutoCommit::new();
        doc.put(ROOT, "name", 1).expect("initial write should succeed");
        doc.commit();
        doc.put(ROOT, "name", 2).expect("second write should succeed");
        doc.commit();
        doc.save()
    }

    #[test]
    fn inspect_rows_report_version_count_and_current_summary() {
        let bytes = doc_bytes_with_scalar_versions();

        let (rows, version_count) = load_inspect_rows_from_bytes(
            &bytes,
            &[],
            None,
            InspectMode::Simple,
            0,
        )
        .expect("inspect load should succeed");

        assert_eq!(version_count, 3);
        assert!(rows.iter().any(|row| row.contains("Version index: 0/2")));
        assert!(rows
            .iter()
            .any(|row| row.contains("No highlighted entry at this level")));
        assert!(rows.iter().any(|row| row.contains("name: 2 (Int)")));
    }

    #[test]
    fn inspect_rows_selected_value_reflects_historical_versions() {
        let bytes = doc_bytes_with_scalar_versions();

        let (rows_latest, _) = load_inspect_rows_from_bytes(
            &bytes,
            &[],
            Some("name"),
            InspectMode::Simple,
            1,
        )
        .expect("inspect latest change should load");
        assert!(rows_latest.iter().any(|row| row.contains("Value: 2 (Int)")));

        let (rows_older, _) = load_inspect_rows_from_bytes(
            &bytes,
            &[],
            Some("name"),
            InspectMode::Simple,
            2,
        )
        .expect("inspect older change should load");
        assert!(rows_older.iter().any(|row| row.contains("Value: 1 (Int)")));
        assert!(rows_older
            .iter()
            .any(|row| row.contains("--- Selected Version Metadata ---")));
    }

    #[test]
    fn inspect_rows_clamp_requested_version_index() {
        let bytes = doc_bytes_with_scalar_versions();

        let (rows, version_count) = load_inspect_rows_from_bytes(
            &bytes,
            &[],
            Some("name"),
            InspectMode::Simple,
            99,
        )
        .expect("inspect load should succeed");

        assert_eq!(version_count, 3);
        assert!(rows.iter().any(|row| row.contains("Version index: 2/2")));
        assert!(rows
            .iter()
            .any(|row| row.contains("=== Automerge Inspect (simple, change-2) ===")));
    }
}
