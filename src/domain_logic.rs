use anyhow::{Context, Result};

use crate::domain::{PropValue, RootEntry, RootValue, ValueType};

pub fn infer_value(raw: &str) -> PropValue {
    if raw.eq_ignore_ascii_case("null") {
        return PropValue::Null;
    }
    if let Ok(v) = parse_bool(raw) {
        return PropValue::Bool(v);
    }
    if let Ok(v) = raw.parse::<i64>() {
        return PropValue::Int(v);
    }
    if let Ok(v) = raw.parse::<f64>() {
        return PropValue::Float(v);
    }

    let stripped = strip_matching_quotes(raw);
    PropValue::Str(stripped.to_string())
}

pub fn parse_bool(raw: &str) -> Result<bool> {
    if raw.eq_ignore_ascii_case("true") {
        Ok(true)
    } else if raw.eq_ignore_ascii_case("false") {
        Ok(false)
    } else {
        anyhow::bail!("boolean must be true or false")
    }
}

pub fn strip_matching_quotes(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if raw.len() >= 2 {
        let first = bytes[0] as char;
        let last = bytes[raw.len() - 1] as char;
        if (first == '"' && last == '"') || (first == '\'' && last == '\'') {
            return &raw[1..raw.len() - 1];
        }
    }
    raw
}

pub fn build_prop_value(value_input: &str, value_type: ValueType) -> Result<PropValue> {
    let raw = value_input.trim();

    let value = match value_type {
        ValueType::Auto => infer_value(raw),
        ValueType::Str => PropValue::Str(raw.to_string()),
        ValueType::Int => PropValue::Int(raw.parse::<i64>().context("Expected int")?),
        ValueType::Uint => PropValue::Uint(raw.parse::<u64>().context("Expected uint")?),
        ValueType::F64 => PropValue::Float(raw.parse::<f64>().context("Expected f64")?),
        ValueType::Bool => PropValue::Bool(parse_bool(raw).context("Expected bool (true/false)")?),
        ValueType::Null => PropValue::Null,
        ValueType::Timestamp => {
            PropValue::Timestamp(raw.parse::<i64>().context("Expected timestamp as i64")?)
        }
        ValueType::Counter => {
            PropValue::Counter(raw.parse::<i64>().context("Expected counter as i64")?)
        }
    };

    Ok(value)
}

pub fn prop_value_to_editor(value: &PropValue) -> (ValueType, String) {
    match value {
        PropValue::Null => (ValueType::Null, String::new()),
        PropValue::Bool(v) => (ValueType::Bool, v.to_string()),
        PropValue::Int(v) => (ValueType::Int, v.to_string()),
        PropValue::Uint(v) => (ValueType::Uint, v.to_string()),
        PropValue::Float(v) => (ValueType::F64, v.to_string()),
        PropValue::Timestamp(v) => (ValueType::Timestamp, v.to_string()),
        PropValue::Counter(v) => (ValueType::Counter, v.to_string()),
        PropValue::Str(v) => (ValueType::Str, v.clone()),
    }
}

pub fn root_entry_display(entry: &RootEntry) -> String {
    let value_text = match &entry.value {
        RootValue::Scalar(v) => match v {
            PropValue::Null => "null".to_string(),
            PropValue::Bool(v) => v.to_string(),
            PropValue::Int(v) => format!("int:{v}"),
            PropValue::Uint(v) => format!("uint:{v}"),
            PropValue::Float(v) => format!("f64:{v}"),
            PropValue::Timestamp(v) => format!("timestamp:{v}"),
            PropValue::Counter(v) => format!("counter:{v}"),
            PropValue::Str(v) => format!("str:{v}"),
        },
        RootValue::Map(children) => format!("<Map:{}>", children.len()),
        RootValue::List(children) => format!("<List:{}>", children.len()),
        RootValue::Text(text) => format!("<Text:{} chars>", text.len()),
        RootValue::Table(children) => format!("<Table:{}>", children.len()),
    };
    format!("{}={}", entry.key, value_text)
}

pub fn normalize_list_keys(entries: &mut [RootEntry]) {
    for (idx, entry) in entries.iter_mut().enumerate() {
        entry.key = format!("[{idx}]");
    }
}

pub fn parse_list_index_key(key: &str) -> Option<usize> {
    key.strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .and_then(|v| v.parse::<usize>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bool_is_case_insensitive() {
        assert!(matches!(parse_bool("true"), Ok(true)));
        assert!(matches!(parse_bool("FALSE"), Ok(false)));
    }

    #[test]
    fn infer_value_parses_null_int_float_and_string() {
        assert!(matches!(infer_value("null"), PropValue::Null));
        assert!(matches!(infer_value("42"), PropValue::Int(42)));
        assert!(matches!(infer_value("3.5"), PropValue::Float(v) if (v - 3.5).abs() < f64::EPSILON));
        assert!(matches!(infer_value("'abc'"), PropValue::Str(ref v) if v == "abc"));
    }

    #[test]
    fn build_prop_value_returns_expected_typed_values() {
        assert!(matches!(build_prop_value("15", ValueType::Int), Ok(PropValue::Int(15))));
        assert!(matches!(build_prop_value("true", ValueType::Bool), Ok(PropValue::Bool(true))));
        assert!(build_prop_value("abc", ValueType::Int).is_err());
    }

    #[test]
    fn normalize_list_keys_reindexes_entries() {
        let mut entries = vec![
            RootEntry {
                key: "foo".to_string(),
                value: RootValue::Scalar(PropValue::Int(1)),
            },
            RootEntry {
                key: "bar".to_string(),
                value: RootValue::Scalar(PropValue::Int(2)),
            },
        ];

        normalize_list_keys(&mut entries);

        assert_eq!(entries[0].key, "[0]");
        assert_eq!(entries[1].key, "[1]");
    }

    #[test]
    fn parse_list_index_key_parses_valid_index() {
        assert_eq!(parse_list_index_key("[12]"), Some(12));
        assert_eq!(parse_list_index_key("abc"), None);
        assert_eq!(parse_list_index_key("[x]"), None);
    }
}
