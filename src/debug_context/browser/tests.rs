/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Tests des limites de parcours, des clés de collection et des objets occupés.
use super::*;
use crate::ast::MapKey;

#[test]
fn regression_scheduler_current_state_follows_active_intervals() {
    use crate::ast::{BuiltinData, TemplateInstance};
    use crate::statescheduler::statescheduler::{StateScheduler, WeekDay};

    let ctx = Arc::new(Mutex::new(Context::new()));
    let mut scheduler = StateScheduler::default();
    scheduler
        .add_state(0, "Arret".into(), "#000000".into(), true)
        .unwrap();
    scheduler
        .add_state(42, "En marche".into(), "#00ff00".into(), false)
        .unwrap();
    // Couvrir toute la semaine rend le test independant de l'heure d'execution,
    // y compris lors d'un changement de jour pendant la lecture.
    for day in [
        WeekDay::Monday,
        WeekDay::Tuesday,
        WeekDay::Wednesday,
        WeekDay::Thursday,
        WeekDay::Friday,
        WeekDay::Saturday,
        WeekDay::Sunday,
    ] {
        scheduler.add_interval_params(day, 0, 0, 24, 0, 42).unwrap();
    }
    let scheduler = Arc::new(Mutex::new(scheduler));
    ctx.lock().unwrap().global_sections.lock().unwrap().insert(
        "plant.calendar".into(),
        Arc::new(Mutex::new(TemplateInstance {
            template_name: "StateScheduler".into(),
            fields: Default::default(),
            builtin_data: Some(BuiltinData::StateScheduler(scheduler.clone())),
        })),
    );
    let query = BrowseQuery {
        path: Some(r#"["plant","calendar"]"#.into()),
        ..Default::default()
    };
    // Verifier le contrat public du debug : les champs virtuels restent accessibles
    // alors que TemplateInstance.fields est vide, et refletent les modifications.
    for (expected_state, expected_name) in [(42, "En marche"), (0, "Arret")] {
        let branch = browse(&ctx, query.clone()).unwrap();
        let state = branch
            .nodes
            .iter()
            .find(|n| n.name == "current_state")
            .unwrap();
        let name = branch
            .nodes
            .iter()
            .find(|n| n.name == "current_state_name")
            .unwrap();
        assert_eq!(state.field_type, "Int");
        assert_eq!(state.value, Some(serde_json::json!(expected_state)));
        assert_eq!(name.field_type, "String");
        assert_eq!(name.value, Some(serde_json::json!(expected_name)));
        scheduler.lock().unwrap().intervals.clear();
    }
}

#[test]
fn scheduler_native_properties_are_browsable_and_searchable() {
    use crate::ast::{BuiltinData, TemplateInstance};
    use crate::statescheduler::{holidays::Holidays, statescheduler::StateScheduler};
    let ctx = Arc::new(Mutex::new(Context::new()));
    let holidays = Arc::new(Mutex::new(Holidays::default()));
    let mut scheduler = StateScheduler::default();
    scheduler.set_description("Calendrier test".into());
    scheduler.set_holidays_ref(holidays.clone());
    let scheduler = Arc::new(Mutex::new(scheduler));
    ctx.lock().unwrap().vars.insert(
        "calendar".into(),
        Value::Template(Arc::new(Mutex::new(TemplateInstance {
            template_name: "StateScheduler".into(),
            fields: Default::default(),
            builtin_data: Some(BuiltinData::StateScheduler(scheduler.clone())),
        }))),
    );
    let Value::Template(instance) = ctx.lock().unwrap().vars["calendar"].clone() else {
        unreachable!()
    };
    ctx.lock()
        .unwrap()
        .global_sections
        .lock()
        .unwrap()
        .insert("plant.calendar".into(), instance);
    let root = browse(
        &ctx,
        BrowseQuery {
            path: Some(r#"["plant"]"#.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        root.nodes
            .iter()
            .find(|n| n.name == "calendar")
            .unwrap()
            .expandable
    );
    let query = BrowseQuery {
        path: Some(r#"["plant","calendar"]"#.into()),
        ..Default::default()
    };
    let branch = browse(&ctx, query.clone()).unwrap();
    assert_eq!(branch.nodes.len(), 4);
    assert_eq!(branch.nodes[0].name, "current_state");
    assert_eq!(branch.nodes[0].value, Some(serde_json::json!(-1)));
    assert_eq!(branch.nodes[1].name, "current_state_name");
    assert_eq!(branch.nodes[1].value, Some(serde_json::json!("")));
    assert_eq!(branch.nodes[2].name, "description");
    assert_eq!(
        branch.nodes[2].value,
        Some(serde_json::json!("Calendrier test"))
    );
    assert_eq!(branch.nodes[3].field_type, "Holidays");
    let search = browse(
        &ctx,
        BrowseQuery {
            q: Some("description".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(search
        .nodes
        .iter()
        .any(|n| n.path == ["plant", "calendar", "description"]));
    let value = ctx.lock().unwrap().vars["calendar"].clone();
    let Some(Value::Template(h)) = child(value.clone(), "holidays").unwrap() else {
        panic!("missing holidays")
    };
    assert!(
        matches!(&h.lock().unwrap().builtin_data, Some(BuiltinData::Holidays(h)) if Arc::ptr_eq(h, &holidays))
    );
    assert!(browse(
        &ctx,
        BrowseQuery {
            path: Some(r#"["plant","calendar","holidays"]"#.into()),
            ..Default::default()
        }
    )
    .is_ok());
    // Un Holidays occupe ne doit pas bloquer le calcul de l'etat courant.
    let holidays_guard = holidays.lock().unwrap();
    assert!(matches!(
        browse(&ctx, query.clone()),
        Err(BrowseError::Busy)
    ));
    drop(holidays_guard);
    let guard = scheduler.lock().unwrap();
    assert!(matches!(browse(&ctx, query), Err(BrowseError::Busy)));
    drop(guard);
    scheduler.lock().unwrap().clear_holidays();
    assert!(matches!(
        child(value, "holidays").unwrap(),
        Some(Value::Void)
    ));
    // Sans intervalle applicable, le calcul metier choisit l'etat par defaut.
    scheduler
        .lock()
        .unwrap()
        .states
        .push(crate::statescheduler::statescheduler::StateDefinition {
            value: 7,
            name: "Confort".into(),
            color: "#ffffff".into(),
            is_default: true,
        });
    let branch = browse(
        &ctx,
        BrowseQuery {
            path: Some(r#"["plant","calendar"]"#.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(branch.nodes[0].value, Some(serde_json::json!(7)));
    assert_eq!(branch.nodes[1].value, Some(serde_json::json!("Confort")));
}

#[test]
fn declared_collection_types_are_visible_without_reading_values() {
    use crate::ast::{FieldMetadata, FieldType, TemplateDef, TemplateField, TemplateInstance};
    let ctx = Arc::new(Mutex::new(Context::new()));
    {
        let mut context = ctx.lock().unwrap();
        context.templates.insert(
            "Typed".into(),
            TemplateDef {
                name: "Typed".into(),
                parent: None,
                fields: vec![TemplateField {
                    name: "items".into(),
                    field_type: FieldType::List(Box::new(FieldType::Map(
                        Box::new(FieldType::String),
                        Box::new(FieldType::Integer),
                    ))),
                    default_value: None,
                    metadata: FieldMetadata::new(),
                    byte_pos: 0,
                }],
                methods: vec![],
                alarms: vec![],
                locked: false,
                byte_pos: 0,
                version: None,
            },
        );
        context.global_sections.lock().unwrap().insert(
            "plant.typed".into(),
            Arc::new(Mutex::new(TemplateInstance {
                template_name: "Typed".into(),
                fields: [("items".into(), Value::List(Arc::new(Mutex::new(vec![]))))]
                    .into_iter()
                    .collect(),
                builtin_data: None,
            })),
        );
    }
    let query = BrowseQuery {
        path: Some(r#"["plant","typed"]"#.into()),
        value_selection: Some("[]".into()),
        ..Default::default()
    };
    let branch = browse(&ctx, query.clone()).unwrap();
    assert_eq!(branch.nodes[0].field_type, "List<Map<String, Int>>");
    assert_eq!(branch.nodes[0].value, None);
    let search = browse(
        &ctx,
        BrowseQuery {
            q: Some("map<string".into()),
            ..query
        },
    )
    .unwrap();
    assert_eq!(search.nodes.len(), 1);
}

#[test]
fn unchecked_values_are_not_transmitted_including_excluded_children() {
    let ctx = Arc::new(Mutex::new(Context::new()));
    ctx.lock().unwrap().global_sections.lock().unwrap().insert(
        "plant.object".into(),
        Arc::new(Mutex::new(crate::ast::TemplateInstance {
            template_name: "Example".into(),
            fields: [
                ("a".into(), Value::Integer(42)),
                ("b".into(), Value::Integer(99)),
            ]
            .into_iter()
            .collect(),
            builtin_data: None,
        })),
    );
    for (selection, expected) in [
        ("[]", vec![None, None]),
        (
            r#"[[["plant"],true],[["plant","object","b"],false]]"#,
            vec![Some(serde_json::json!(42)), None],
        ),
    ] {
        let result = browse(
            &ctx,
            BrowseQuery {
                path: Some(r#"["plant","object"]"#.into()),
                value_selection: Some(selection.into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            result
                .nodes
                .into_iter()
                .map(|node| node.value)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn collections_show_size_and_nested_contents() {
    let list = Value::List(Arc::new(Mutex::new(vec![Value::Integer(42)])));
    let map = Value::Map(Arc::new(Mutex::new(
        [(MapKey::String("a.b".into()), list)].into_iter().collect(),
    )));
    let ctx = Arc::new(Mutex::new(Context::new()));
    ctx.lock().unwrap().global_sections.lock().unwrap().insert(
        "plant.object".into(),
        Arc::new(Mutex::new(crate::ast::TemplateInstance {
            template_name: "Collections".into(),
            fields: [
                ("map".into(), map),
                (
                    "empty_list".into(),
                    Value::List(Arc::new(Mutex::new(vec![]))),
                ),
                (
                    "empty_map".into(),
                    Value::Map(Arc::new(Mutex::new(Default::default()))),
                ),
            ]
            .into_iter()
            .collect(),
            builtin_data: None,
        })),
    );
    let read = |path| {
        browse(
            &ctx,
            BrowseQuery {
                path: Some(serde_json::to_string(&path).unwrap()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let fields = read(vec!["plant", "object"]);
    for entry in &fields.nodes {
        assert_eq!(entry.value_format, Some("collection_size"));
        assert_eq!(entry.expandable, entry.name == "map");
        assert_eq!(
            entry.value,
            Some(serde_json::json!(if entry.expandable { 1 } else { 0 }))
        );
    }
    let entries = read(vec!["plant", "object", "map"]);
    assert_eq!(entries.nodes[0].path.last().unwrap(), "s:a.b");
    assert!(entries.nodes[0].expandable);
    let items = read(vec!["plant", "object", "map", "s:a.b"]);
    assert_eq!(items.nodes[0].name, "[0]");
    assert_eq!(items.nodes[0].value, Some(serde_json::json!(42)));
    assert!(!items.nodes[0].expandable);
}

#[test]
fn recursive_search_bounds_cycles_and_reports_busy_objects() {
    let object = Arc::new(Mutex::new(crate::ast::TemplateInstance {
        template_name: "Recursive".into(),
        fields: Default::default(),
        builtin_data: None,
    }));
    object
        .lock()
        .unwrap()
        .fields
        .insert("self".into(), Value::Template(object.clone()));
    let mut out = vec![];
    let mut limited = false;
    let mut budget = MAX_SCAN;
    scan(
        vec![(
            "root".into(),
            "root".into(),
            Value::Template(object.clone()),
        )],
        &[],
        "recursive",
        &mut budget,
        &mut out,
        &mut limited,
        false,
        &|_| None,
    );
    assert_eq!(out.len(), 32);
    assert!(limited);
    let _lock = object.lock().unwrap();
    let node = node("busy".into(), vec![], &Value::Template(object.clone()));
    assert!(node.error.is_some());
}

#[test]
fn map_keys_do_not_collide_and_search_is_bounded() {
    let map = Value::Map(Arc::new(Mutex::new(
        [
            (MapKey::String("1".into()), Value::Integer(1)),
            (MapKey::Integer(1), Value::Integer(2)),
        ]
        .into_iter()
        .collect(),
    )));
    assert!(matches!(
        child(map.clone(), "i:1").unwrap(),
        Some(Value::Integer(2))
    ));
    assert!(matches!(
        child(map.clone(), "s:1").unwrap(),
        Some(Value::Integer(1))
    ));
    let mut out = vec![];
    let mut limited = false;
    scan(
        children(&map).unwrap(),
        &[],
        "int",
        &mut 1,
        &mut out,
        &mut limited,
        false,
        &|_| None,
    );
    assert_eq!(out.len(), 1);
    assert!(limited);
}

#[test]
fn sections_have_one_canonical_tree_and_short_paths_still_resolve() {
    let ctx = Arc::new(Mutex::new(Context::new()));
    let sensor = Arc::new(Mutex::new(crate::ast::TemplateInstance {
        template_name: "IoInt".into(),
        fields: [("data".into(), Value::Integer(42))].into_iter().collect(),
        builtin_data: None,
    }));
    {
        let mut ctx = ctx.lock().unwrap();
        ctx.vars
            .insert("sensor".into(), Value::Template(sensor.clone()));
        ctx.global_sections
            .lock()
            .unwrap()
            .insert("plant.sensor".into(), sensor);
    }
    let root = browse(&ctx, BrowseQuery::default()).unwrap();
    assert_eq!(root.nodes.len(), 2);
    assert!(root.nodes.iter().any(|node| node.name == "system"));
    assert_eq!(root.nodes[0].path, vec!["plant"]);
    assert_eq!(root.aliases["sensor"], vec!["plant", "sensor"]);
    let branch = browse(
        &ctx,
        BrowseQuery {
            path: Some("[\"sensor\"]".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(branch.path, vec!["plant", "sensor"]);
    assert_eq!(branch.nodes[0].path, vec!["plant", "sensor", "data"]);
    let scalar = browse(
        &ctx,
        BrowseQuery {
            path: Some("[\"plant\",\"sensor\",\"data\"]".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(scalar.path, vec!["plant", "sensor", "data"]);
    assert!(scalar.nodes.is_empty());
}

#[test]
fn only_measurement_timestamps_receive_a_date_format_in_branches_and_search() {
    let ctx = Arc::new(Mutex::new(Context::new()));
    let (_, measurement) = crate::runtime::builtin_measurements::create_io_measurement(
        crate::acquisition::model::FieldValue::Integer(42),
        0,
        123456,
        789012,
    );
    {
        let mut ctx = ctx.lock().unwrap();
        let Value::Template(instance) = &measurement else {
            panic!("mesure IO attendue")
        };
        ctx.global_sections
            .lock()
            .unwrap()
            .insert("plant.sensor".into(), instance.clone());
        ctx.vars.insert("sensor".into(), measurement);
        ctx.vars.insert(
            "ordinary".into(),
            Value::Template(Arc::new(Mutex::new(crate::ast::TemplateInstance {
                template_name: "Custom".into(),
                fields: [("emission_time".into(), Value::Integer(123456))]
                    .into_iter()
                    .collect(),
                builtin_data: None,
            }))),
        );
    }
    {
        let ctx = ctx.lock().unwrap();
        let Value::Template(instance) = ctx.vars.get("ordinary").unwrap() else {
            panic!("objet attendu")
        };
        ctx.global_sections
            .lock()
            .unwrap()
            .insert("plant.ordinary".into(), instance.clone());
    }
    let result = browse(
        &ctx,
        BrowseQuery {
            q: Some("time".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(result.nodes.len(), 3);
    for node in result.nodes {
        assert_eq!(
            node.value_format,
            if node.path[1] == "sensor" {
                Some("unix_microseconds")
            } else {
                None
            }
        );
        assert_eq!(node.field_type, "Int");
    }
    let branch = browse(
        &ctx,
        BrowseQuery {
            path: Some("[\"sensor\"]".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        branch
            .nodes
            .iter()
            .find(|node| node.name == "reception_time")
            .unwrap()
            .value_format,
        Some("unix_microseconds")
    );
    assert!(branch
        .nodes
        .iter()
        .find(|node| node.name == "data")
        .unwrap()
        .value_format
        .is_none());
}

#[test]
fn variables_outside_global_sections_are_hidden_in_tree_search_and_direct_paths() {
    let ctx = Arc::new(Mutex::new(Context::new()));
    {
        let mut ctx = ctx.lock().unwrap();
        ctx.vars.insert("secret".into(), Value::Integer(42));
        ctx.local_vars.insert("local".into(), Value::Integer(123));
        ctx.var_scopes.push(
            [("temporary".into(), Value::Integer(456))]
                .into_iter()
                .collect(),
        );
    }
    let roots = browse(&ctx, BrowseQuery::default()).unwrap().nodes;
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].name, "system");
    assert!(browse(
        &ctx,
        BrowseQuery {
            q: Some("int".into()),
            ..Default::default()
        }
    )
    .unwrap()
    .nodes
    .is_empty());
    assert!(matches!(
        browse(
            &ctx,
            BrowseQuery {
                path: Some("[\"secret\"]".into()),
                ..Default::default()
            }
        ),
        Err(BrowseError::NotFound)
    ));
}
