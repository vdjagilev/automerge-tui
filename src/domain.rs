#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Scalar,
    Text,
    Map,
    List,
}

impl EntryKind {
    pub const ALL: [EntryKind; 4] = [
        EntryKind::Scalar,
        EntryKind::Text,
        EntryKind::Map,
        EntryKind::List,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::Scalar => "scalar",
            EntryKind::Text => "text",
            EntryKind::Map => "map",
            EntryKind::List => "list",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Auto,
    Str,
    Int,
    Uint,
    F64,
    Bool,
    Null,
    Timestamp,
    Counter,
}

impl ValueType {
    pub const ALL: [ValueType; 9] = [
        ValueType::Auto,
        ValueType::Str,
        ValueType::Int,
        ValueType::Uint,
        ValueType::F64,
        ValueType::Bool,
        ValueType::Null,
        ValueType::Timestamp,
        ValueType::Counter,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ValueType::Auto => "auto",
            ValueType::Str => "str",
            ValueType::Int => "int",
            ValueType::Uint => "uint",
            ValueType::F64 => "f64",
            ValueType::Bool => "bool",
            ValueType::Null => "null",
            ValueType::Timestamp => "timestamp",
            ValueType::Counter => "counter",
        }
    }
}

#[derive(Clone)]
pub enum PropValue {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    Timestamp(i64),
    Counter(i64),
    Str(String),
}

#[derive(Clone)]
pub enum RootValue {
    Scalar(PropValue),
    Map(Vec<RootEntry>),
    List(Vec<RootEntry>),
    Text(String),
    Table(Vec<RootEntry>),
}

#[derive(Clone)]
pub struct RootEntry {
    pub key: String,
    pub value: RootValue,
}
