use crate::{ColumnType, Error, producer::valid_identity};
use std::collections::BTreeSet;

/// A table's storage semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TableKind {
    /// Each accepted observation appends a row.
    TimeSeries,
    /// Keep the latest value per key and resolved tenant in each file.
    KeyedState,
    /// Reserved declaration kind. The MVP refuses snapshot tables.
    SnapshotState,
}

/// Whether the table carries tenant paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TenantScope {
    /// No tenant column is stored.
    TenantFree,
    /// A STRUCT holds the levels in declaration order.
    TenantScoped,
}

/// Library or application component that declared a table.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Component {
    /// Component name, preserved verbatim.
    pub name: String,
    /// Optional component version, preserved verbatim.
    pub version: Option<String>,
}

impl Component {
    /// Describe a declaring component.
    #[must_use]
    pub fn new(name: impl Into<String>, version: Option<String>) -> Self {
        Self {
            name: name.into(),
            version,
        }
    }
}

/// A declared application column.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Column {
    /// SQL column name.
    pub name: String,
    /// Logical type of the value.
    pub column_type: ColumnType,
    /// Whether every write must supply a value.
    pub required: bool,
}
impl Column {
    /// Describe one column.
    #[must_use]
    pub fn new(name: impl Into<String>, column_type: ColumnType, required: bool) -> Self {
        Self {
            name: name.into(),
            column_type,
            required,
        }
    }
}

/// The definition repeated in each file containing rows of this table.
///
/// ```
/// use libtransect::TableDefinition;
/// let table = TableDefinition::time_series("ops","heartbeat",vec![]);
/// assert!(table.definition_json().contains(r#""tenant_scope":"tenant_free""#));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TableDefinition {
    /// Namespace and schema name.
    pub namespace: String,
    /// Table name inside its namespace.
    pub name: String,
    /// Append or replacement semantics.
    pub kind: TableKind,
    /// Declaring library, if supplied.
    pub component: Option<Component>,
    /// Whether the table stores tenant paths.
    pub tenant_scope: TenantScope,
    /// Ordered names of tenant path components.
    pub tenant_levels: Vec<String>,
    /// Declared application columns.
    pub columns: Vec<Column>,
    /// Declared key column names.
    pub key: Vec<String>,
}

fn valid_name(name: &str) -> bool {
    name.len() <= 63
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl TableDefinition {
    /// Describe an append-only table, initially tenant-free.
    #[must_use]
    pub fn time_series(
        namespace: impl Into<String>,
        name: impl Into<String>,
        columns: Vec<Column>,
    ) -> Self {
        Self {
            namespace: namespace.into(),
            name: name.into(),
            columns,
            kind: TableKind::TimeSeries,
            component: None,
            tenant_scope: TenantScope::TenantFree,
            tenant_levels: Vec::new(),
            key: Vec::new(),
        }
    }

    /// Describe a keyed table with its complete columns and the names forming its key.
    #[must_use]
    pub fn keyed_state(
        namespace: impl Into<String>,
        name: impl Into<String>,
        columns: Vec<Column>,
        key: Vec<String>,
    ) -> Self {
        Self {
            kind: TableKind::KeyedState,
            key,
            ..Self::time_series(namespace, name, columns)
        }
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if !valid_name(&self.namespace)
            || matches!(
                self.namespace.as_str(),
                "transect" | "temp" | "system" | "information_schema" | "pg_catalog" | "main"
            )
        {
            return Err(Error::Declaration("invalid or reserved namespace"));
        }
        if !valid_name(&self.name) {
            return Err(Error::Declaration("invalid table name"));
        }
        self.validate_fields()?;
        self.validate_key()?;
        if let Some(component) = &self.component
            && (!valid_identity(&component.name)
                || !component.version.as_deref().is_none_or(valid_identity))
        {
            return Err(Error::Declaration("invalid component"));
        }
        Ok(())
    }

    fn validate_key(&self) -> Result<(), Error> {
        match self.kind {
            TableKind::SnapshotState => {
                return Err(Error::Declaration("snapshot state is unsupported"));
            }
            TableKind::TimeSeries if self.key.is_empty() => return Ok(()),
            TableKind::TimeSeries => return Err(Error::Declaration("time series has a key")),
            TableKind::KeyedState if self.key.is_empty() => {
                return Err(Error::Declaration("empty key"));
            }
            TableKind::KeyedState => (),
        }
        let mut seen = BTreeSet::new();
        for name in &self.key {
            let valid = self.columns.iter().any(|column| {
                column.name == *name
                    && column.required
                    && !matches!(column.column_type, ColumnType::Float | ColumnType::Json)
            });
            if !valid || !seen.insert(name) {
                return Err(Error::Declaration("invalid or repeated key column"));
            }
        }
        Ok(())
    }

    fn validate_fields(&self) -> Result<(), Error> {
        if (self.tenant_scope == TenantScope::TenantFree) != self.tenant_levels.is_empty() {
            return Err(Error::Declaration("tenant scope and levels disagree"));
        }
        let mut fields = BTreeSet::new();
        for name in self
            .tenant_levels
            .iter()
            .chain(self.columns.iter().map(|c| &c.name))
        {
            if !valid_name(name) || name == "rowid" || !fields.insert(name) {
                return Err(Error::Declaration(
                    "invalid, reserved or repeated field name",
                ));
            }
        }
        Ok(())
    }

    /// Return the compact layout-version-1 definition stored in `transect.tables`.
    #[must_use]
    pub fn definition_json(&self) -> String {
        let columns: Vec<_> = self
            .columns
            .iter()
            .map(|column| {
                serde_json::json!({
                    "name": column.name,
                    "required": column.required,
                    "type": column.column_type.name(),
                })
            })
            .collect();
        let component = self
            .component
            .as_ref()
            .map(|c| serde_json::json!({"name": c.name, "version": c.version}));
        let kind = match self.kind {
            TableKind::TimeSeries => "time_series",
            TableKind::KeyedState => "keyed_state",
            TableKind::SnapshotState => "snapshot_state",
        };
        let scope = match self.tenant_scope {
            TenantScope::TenantFree => "tenant_free",
            TenantScope::TenantScoped => "tenant_scoped",
        };
        serde_json::json!({
            "kind": kind,
            "component": component,
            "tenant_levels": self.tenant_levels,
            "key": self.key,
            "columns": columns,
            "tenant_scope": scope,
        })
        .to_string()
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    #[test]
    fn names_and_definition_metadata() {
        let mut d = TableDefinition::time_series(
            "ops",
            "order",
            vec![Column::new("select", ColumnType::Text, true)],
        );
        assert!(d.validate().is_ok());
        let text = d.definition_json();
        assert!(!text.contains(' '));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            serde_json::json!({
                "component": null,
                "columns": [{"name": "select", "type": "text", "required": true}],
                "tenant_scope": "tenant_free",
                "tenant_levels": [],
                "key": [],
                "kind": "time_series",
            })
        );
        for n in [
            "transect",
            "main",
            "system",
            "temp",
            "information_schema",
            "pg_catalog",
            "A",
            "a/",
            "_a",
            "é",
            "",
            &"a".repeat(64),
        ] {
            d.namespace = n.into();
            assert!(d.validate().is_err());
        }
        d.namespace = "z".repeat(63);
        assert!(d.validate().is_ok());
        d.columns[0].name = "rowid".into();
        assert!(d.validate().is_err());
    }
}
