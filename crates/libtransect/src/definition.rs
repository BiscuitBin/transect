use crate::{ColumnType, Error, Json, producer::is_identity};
use serde::Deserialize;
use std::collections::BTreeSet;

/// Names of schemas the store or its engine keeps for itself.
const RESERVED_NAMESPACES: [&str; 6] = [
    "information_schema",
    "main",
    "pg_catalog",
    "system",
    "temp",
    "transect",
];

/// What a write to a table does.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TableKind {
    /// Every accepted write adds a row.
    TimeSeries,
    /// A write replaces the value held for its key, within its tenant.
    KeyedState,
    /// Not supported yet: declaring one is refused.
    SnapshotState,
}

/// The library or component that declares a table.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct Component {
    /// Its name, kept exactly as given.
    pub name: String,
    /// Its version, kept exactly as given.
    pub version: Option<String>,
}

impl Component {
    /// Names a component and, where it has one, its version.
    #[must_use]
    pub const fn new(name: String, version: Option<String>) -> Self {
        Self { name, version }
    }
}

/// A column of a table.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct Column {
    /// Its name.
    pub name: String,
    /// The type of its values.
    #[serde(rename = "type")]
    pub column_type: ColumnType,
    /// Whether every row must have a value for it.
    pub required: bool,
}

impl Column {
    /// Describes one column.
    #[must_use]
    pub fn new(name: impl Into<String>, column_type: ColumnType, required: bool) -> Self {
        Self {
            name: name.into(),
            column_type,
            required,
        }
    }
}

/// What a table is declared as.
///
/// ```
/// use libtransect::{Column, ColumnType, Component, TableDefinition};
/// let mut table = TableDefinition::time_series(
///     "web",
///     "request_log",
///     vec![Column::new("path", ColumnType::Text, true)],
/// );
/// table.tenant_levels = Some(vec!["org".to_owned()]);
/// table.component = Some(Component::new("web-lib".to_owned(), None));
/// assert_eq!(table.kind, libtransect::TableKind::TimeSeries);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TableDefinition {
    /// The namespace, which is the schema in a database file.
    pub namespace: String,
    /// The name within the namespace.
    pub name: String,
    /// What a write does.
    pub kind: TableKind,
    /// The component that declares the table, if it says so.
    pub component: Option<Component>,
    /// The names of the tenant's levels, in order; `None` for a tenant-free table.
    pub tenant_levels: Option<Vec<String>>,
    /// The columns, those of the key included. A declared table has them by name.
    pub columns: Vec<Column>,
    /// The names of the key's columns, by name; empty for a time series table.
    pub key: Vec<String>,
}

/// What is read from the JSON text of a definition. The table's own name is not in it.
#[derive(Deserialize)]
struct DefinitionText {
    columns: Vec<Column>,
    component: Option<Component>,
    key: Vec<String>,
    kind: TableKind,
    tenant_levels: Vec<String>,
}

impl TableDefinition {
    /// Describes a time series table: tenant-free, and declared by no component, until
    /// the fields say otherwise.
    #[must_use]
    pub fn time_series(
        namespace: impl Into<String>,
        name: impl Into<String>,
        columns: Vec<Column>,
    ) -> Self {
        Self {
            namespace: namespace.into(),
            name: name.into(),
            kind: TableKind::TimeSeries,
            component: None,
            tenant_levels: None,
            columns,
            key: Vec::new(),
        }
    }

    /// Describes a keyed state table from the columns of its key and the others.
    #[must_use]
    pub fn keyed_state(
        namespace: impl Into<String>,
        name: impl Into<String>,
        key: Vec<Column>,
        values: Vec<Column>,
    ) -> Self {
        let names = key.iter().map(|column| column.name.clone()).collect();
        let columns = key.into_iter().chain(values).collect();
        Self {
            kind: TableKind::KeyedState,
            key: names,
            ..Self::time_series(namespace, name, columns)
        }
    }

    /// Checks the definition and puts its columns and its key in order, so that two that
    /// mean the same are equal and have the same text.
    ///
    /// # Errors
    ///
    /// [`Error::Declaration`] says what is wrong with it.
    pub(crate) fn checked(mut self) -> Result<Self, Error> {
        self.check_names()?;
        self.check_fields()?;
        self.check_key()?;
        self.columns.sort_by(|a, b| a.name.cmp(&b.name));
        self.key.sort();
        Ok(self)
    }

    fn check_names(&self) -> Result<(), Error> {
        let namespace = self.namespace.as_str();
        require(
            is_name(namespace) && !RESERVED_NAMESPACES.contains(&namespace),
            "its namespace is invalid or reserved",
        )?;
        require(is_name(&self.name), "its name is invalid")?;
        let component_fits = self.component.as_ref().is_none_or(|component| {
            is_identity(&component.name) && component.version.as_deref().is_none_or(is_identity)
        });
        require(component_fits, "its component is malformed")
    }

