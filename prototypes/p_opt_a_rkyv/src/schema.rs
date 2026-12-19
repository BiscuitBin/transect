//! Lightweight O(1) schema registry and zero-allocation positional field
//! iterator for additive schema evolution into DuckDB's `Appender`.

use crate::wire::{ArchivedWireValue, BorrowedField};
use std::fmt;

/// SQL definition of a single DuckDB table column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    pub sql_type: String,
}

impl ColumnDef {
    pub fn new(name: impl Into<String>, sql_type: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sql_type: sql_type.into(),
        }
    }
}

/// Ordered column specification for a given `schema_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaDef {
    pub schema_id: u32,
    pub columns: Vec<ColumnDef>,
}

/// Compiled O(1) mapping from DuckDB table column index -> message field index.
///
/// `col_to_field.len()` always equals the current column count of the target
/// DuckDB table. An entry of `None` pads that table column with `ValueRef::Null`.
#[derive(Debug, Clone)]
pub struct SchemaPlan {
    schema_id: u32,
    expected_field_count: usize,
    col_to_field: Vec<Option<usize>>,
}

impl SchemaPlan {
    #[inline]
    pub fn schema_id(&self) -> u32 {
        self.schema_id
    }

    #[inline]
    pub fn expected_field_count(&self) -> usize {
        self.expected_field_count
    }

    #[inline]
    pub fn table_column_count(&self) -> usize {
        self.col_to_field.len()
    }

    #[inline]
    pub fn col_to_field(&self) -> &[Option<usize>] {
        &self.col_to_field
    }

    /// Build a zero-allocation, `ExactSizeIterator` view over the archived
    /// message values aligned to the current DuckDB table columns.
    #[inline]
    pub fn row_iter<'a>(
        &'a self,
        values: &'a [ArchivedWireValue],
    ) -> Result<RowFieldIter<'a>, SchemaError> {
        if values.len() != self.expected_field_count {
            return Err(SchemaError::FieldCountMismatch {
                schema_id: self.schema_id,
                expected: self.expected_field_count,
                actual: values.len(),
            });
        }
        Ok(RowFieldIter {
            col_to_field: &self.col_to_field,
            values,
            cursor: 0,
        })
    }
}

/// Zero-allocation positional iterator yielding [`BorrowedField`] values in
/// DuckDB table column order, padding `NULL` for evolved columns absent from
/// older schemas.
#[derive(Clone, Debug)]
pub struct RowFieldIter<'a> {
    col_to_field: &'a [Option<usize>],
    values: &'a [ArchivedWireValue],
    cursor: usize,
}

impl<'a> Iterator for RowFieldIter<'a> {
    type Item = BorrowedField<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let field_slot = *self.col_to_field.get(self.cursor)?;
        self.cursor += 1;
        Some(match field_slot {
            Some(field_idx) => BorrowedField::Value(&self.values[field_idx]),
            None => BorrowedField::Null,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.col_to_field.len().saturating_sub(self.cursor);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for RowFieldIter<'_> {}

/// Errors produced by [`SchemaRegistry`] lookups or schema evolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaError {
    UnknownSchema(u32),
    FieldCountMismatch {
        schema_id: u32,
        expected: usize,
        actual: usize,
    },
    IncompatibleColumnType {
        schema_id: u32,
        column_name: String,
        existing_type: String,
        new_type: String,
    },
    DuplicateColumnName {
        schema_id: u32,
        column_name: String,
    },
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSchema(id) => write!(f, "unknown schema_id {id}"),
            Self::FieldCountMismatch {
                schema_id,
                expected,
                actual,
            } => write!(
                f,
                "schema_id {schema_id} expects {expected} values, got {actual}"
            ),
            Self::IncompatibleColumnType {
                schema_id,
                column_name,
                existing_type,
                new_type,
            } => write!(
                f,
                "schema_id {schema_id} column `{column_name}` type mismatch: table has {existing_type}, schema has {new_type}"
            ),
            Self::DuplicateColumnName {
                schema_id,
                column_name,
            } => write!(
                f,
                "schema_id {schema_id} defines duplicate column `{column_name}`"
            ),
        }
    }
}

impl std::error::Error for SchemaError {}

/// Maps `schema_id` -> [`SchemaPlan`] in O(1) via direct dense-index slice
/// lookup, and computes additive `ALTER TABLE ADD COLUMN` deltas when a new
/// pre-registered schema arrives in-flight.
#[derive(Debug, Clone)]
pub struct SchemaRegistry {
    table_columns: Vec<ColumnDef>,
    active_plans: Vec<Option<SchemaPlan>>,
    known_schemas: Vec<Option<SchemaDef>>,
}

