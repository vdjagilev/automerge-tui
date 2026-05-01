use std::collections::HashSet;

use anyhow::{Context, Result};
use automerge::transaction::Transactable;
use automerge::{AutoCommit, Automerge, ObjType, ROOT, ReadDoc, ScalarValue, Value};

use crate::domain::{PropValue, RootEntry, RootValue};

pub fn build_preview_doc_bytes(path: &str, entries: &[RootEntry]) -> Result<Vec<u8>> {
    let mut doc = if std::path::Path::new(path).exists() {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read existing Automerge file at {path}"))?;
        AutoCommit::load(&bytes)
            .with_context(|| format!("Failed to decode existing Automerge file at {path}"))?
    } else {
        AutoCommit::new()
    };

    sync_root_keys(&mut doc, entries)?;
    for entry in entries {
        put_root_entry(&mut doc, entry)?;
    }

    Ok(doc.save())
}

pub fn create_file_with_props(path: &str, entries: &[RootEntry]) -> Result<()> {
    let mut doc = if std::path::Path::new(path).exists() {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read existing Automerge file at {path}"))?;
        AutoCommit::load(&bytes)
            .with_context(|| format!("Failed to decode existing Automerge file at {path}"))?
    } else {
        AutoCommit::new()
    };

    sync_root_keys(&mut doc, entries)?;

    for entry in entries {
        put_root_entry(&mut doc, entry)?;
    }

    let bytes = doc.save();
    std::fs::write(path, bytes).with_context(|| format!("Failed to write Automerge file at {path}"))?;
    Ok(())
}

pub fn load_editable_properties_from_path(path: &str) -> Result<(Vec<RootEntry>, usize)> {
    if !std::path::Path::new(path).exists() {
        return Ok((Vec::new(), 0));
    }

    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read Automerge file at {path}"))?;
    let doc = Automerge::load(&bytes)
        .with_context(|| format!("Failed to decode Automerge file at {path}"))?;

    Ok(load_map_entries(&doc, &ROOT))
}

fn sync_root_keys(doc: &mut AutoCommit, entries: &[RootEntry]) -> Result<()> {
    let desired_keys: HashSet<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
    let existing_keys: Vec<String> = doc
        .map_range(ROOT, ..)
        .map(|item| item.key.to_string())
        .collect();

    for key in existing_keys {
        if !desired_keys.contains(key.as_str()) {
            doc.delete(ROOT, key.as_str())?;
        }
    }

    Ok(())
}

