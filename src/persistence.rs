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