impl SchemaRegistry {
    /// Initialize a registry whose DuckDB table starts with `initial_schema`.
    pub fn new(initial_schema: SchemaDef) -> Result<Self, SchemaError> {
        let mut registry = Self {
            table_columns: Vec::new(),
            active_plans: Vec::new(),
            known_schemas: Vec::new(),
        };
        let initial_id = initial_schema.schema_id;
        registry.register_known_schema(initial_schema);
        let _ = registry.activate_schema(initial_id)?;
        Ok(registry)
    }

    /// Pre-register a schema definition that producers may emit later.
    /// Does not alter the current table until a message with that `schema_id`
    /// actually arrives and [`Self::activate_schema`] is called.
    pub fn register_known_schema(&mut self, def: SchemaDef) {
        let idx = def.schema_id as usize;
        if self.known_schemas.len() <= idx {
            self.known_schemas.resize(idx + 1, None);
        }
        self.known_schemas[idx] = Some(def);
    }

    /// Current table columns in DuckDB positional order.
    #[inline]
    pub fn table_columns(&self) -> &[ColumnDef] {
        &self.table_columns
    }

    /// O(1) lookup of an already-active [`SchemaPlan`].
    #[inline]
    pub fn plan_for(&self, schema_id: u32) -> Option<&SchemaPlan> {
        self.active_plans
            .get(schema_id as usize)
            .and_then(|slot| slot.as_ref())
    }

    /// Activate a pre-registered `schema_id`, appending any new additive columns
    /// to the table schema and extending every previously active [`SchemaPlan`]
    /// with `None` padding for the newly added columns.
    ///
    /// Returns the list of newly added columns that must be applied via
    /// `ALTER TABLE <table> ADD COLUMN ...`.
    pub fn activate_schema(&mut self, schema_id: u32) -> Result<Vec<ColumnDef>, SchemaError> {
        if self.plan_for(schema_id).is_some() {
            return Ok(Vec::new());
        }

        let def = self
            .known_schemas
            .get(schema_id as usize)
            .and_then(|slot| slot.as_ref())
            .cloned()
            .ok_or(SchemaError::UnknownSchema(schema_id))?;

        let mut added_columns: Vec<ColumnDef> = Vec::new();
        let mut field_table_positions: Vec<usize> = Vec::with_capacity(def.columns.len());

        // Check for duplicate names within the incoming schema and resolve each
        // field to an existing or newly appended table column position.
        for (i, col) in def.columns.iter().enumerate() {
            if def.columns[..i].iter().any(|prev| prev.name == col.name) {
                return Err(SchemaError::DuplicateColumnName {
                    schema_id,
                    column_name: col.name.clone(),
                });
            }
            let pos = self.resolve_column_position(schema_id, col, &mut added_columns)?;
            field_table_positions.push(pos);
        }

        // Commit the additive table columns and pad all existing active plans.
        if !added_columns.is_empty() {
            let added_count = added_columns.len();
            self.table_columns.extend(added_columns.iter().cloned());
            for plan in self.active_plans.iter_mut().flatten() {
                plan.col_to_field
                    .extend(std::iter::repeat_n(None, added_count));
            }
        }

        // Build the new O(1) table-column -> field-index mapping for `schema_id`.
        let mut col_to_field = vec![None; self.table_columns.len()];
        for (field_idx, &table_pos) in field_table_positions.iter().enumerate() {
            col_to_field[table_pos] = Some(field_idx);
        }

        let plan = SchemaPlan {
            schema_id,
            expected_field_count: def.columns.len(),
            col_to_field,
        };

        let idx = schema_id as usize;
        if self.active_plans.len() <= idx {
            self.active_plans.resize(idx + 1, None);
        }
        self.active_plans[idx] = Some(plan);

        Ok(added_columns)
    }

    /// Generate the `CREATE TABLE` DDL for the registry's current columns.
    pub fn create_table_sql(&self, table_name: &str) -> String {
        let cols = self
            .table_columns
            .iter()
            .map(|c| format!("{} {}", c.name, c.sql_type))
            .collect::<Vec<_>>()
            .join(", ");
        format!("CREATE TABLE {table_name} ({cols})")
    }

    fn resolve_column_position(
        &self,
        schema_id: u32,
        col: &ColumnDef,
        added_columns: &mut Vec<ColumnDef>,
    ) -> Result<usize, SchemaError> {
        let existing = self
            .table_columns
            .iter()
            .enumerate()
            .find(|(_, c)| c.name == col.name);

        let Some((existing_pos, existing_col)) = existing else {
            let new_pos = self.table_columns.len() + added_columns.len();
            added_columns.push(col.clone());
            return Ok(new_pos);
        };

        if existing_col.sql_type != col.sql_type {
            return Err(SchemaError::IncompatibleColumnType {
                schema_id,
                column_name: col.name.clone(),
                existing_type: existing_col.sql_type.clone(),
                new_type: col.sql_type.clone(),
            });
        }
        Ok(existing_pos)
    }
}