fn put_root_value(doc: &mut AutoCommit, key: &str, value: PropValue) -> Result<()> {
    match value {
        PropValue::Null => doc.put(ROOT, key, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.put(ROOT, key, v)?,
        PropValue::Int(v) => doc.put(ROOT, key, v)?,
        PropValue::Uint(v) => doc.put(ROOT, key, v)?,
        PropValue::Float(v) => doc.put(ROOT, key, v)?,
        PropValue::Timestamp(v) => doc.put(ROOT, key, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.put(ROOT, key, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.put(ROOT, key, v)?,
    }
    Ok(())
}

fn put_root_entry(doc: &mut AutoCommit, entry: &RootEntry) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => put_root_value(doc, &entry.key, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Map)
                .with_context(|| format!("Failed to create map '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::List)
                .with_context(|| format!("Failed to create list '{}'", entry.key))?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(_text) => {
            let text_obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Text)
                .with_context(|| format!("Failed to create text '{}'", entry.key))?;
            if let RootValue::Text(text) = &entry.value {
                doc.splice_text(&text_obj, 0, 0, text)
                    .with_context(|| format!("Failed to write text '{}'", entry.key))?;
            }
        }
        RootValue::Table(children) => {
            let obj = doc
                .put_object(ROOT, entry.key.as_str(), ObjType::Table)
                .with_context(|| format!("Failed to create table '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_entry_in_map(doc: &mut AutoCommit, parent: &automerge::ObjId, entry: &RootEntry) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => put_scalar_in_map(doc, parent, &entry.key, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Map)
                .with_context(|| format!("Failed to create nested map '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::List)
                .with_context(|| format!("Failed to create nested list '{}'", entry.key))?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(text) => {
            let text_obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Text)
                .with_context(|| format!("Failed to create nested text '{}'", entry.key))?;
            doc.splice_text(&text_obj, 0, 0, text)
                .with_context(|| format!("Failed to write nested text '{}'", entry.key))?;
        }
        RootValue::Table(children) => {
            let obj = doc
                .put_object(parent, entry.key.as_str(), ObjType::Table)
                .with_context(|| format!("Failed to create nested table '{}'", entry.key))?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_entry_in_list(
    doc: &mut AutoCommit,
    parent: &automerge::ObjId,
    index: usize,
    entry: &RootEntry,
) -> Result<()> {
    match &entry.value {
        RootValue::Scalar(v) => insert_scalar_in_list(doc, parent, index, v.clone())?,
        RootValue::Map(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::Map)
                .context("Failed to insert map into list")?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
        RootValue::List(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::List)
                .context("Failed to insert list into list")?;
            for (idx, child) in children.iter().enumerate() {
                put_entry_in_list(doc, &obj, idx, child)?;
            }
        }
        RootValue::Text(text) => {
            let text_obj = doc
                .insert_object(parent, index, ObjType::Text)
                .context("Failed to insert text into list")?;
            doc.splice_text(&text_obj, 0, 0, text)
                .context("Failed to write text inserted into list")?;
        }
        RootValue::Table(children) => {
            let obj = doc
                .insert_object(parent, index, ObjType::Table)
                .context("Failed to insert table into list")?;
            for child in children {
                put_entry_in_map(doc, &obj, child)?;
            }
        }
    }

    Ok(())
}

fn put_scalar_in_map(
    doc: &mut AutoCommit,
    obj: &automerge::ObjId,
    key: &str,
    value: PropValue,
) -> Result<()> {
    match value {
        PropValue::Null => doc.put(obj, key, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.put(obj, key, v)?,
        PropValue::Int(v) => doc.put(obj, key, v)?,
        PropValue::Uint(v) => doc.put(obj, key, v)?,
        PropValue::Float(v) => doc.put(obj, key, v)?,
        PropValue::Timestamp(v) => doc.put(obj, key, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.put(obj, key, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.put(obj, key, v)?,
    }
    Ok(())
}

fn insert_scalar_in_list(
    doc: &mut AutoCommit,
    obj: &automerge::ObjId,
    index: usize,
    value: PropValue,
) -> Result<()> {
    match value {
        PropValue::Null => doc.insert(obj, index, ScalarValue::Null)?,
        PropValue::Bool(v) => doc.insert(obj, index, v)?,
        PropValue::Int(v) => doc.insert(obj, index, v)?,
        PropValue::Uint(v) => doc.insert(obj, index, v)?,
        PropValue::Float(v) => doc.insert(obj, index, v)?,
        PropValue::Timestamp(v) => doc.insert(obj, index, ScalarValue::Timestamp(v))?,
        PropValue::Counter(v) => doc.insert(obj, index, ScalarValue::counter(v))?,
        PropValue::Str(v) => doc.insert(obj, index, v)?,
    }
    Ok(())
}

fn load_map_entries(doc: &Automerge, obj: &automerge::ObjId) -> (Vec<RootEntry>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;

    for item in doc.map_range(obj, ..) {
        let key = item.key.to_string();
        let id = item.id();
        let (value, item_skipped) = load_value_from_doc(doc, item.value.into_value(), id);
        skipped += item_skipped;
        if let Some(value) = value {
            entries.push(RootEntry { key, value });
        }
    }

    entries.sort_by(|a, b| a.key.cmp(&b.key));
    (entries, skipped)
}

fn load_list_entries(doc: &Automerge, obj: &automerge::ObjId) -> (Vec<RootEntry>, usize) {
    let mut entries = Vec::new();
    let mut skipped = 0usize;

    for item in doc.list_range(obj, ..) {
        let key = format!("[{}]", item.index);
        let id = item.id();
        let (value, item_skipped) = load_value_from_doc(doc, item.value.into_value(), id);
        skipped += item_skipped;
        if let Some(value) = value {
            entries.push(RootEntry { key, value });
        }
    }

    (entries, skipped)
}

fn load_value_from_doc(
    doc: &Automerge,
    value: Value<'_>,
    id: automerge::ObjId,
) -> (Option<RootValue>, usize) {
    match value {
        Value::Scalar(scalar) => {
            let converted = scalar_to_root_value(scalar.into_owned());
            let skipped = usize::from(converted.is_none());
            (converted.map(RootValue::Scalar), skipped)
        }
        Value::Object(obj_type) => match obj_type {
            ObjType::Map => {
                let (children, skipped) = load_map_entries(doc, &id);
                (Some(RootValue::Map(children)), skipped)
            }
            ObjType::Table => {
                let (children, skipped) = load_map_entries(doc, &id);
                (Some(RootValue::Table(children)), skipped)
            }
            ObjType::List => {
                let (children, skipped) = load_list_entries(doc, &id);
                (Some(RootValue::List(children)), skipped)
            }
            ObjType::Text => {
                let text = doc.text(&id).unwrap_or_default();
                (Some(RootValue::Text(text)), 0)
            }
        },
    }
}

fn scalar_to_root_value(value: ScalarValue) -> Option<PropValue> {
    match value {
        ScalarValue::Null => Some(PropValue::Null),
        ScalarValue::Boolean(v) => Some(PropValue::Bool(v)),
        ScalarValue::Bytes(_) => None,
        ScalarValue::Counter(v) => {
            let n: i64 = v.into();
            Some(PropValue::Counter(n))
        }
        ScalarValue::F64(v) => Some(PropValue::Float(v)),
        ScalarValue::Int(v) => Some(PropValue::Int(v)),
        ScalarValue::Str(v) => Some(PropValue::Str(v.to_string())),
        ScalarValue::Timestamp(v) => Some(PropValue::Timestamp(v)),
        ScalarValue::Uint(v) => Some(PropValue::Uint(v)),
        ScalarValue::Unknown { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use automerge::{Automerge, ReadDoc, ROOT, ScalarValue, Value};

    use super::{
        build_preview_doc_bytes, create_file_with_props, load_editable_properties_from_path,
    };
    use crate::domain::{PropValue, RootEntry, RootValue};

    fn temp_doc_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "automerge_tui_{label}_{}_{}.am",
            std::process::id(),
            nanos
        ))
    }

    fn find_root_entry<'a>(entries: &'a [RootEntry], key: &str) -> Option<&'a RootEntry> {
        entries.iter().find(|entry| entry.key == key)
    }

    #[test]
    fn create_and_load_roundtrip_preserves_supported_shapes() {
        let path = temp_doc_path("roundtrip");
        let path_str = path.to_string_lossy().to_string();
        let entries = vec![
            RootEntry {
                key: String::from("title"),
                value: RootValue::Scalar(PropValue::Str(String::from("doc"))),
            },
            RootEntry {
                key: String::from("obj"),
                value: RootValue::Map(vec![RootEntry {
                    key: String::from("ok"),
                    value: RootValue::Scalar(PropValue::Bool(true)),
                }]),
            },
            RootEntry {
                key: String::from("arr"),
                value: RootValue::List(vec![
                    RootEntry {
                        key: String::from("ignored"),
                        value: RootValue::Scalar(PropValue::Int(1)),
                    },
                    RootEntry {
                        key: String::from("ignored2"),
                        value: RootValue::Scalar(PropValue::Int(2)),
                    },
                ]),
            },
            RootEntry {
                key: String::from("txt"),
                value: RootValue::Text(String::from("hello")),
            },
        ];

        create_file_with_props(&path_str, &entries).expect("create should succeed");
        let (loaded, skipped) =
            load_editable_properties_from_path(&path_str).expect("load should succeed");

        assert_eq!(skipped, 0);
        assert!(find_root_entry(&loaded, "title").is_some());
        assert!(find_root_entry(&loaded, "obj").is_some());
        assert!(find_root_entry(&loaded, "arr").is_some());
        assert!(find_root_entry(&loaded, "txt").is_some());

        let list_entry = find_root_entry(&loaded, "arr").expect("arr should be present");
        if let RootValue::List(children) = &list_entry.value {
            assert_eq!(children.len(), 2);
            assert_eq!(children[0].key, "[0]");
            assert_eq!(children[1].key, "[1]");
        } else {
            panic!("arr should load as list");
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn create_file_syncs_root_keys_and_removes_stale_entries() {
        let path = temp_doc_path("sync_keys");
        let path_str = path.to_string_lossy().to_string();

        let first = vec![
            RootEntry {
                key: String::from("stale"),
                value: RootValue::Scalar(PropValue::Int(1)),
            },
            RootEntry {
                key: String::from("keep"),
                value: RootValue::Scalar(PropValue::Int(2)),
            },
        ];
        create_file_with_props(&path_str, &first).expect("first write should succeed");

        let second = vec![RootEntry {
            key: String::from("keep"),
            value: RootValue::Scalar(PropValue::Int(9)),
        }];
        create_file_with_props(&path_str, &second).expect("second write should succeed");

        let (loaded, skipped) =
            load_editable_properties_from_path(&path_str).expect("load should succeed");
        assert_eq!(skipped, 0);
        assert!(find_root_entry(&loaded, "stale").is_none());

        let keep = find_root_entry(&loaded, "keep").expect("keep should remain");
        match &keep.value {
            RootValue::Scalar(PropValue::Int(v)) => assert_eq!(*v, 9),
            _ => panic!("keep should be int scalar"),
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn preview_bytes_apply_changes_without_touching_file() {
        let path = temp_doc_path("preview_only");
        let path_str = path.to_string_lossy().to_string();

        let base = vec![RootEntry {
            key: String::from("name"),
            value: RootValue::Scalar(PropValue::Str(String::from("before"))),
        }];
        create_file_with_props(&path_str, &base).expect("base file should be written");
        let before_bytes = std::fs::read(&path).expect("base bytes should exist");

        let preview_entries = vec![RootEntry {
            key: String::from("name"),
            value: RootValue::Scalar(PropValue::Str(String::from("after"))),
        }];
        let preview_bytes =
            build_preview_doc_bytes(&path_str, &preview_entries).expect("preview should build");
        let after_bytes = std::fs::read(&path).expect("file should still exist");

        assert_eq!(before_bytes, after_bytes);

        let preview_doc = Automerge::load(&preview_bytes).expect("preview bytes should decode");
        let value = preview_doc
            .get(ROOT, "name")
            .expect("read should succeed")
            .expect("name should exist");
        match value.0 {
            Value::Scalar(s) => {
                assert!(matches!(s.as_ref(), ScalarValue::Str(v) if v == "after"));
            }
            _ => panic!("name should be scalar string"),
        }

        let _ = std::fs::remove_file(path);
    }
}
