use crate::format::{TapeError, TapeValue};
use crate::view::RowTapeView;
use std::collections::HashMap;

/// Logical column type stored in a [`Schema`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ColumnType {
    Bool,
    I64,
    F64,
    TimestampUs,
    Utf8,
    Bytes,
    /// Dynamic / nullable-only (inferred when a named sample row had `Null`).
    Any,
}

/// Named column entry inside a [`Schema`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    pub col_type: ColumnType,
    pub nullable: bool,
}

impl ColumnDef {
    pub fn new(name: impl Into<String>, col_type: ColumnType, nullable: bool) -> Self {
        Self {
            name: name.into(),
            col_type,
            nullable,
        }
    }
}

/// Positional schema registered in a [`SchemaDictionary`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schema {
    pub id: u32,
    pub table_name: String,
    pub columns: Vec<ColumnDef>,
    name_to_index: HashMap<String, usize>,
}

impl Schema {
    pub fn new(id: u32, table_name: impl Into<String>, columns: Vec<ColumnDef>) -> Self {
        let name_to_index = columns
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name.clone(), i))
            .collect();
        Self {
            id,
            table_name: table_name.into(),
            columns,
            name_to_index,
        }
    }

    #[inline]
    pub fn col_count(&self) -> usize {
        self.columns.len()
    }

    /// Resolve a column name to its positional index in O(1) expected time.
    #[inline]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.name_to_index.get(name).copied()
    }
}

/// Registry mapping compact `schema_id: u32` wire identifiers to full [`Schema`] metadata.
///
/// Enables Positional Mode frames to omit repeated column names while still allowing
/// name-based resolution (`schema.index_of("col")` -> `view.column(idx)`) and promotion
/// of ad-hoc Named Mode rows into registered schemas.
#[derive(Clone, Debug, Default)]
pub struct SchemaDictionary {
    schemas: HashMap<u32, Schema>,
    next_id: u32,
}

impl SchemaDictionary {
    pub fn new() -> Self {
        Self {
            schemas: HashMap::new(),
            next_id: 1,
        }
    }

    /// Register a schema with an auto-assigned `schema_id` (starting at 1).
    pub fn register(&mut self, table_name: impl Into<String>, columns: Vec<ColumnDef>) -> u32 {
        while self.next_id == 0 || self.schemas.contains_key(&self.next_id) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.schemas.insert(id, Schema::new(id, table_name, columns));
        id
    }

    /// Register a schema under a caller-chosen `schema_id`.
    pub fn insert(&mut self, schema: Schema) {
        self.schemas.insert(schema.id, schema);
    }

    #[inline]
    pub fn get(&self, schema_id: u32) -> Option<&Schema> {
        self.schemas.get(&schema_id)
    }

    /// Promote a Named Mode [`RowTapeView`] into a registered positional [`Schema`].
    pub fn register_from_named_row(
        &mut self,
        table_name: impl Into<String>,
        view: &RowTapeView<'_>,
    ) -> Result<u32, TapeError> {
        let mut cols = Vec::with_capacity(view.col_count());
        for entry in view.iter_named()? {
            let (name, val) = entry?;
            let col_type = match val {
                TapeValue::Null => ColumnType::Any,
                TapeValue::Bool(_) => ColumnType::Bool,
                TapeValue::I64(_) => ColumnType::I64,
                TapeValue::F64(_) => ColumnType::F64,
                TapeValue::TimestampUs(_) => ColumnType::TimestampUs,
                TapeValue::Utf8(_) => ColumnType::Utf8,
                TapeValue::Bytes(_) => ColumnType::Bytes,
            };
            cols.push(ColumnDef::new(name, col_type, true));
        }
        Ok(self.register(table_name, cols))
    }
}