    fn check_fields(&self) -> Result<(), Error> {
        let tenanted = self.tenant_levels.as_ref();
        require(
            tenanted.is_none_or(|levels| !levels.is_empty()),
            "its tenant has no levels",
        )?;
        let columns = self.columns.iter().map(|column| &column.name);
        let mut seen = BTreeSet::new();
        for name in self.levels().iter().chain(columns) {
            require(
                is_name(name) && name != "rowid",
                "the name of a column or a tenant level is invalid or reserved",
            )?;
            require(
                seen.insert(name),
                "the name of a column or a tenant level is repeated",
            )?;
        }
        Ok(())
    }

    fn check_key(&self) -> Result<(), Error> {
        let keyed = match self.kind {
            TableKind::TimeSeries => false,
            TableKind::KeyedState => true,
            TableKind::SnapshotState => {
                return Err(Error::Declaration("snapshot state is not supported"));
            }
        };
        require(
            keyed != self.key.is_empty(),
            "a keyed state table needs a key, and only it has one",
        )?;
        let mut seen = BTreeSet::new();
        for name in &self.key {
            let fits = self.columns.iter().any(|column| {
                column.name == *name
                    && column.required
                    && !matches!(column.column_type, ColumnType::Float | ColumnType::Json)
            });
            require(
                fits && seen.insert(name),
                "a key column is optional, a float, json, unknown or repeated",
            )?;
        }
        Ok(())
    }

    /// The names of the tenant's levels in order; none for a tenant-free table.
    pub(crate) fn levels(&self) -> &[String] {
        self.tenant_levels.as_deref().unwrap_or_default()
    }

    /// The JSON text a database file holds for this table, and a sender declares it with.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the store and the sender will write it")
    )]
    pub(crate) fn to_json_text(&self) -> String {
        let columns = self.columns.iter().map(|column| {
            object([
                ("name", text(&column.name)),
                ("required", Json::Boolean(column.required)),
                ("type", text(column.column_type.name())),
            ])
        });
        let component = self.component.as_ref().map_or(Json::Null, |component| {
            let version = component.version.as_deref().map_or(Json::Null, text);
            object([("name", text(&component.name)), ("version", version)])
        });
        let scope = match self.tenant_levels {
            None => "tenant_free",
            Some(_) => "tenant_scoped",
        };
        let kind = match self.kind {
            TableKind::TimeSeries => "time_series",
            TableKind::KeyedState => "keyed_state",
            TableKind::SnapshotState => "snapshot_state",
        };
        object([
            ("columns", Json::Array(columns.collect())),
            ("component", component),
            ("key", names(&self.key)),
            ("kind", text(kind)),
            ("tenant_levels", names(self.levels())),
            ("tenant_scope", text(scope)),
        ])
        .to_string()
    }

    /// Reads the text [`Self::to_json_text`] writes, and no other. It comes from another
    /// process, so it is checked as a declaration is.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the writer will read a sender's with it")
    )]
    pub(crate) fn from_json_text(
        namespace: String,
        name: String,
        text: &str,
    ) -> Result<Self, Error> {
        const OTHER_TEXT: &str = "its text is not one that a definition is written as";
        let read: DefinitionText =
            serde_json::from_str(text).map_err(|_| Error::Declaration(OTHER_TEXT))?;
        let levels = Some(read.tenant_levels);
        let definition = Self {
            namespace,
            name,
            kind: read.kind,
            component: read.component,
            tenant_levels: levels.filter(|levels| !levels.is_empty()),
            columns: read.columns,
            key: read.key,
        }
        .checked()?;
        // This alone refuses a key that is missing, unknown or out of place, too.
        require(definition.to_json_text() == text, OTHER_TEXT)?;
        Ok(definition)
    }
}

const fn require(holds: bool, otherwise: &'static str) -> Result<(), Error> {
    if holds {
        Ok(())
    } else {
        Err(Error::Declaration(otherwise))
    }
}

/// Whether a text matches `[a-z][a-z0-9_]*` in 1 to 63 characters.
fn is_name(name: &str) -> bool {
    name.len() <= 63
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

fn text(value: &str) -> Json {
    Json::Text(value.to_owned())
}

fn names(values: &[String]) -> Json {
    Json::Array(values.iter().map(|value| text(value)).collect())
}

fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
    Json::Object(members.map(|(key, value)| (key.to_owned(), value)).into())
}

#[cfg(test)]
#[path = "definition_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
