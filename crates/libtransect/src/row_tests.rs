use super::*;
use crate::{Column, ColumnType, Json, JsonText};

const ANY_SIZE: usize = 1000;

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn row<const N: usize>(values: [(&str, Value); N]) -> RowValues {
    values.map(|(name, value)| (name.to_owned(), value)).into()
}

fn tenant<const N: usize>(levels: [(&str, TenantValue); N]) -> Tenant {
    Tenant::Levels(levels.map(|(name, value)| (name.to_owned(), value)).into())
}

fn level(value: &str) -> TenantValue {
    TenantValue::Text(value.to_owned())
}

fn series(columns: Vec<Column>) -> TableDefinition {
    TableDefinition::time_series("ops", "events", columns)
        .checked()
        .unwrap()
}

fn scoped() -> TableDefinition {
    let mut table = series(vec![]);
    table.tenant_levels = Some(vec!["org".to_owned(), "account".to_owned()]);
    table
}

fn keyed() -> TableDefinition {
    TableDefinition::keyed_state(
        "ops",
        "state",
        vec![Column::new("k", ColumnType::Integer, true)],
        vec![Column::new("v", ColumnType::Text, false)],
    )
    .checked()
    .unwrap()
}

fn write(table: &TableDefinition, values: RowValues) -> Result<Prepared, WriteOutcome> {
    prepare(table, WriteValues::Row(values), None, None, ANY_SIZE)
}

#[test]
fn values_are_kept_in_the_definitions_order() {
    let table = series(vec![
        Column::new("b", ColumnType::Integer, true),
        Column::new("c", ColumnType::Text, false),
        Column::new("a", ColumnType::Text, true),
    ]);
    let prepared = write(&table, row([("b", Value::Integer(1)), ("a", text("x"))])).unwrap();
    assert_eq!(
        prepared.values,
        [Some(text("x")), Some(Value::Integer(1)), None]
    );
    assert_eq!(prepared.size, 9);
}

#[test]
fn a_row_with_a_column_missing_unknown_or_of_another_type_is_invalid() {
    let table = series(vec![Column::new("v", ColumnType::Float, true)]);
    assert!(write(&table, row([("v", Value::Float(1.0))])).is_ok());
    for values in [
        row([]),
        row([("other", Value::Float(1.0))]),
        row([("v", Value::Float(1.0)), ("other", text("x"))]),
        row([("v", Value::Integer(1))]),
        row([("v", Value::Float(f64::NAN))]),
    ] {
        assert_eq!(write(&table, values), Err(WriteOutcome::RejectedInvalid));
    }
}

#[test]
fn a_json_null_is_an_absent_value() {
    let null = || Value::Json(JsonText::new(&Json::Null).unwrap());
    let table = |required, column| series(vec![Column::new("v", column, required)]);
    let optional = write(&table(false, ColumnType::Json), row([("v", null())]));
    let optional = optional.unwrap();
    assert_eq!((optional.values, optional.size), (vec![None], 0));
    for table in [
        table(true, ColumnType::Json),
        table(false, ColumnType::Text),
    ] {
        let refused = write(&table, row([("v", null())]));
        assert_eq!(refused, Err(WriteOutcome::RejectedInvalid));
    }
}

#[test]
fn a_keyed_write_has_its_key_and_its_values_apart() {
    let table = keyed();
    let key = || row([("k", Value::Integer(7))]);
    let values = || row([("v", text("x"))]);
    let both = || row([("k", Value::Integer(7)), ("v", text("x"))]);
    let write = |values| prepare(&table, values, None, None, ANY_SIZE);
    let keyed = |key, values| write(WriteValues::Keyed { key, values });

    let whole = keyed(key(), values()).unwrap();
    assert_eq!(whole.values, [Some(Value::Integer(7)), Some(text("x"))]);
    assert!(keyed(key(), row([])).is_ok());
    for refused in [
        keyed(row([]), values()),
        keyed(both(), row([])),
        keyed(row([]), both()),
        keyed(key(), key()),
        write(WriteValues::Row(both())),
        write(WriteValues::Invalid),
        prepare(
            &series(vec![]),
            WriteValues::Keyed {
                key: row([]),
                values: row([]),
            },
            None,
            None,
            ANY_SIZE,
        ),
    ] {
        assert_eq!(refused, Err(WriteOutcome::RejectedInvalid));
    }
}

#[test]
fn a_whole_tenant_is_stored_in_the_declared_order() {
    let given = tenant([
        ("account", level("b")),
        ("org", level(" a ")),
        ("x", level("y")),
    ]);
    let row = WriteValues::Row(row([]));
    let prepared = prepare(&scoped(), row, Some(&given), None, ANY_SIZE).unwrap();
    assert_eq!(prepared.attribution, Attribution::Attributed);
    assert_eq!(
        prepared.tenant,
        [Some(" a ".to_owned()), Some("b".to_owned())]
    );
    assert_eq!(prepared.size, 4);
    // The handle's own extra level is ignored.
    assert!(!prepared.tenant_dropped);
}

