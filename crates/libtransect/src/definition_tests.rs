use super::*;

fn column(name: &str) -> Column {
    Column::new(name, ColumnType::Text, true)
}

fn series() -> TableDefinition {
    TableDefinition::time_series("ops", "events", vec![column("v")])
}

fn keyed(key: Vec<Column>) -> TableDefinition {
    TableDefinition::keyed_state("ops", "state", key, vec![column("v")])
}

fn refusal(definition: TableDefinition) -> &'static str {
    match definition.checked() {
        Err(Error::Declaration(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

fn levels(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn names_follow_one_rule() {
    let longest = "a".repeat(63);
    for name in ["a", "a_1", "order", "select", longest.as_str()] {
        let mut definition = series();
        definition.namespace = name.to_owned();
        definition.name = name.to_owned();
        definition.columns = vec![column(name)];
        assert!(definition.checked().is_ok(), "{name}");
    }
    let too_long = "a".repeat(64);
    for name in ["", "A", "_a", "1a", "a-b", "é", "a b", too_long.as_str()] {
        let mut definition = series();
        definition.namespace = name.to_owned();
        assert_eq!(refusal(definition), "its namespace is invalid or reserved");
        let mut definition = series();
        definition.name = name.to_owned();
        assert_eq!(refusal(definition), "its name is invalid");
        let mut definition = series();
        definition.columns = vec![column(name)];
        assert!(refusal(definition).ends_with("invalid or reserved"));
        let mut definition = series();
        definition.tenant_levels = Some(levels(&[name]));
        assert!(refusal(definition).ends_with("invalid or reserved"));
    }
}

#[test]
fn reserved_names_are_refused_where_they_are_reserved() {
    for name in RESERVED_NAMESPACES {
        let mut definition = series();
        definition.namespace = name.to_owned();
        assert_eq!(refusal(definition), "its namespace is invalid or reserved");
        let mut definition = series();
        definition.name = name.to_owned();
        assert!(definition.checked().is_ok());
    }
    let mut definition = series();
    definition.columns = vec![column("rowid")];
    assert!(refusal(definition).ends_with("invalid or reserved"));
}

#[test]
fn columns_and_levels_share_one_set_of_names() {
    let mut definition = series();
    definition.columns = vec![column("v"), column("v")];
    assert!(refusal(definition).ends_with("repeated"));
    for repeated in [&["v"][..], &["org", "org"]] {
        let mut definition = series();
        definition.tenant_levels = Some(levels(repeated));
        assert!(refusal(definition).ends_with("repeated"));
    }
    let mut definition = series();
    definition.tenant_levels = Some(levels(&[]));
    assert_eq!(refusal(definition), "its tenant has no levels");
}

#[test]
fn a_key_is_what_a_keyed_state_table_has() {
    let reason = "a keyed state table needs a key, and only it has one";
    assert_eq!(refusal(keyed(vec![])), reason);
    let mut definition = series();
    definition.key = vec!["v".to_owned()];
    assert_eq!(refusal(definition), reason);

    for key in [
        Column::new("k", ColumnType::Text, false),
        Column::new("k", ColumnType::Float, true),
        Column::new("k", ColumnType::Json, true),
    ] {
        assert!(refusal(keyed(vec![key])).starts_with("a key column is"));
    }
    for names in [["k", "k"], ["k", "other"]] {
        let mut definition = keyed(vec![column("k")]);
        definition.key = names.map(str::to_owned).into();
        assert!(refusal(definition).starts_with("a key column is"));
    }
    assert!(refusal(keyed(vec![column("v")])).ends_with("repeated"));
}

#[test]
fn snapshot_state_is_refused() {
    let mut definition = series();
    definition.kind = TableKind::SnapshotState;
    assert_eq!(refusal(definition), "snapshot state is not supported");
}

#[test]
fn a_malformed_component_is_refused() {
    let long = "é".repeat(128);
    for bad in ["", "a\n", "a\u{7f}", long.as_str()] {
        for component in [
            Component::new(bad.to_owned(), None),
            Component::new("lib".to_owned(), Some(bad.to_owned())),
        ] {
            let mut definition = series();
            definition.component = Some(component);
            assert_eq!(refusal(definition), "its component is malformed");
        }
    }
}

#[test]
fn a_definition_is_written_with_its_six_keys_in_order() {
    let text = series().checked().unwrap().to_json_text();
    assert_eq!(
        text,
        concat!(
            r#"{"columns":[{"name":"v","required":true,"type":"text"}],"component":null,"key":[],"#,
            r#""kind":"time_series","tenant_levels":[],"tenant_scope":"tenant_free"}"#
        )
    );
    let mut definition = keyed(vec![column("z"), column("k")]);
    definition.component = Some(Component::new(
        "ac\"me é".to_owned(),
        Some("2.3".to_owned()),
    ));
    definition.tenant_levels = Some(levels(&["project", "org"]));
    assert_eq!(
        definition.checked().unwrap().to_json_text(),
        concat!(
            r#"{"columns":[{"name":"k","required":true,"type":"text"},"#,
            r#"{"name":"v","required":true,"type":"text"},{"name":"z","required":true,"type":"text"}],"#,
            r#""component":{"name":"ac\"me é","version":"2.3"},"key":["k","z"],"#,
            r#""kind":"keyed_state","tenant_levels":["project","org"],"tenant_scope":"tenant_scoped"}"#
        )
    );
}

/// A random definition the declaring path accepts, from every choice it has.
fn any_definition(random: &mut fastrand::Rng) -> TableDefinition {
    let types = [
        ColumnType::Boolean,
        ColumnType::Integer,
        ColumnType::Text,
        ColumnType::Bytes,
        ColumnType::Timestamp,
        ColumnType::Float,
        ColumnType::Json,
    ];
    let mut some = |prefix: &str, least: usize, types: &[ColumnType], required: Option<bool>| {
        let mut columns: Vec<_> = (least..random.usize(least..5) + least)
            .map(|n| {
                let required = required.unwrap_or_else(|| random.bool());
                Column::new(
                    format!("{prefix}{n}"),
                    types[random.usize(..types.len())],
                    required,
                )
            })
            .collect();
        random.shuffle(&mut columns);
        columns
    };
    let key = some("k", 1, &types[..5], Some(true));
    let values = some("v", 0, &types, None);
    let tenant = some("t", 0, &types, None);
    let mut definition = if key.is_empty() || random.bool() {
        TableDefinition::time_series("ops", "events", values)
    } else {
        TableDefinition::keyed_state("ops", "events", key, values)
    };
    definition.tenant_levels =
        (!tenant.is_empty()).then(|| tenant.into_iter().map(|level| level.name).collect());
    let names = ["lib", "\"quoted\\", "é😀", " spaced "];
    let mut name = || names[random.usize(..names.len())].to_owned();
    let component = Component::new(name(), Some(name()));
    definition.component = match random.u8(..3) {
        0 => None,
        1 => Some(component),
        _ => Some(Component::new(component.name, None)),
    };
    definition.checked().unwrap()
}

#[test]
fn a_definition_survives_its_text_and_the_text_survives_the_definition() {
    let mut random = fastrand::Rng::with_seed(45);
    for _ in 0..500 {
        let declared = any_definition(&mut random);
        let text = declared.to_json_text();
        let read =
            TableDefinition::from_json_text("ops".to_owned(), "events".to_owned(), &text).unwrap();
        assert_eq!(read, declared);
        assert_eq!(read.to_json_text(), text);
    }
}

#[test]
fn a_text_that_is_no_valid_definition_is_refused() {
    let good = keyed(vec![column("k")]).checked().unwrap().to_json_text();
    let read = |text: &str| {
        TableDefinition::from_json_text("ops".to_owned(), "state".to_owned(), text).is_ok()
    };
    let mut named = keyed(vec![column("k")]);
    named.component = Some(Component::new("lib".to_owned(), None));
    let named = named.checked().unwrap().to_json_text();
    assert!(read(&good) && read(&named));
    // One definition has one text, though these say the same.
    for (from, to) in [
        (r#","version":null"#, ""),
        ("lib", r"l\u0069b"),
        (":", ": "),
        (
            r#""name":"k","required":true"#,
            r#""required":true,"name":"k""#,
        ),
        // The columns the other way round.
        (
            r#""k","required":true,"type":"text"},{"name":"v""#,
            r#""v","required":true,"type":"text"},{"name":"k""#,
        ),
    ] {
        let other = named.replacen(from, to, 1);
        assert_ne!(other, named);
        assert!(!read(&other), "{other}");
    }
    for (from, to) in [
        ("{", "["),
        (r#""key":["k"],"#, ""),
        (r#""component":null,"#, ""),
        (r#""key":["k"]"#, r#""key":[]"#),
        ("keyed_state", "snapshot_state"),
        ("keyed_state", "other"),
        ("tenant_free", "tenant_scoped"),
        (r#""tenant_levels":[]"#, r#""tenant_levels":["org"]"#),
        (r#""type":"text""#, r#""type":"varchar""#),
        (r#""component":null"#, r#""component":null,"more":1"#),
    ] {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good);
        assert!(!read(&bad), "{bad}");
    }
    let reserved = TableDefinition::from_json_text("main".to_owned(), "t".to_owned(), &good);
    assert!(reserved.is_err());
}