#[test]
fn a_tenant_with_a_level_missing_stores_none() {
    let table = scoped();
    for given in [
        None,
        Some(tenant([])),
        Some(tenant([("org", level("a"))])),
        Some(tenant([("org", level("a")), ("account", level(""))])),
        Some(tenant([
            ("org", level("a")),
            ("account", TenantValue::Missing),
        ])),
    ] {
        let row = WriteValues::Row(row([]));
        let prepared = prepare(&table, row, given.as_ref(), None, ANY_SIZE).unwrap();
        assert_eq!(prepared.attribution, Attribution::Unattributed);
        assert_eq!((prepared.tenant, prepared.size), (vec![None, None], 0));
    }
}

#[test]
fn a_tenant_the_table_would_use_must_be_text() {
    for given in [
        Tenant::Invalid,
        tenant([("org", TenantValue::Invalid), ("account", level("b"))]),
        tenant([("account", TenantValue::Invalid)]),
    ] {
        let write = |table: &TableDefinition| {
            prepare(table, WriteValues::Row(row([])), Some(&given), None, 0)
        };
        assert_eq!(write(&scoped()), Err(WriteOutcome::RejectedInvalid));
        let free = write(&series(vec![])).unwrap();
        assert_eq!(free.attribution, Attribution::Untenanted);
        assert!(free.tenant.is_empty() && !free.tenant_dropped);
    }
}

#[test]
fn a_tenant_on_the_write_replaces_the_handles_whole() {
    let bound = tenant([("org", level("a")), ("account", level("b"))]);
    let named = tenant([("org", level("c"))]);
    let row = WriteValues::Row(row([]));
    let prepared = prepare(&scoped(), row, Some(&bound), Some(&named), ANY_SIZE).unwrap();
    assert_eq!(prepared.attribution, Attribution::Unattributed);
}

#[test]
fn only_a_level_with_a_value_named_on_the_write_is_dropped() {
    for (named, scoped_drops, free_drops) in [
        (tenant([]), false, false),
        (tenant([("x", level(""))]), false, false),
        (tenant([("x", TenantValue::Missing)]), false, false),
        (tenant([("org", level("a"))]), false, true),
        (tenant([("x", level("y"))]), true, true),
        // What a host gives for a key that is not text.
        (tenant([("", TenantValue::Invalid)]), true, true),
        (tenant([("x", TenantValue::Invalid)]), true, true),
    ] {
        for (table, expected) in [(scoped(), scoped_drops), (series(vec![]), free_drops)] {
            let row = WriteValues::Row(row([]));
            let prepared = prepare(&table, row, None, Some(&named), ANY_SIZE).unwrap();
            assert_eq!(prepared.tenant_dropped, expected, "{named:?}");
        }
    }
    let free = series(vec![]);
    let row = WriteValues::Row(row([]));
    let prepared = prepare(&free, row, None, Some(&Tenant::Invalid), ANY_SIZE);
    assert!(prepared.unwrap().tenant_dropped);
}

#[test]
fn a_row_of_exactly_the_limit_fits_and_an_invalid_one_is_not_measured() {
    let mut table = scoped();
    table.columns = vec![Column::new("v", ColumnType::Text, true)];
    let bound = tenant([("org", level("é")), ("account", level("b"))]);
    let write = |value| {
        let row = WriteValues::Row(row([("v", value)]));
        prepare(&table, row, Some(&bound), None, 10)
    };
    assert_eq!(write(text("1234567")).unwrap().size, 10);
    assert_eq!(write(text("12345678")), Err(WriteOutcome::RejectedOversize));
    let bytes = Value::Bytes(vec![0; 100]);
    assert_eq!(write(bytes), Err(WriteOutcome::RejectedInvalid));
}

#[test]
fn a_json_value_not_read_to_its_end_is_oversize_unless_the_row_is_invalid() {
    let table = series(vec![
        Column::new("doc", ColumnType::Json, true),
        Column::new("n", ColumnType::Integer, false),
    ]);
    let doc = || ("doc", Value::Json(JsonText::longer_than(ANY_SIZE)));
    let refused = |values| write(&table, values).unwrap_err();
    assert_eq!(refused(row([doc()])), WriteOutcome::RejectedOversize);
    let beside = row([doc(), ("n", text("x"))]);
    assert_eq!(refused(beside), WriteOutcome::RejectedInvalid);
}

#[test]
fn an_attribution_has_the_name_the_file_holds() {
    let all = [
        Attribution::Attributed,
        Attribution::Unattributed,
        Attribution::Untenanted,
    ];
    assert_eq!(
        all.map(Attribution::name),
        ["attributed", "unattributed", "untenanted"]
    );
}
