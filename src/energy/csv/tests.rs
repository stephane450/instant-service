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
use super::*;
use crate::energy::model::{EnergyUsage, MeterKind, MeterSource};

fn usages() -> EnergyUsages {
    EnergyUsages {
        usages: vec![EnergyUsage {
            id: "electricite".into(),
            name: "Électricité".into(),
            color: None,
        }],
    }
}
fn meter(id: &str, parent: Option<&str>) -> EnergyMeter {
    EnergyMeter {
        id: id.into(),
        name: format!("Compteur {id}"),
        description: String::new(),
        unit: "kWh".into(),
        usage_ids: vec!["electricite".into()],
        location_id: None,
        parent_meter_id: parent.map(str::to_string),
        kind: MeterKind::Cumulative {
            context_path: format!("energy.{id}"),
            unit_per_count: 0.25,
        },
        source: MeterSource::Context,
        enabled: true,
        sampling_interval_ms: 60000,
        alert_rules: vec![],
    }
}
fn prepare_text(text: &str, meters: Vec<EnergyMeter>) -> Plan {
    prepare(
        text,
        "revision",
        &EnergyMeters { meters },
        &usages(),
        &EnergyLocations::default(),
    )
}
fn has(plan: &Plan, code: &str) -> bool {
    plan.diagnostics.iter().any(|d| d.code == code)
}

#[test]
fn period_consumption_csv_round_trip_and_validation() {
    let text = "id;name;usage_ids;kind;unit;source;context_path;period;timezone\nbill;Bill;electricite;period_consumption;kWh;questdb;billing;monthly;Europe/Paris";
    let plan = prepare_text(text, vec![]);
    assert!(plan.valid(), "{:?}", plan.diagnostics);
    let (exported, _) = export::stringify(&plan.meters, None, false, ';').unwrap();
    let restored = prepare_text(&exported, vec![]);
    assert!(restored.valid(), "{:?}", restored.diagnostics);
    assert_eq!(
        serde_json::to_value(&plan.meters).unwrap(),
        serde_json::to_value(&restored.meters).unwrap()
    );
    assert!(!prepare_text(&text.replace("Europe/Paris", "invalid"), vec![]).valid());
    assert!(!prepare_text(&text.replace("questdb", "context"), vec![]).valid());
    assert!(!prepare_text(&text.replace("monthly", "hourly"), vec![]).valid());
}

#[test]
fn rates_csv_validate_units_and_round_trip_automatic_and_custom_conversions() {
    for (input, output, factor) in [
        ("L/min", "m³", ""),
        ("custom/s", "custom", "3600"),
        ("kW", "kWh", "2"),
        ("kg/h", "m³", "0.001"),
        ("L/s", "Nm³", "1"),
    ] {
        let csv = format!("id;name;usage_ids;kind;unit;input_unit;integration_factor;context_path\nflow;Flow;electricite;power;{output};{input};{factor};water.flow\n");
        let plan = prepare_text(&csv, vec![]);
        assert!(plan.valid(), "{:?}", plan.diagnostics);
        if crate::energy::units::conversion_warning(input, output).is_some() {
            assert!(plan
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "UNIT_CONVERSION_WARNING"
                    && diagnostic.level == "warning"));
        }
        let (exported, _) = export::stringify(&plan.meters, None, false, ';').unwrap();
        let imported = prepare_text(&exported, vec![]);
        assert!(imported.valid(), "{:?}", imported.diagnostics);
        assert_eq!(
            serde_json::to_value(&plan.meters).unwrap(),
            serde_json::to_value(&imported.meters).unwrap()
        );
        let updated = prepare_text("id;name\nflow;Updated", plan.meters.clone());
        assert!(updated.valid());
        assert_eq!(
            serde_json::to_value(&updated.meters[0].kind).unwrap(),
            serde_json::to_value(&plan.meters[0].kind).unwrap()
        );
    }
    for (input, output, factor) in [
        ("kg/h", "m³", ""),
        ("custom/s", "custom", ""),
        ("L/s", "Nm³", ""),
    ] {
        let csv = format!("name;usage_ids;kind;unit;input_unit;integration_factor;context_path\nFlow;electricite;power;{output};{input};{factor};water.flow");
        assert!(has(&prepare_text(&csv, vec![]), "UNIT_CONVERSION_INVALID"));
    }
}

#[test]
fn documentation_csv_examples_pass_the_real_import_validator() {
    let guide = include_str!("../../../docs/energy/ENERGY_CSV.md").replace("\r\n", "\n");
    let usages = EnergyUsages {
        usages: [
            ("a5b254fb-e6b3-4d29-b793-acf0e6f6308a", "Chauffage"),
            ("887c3448-7380-47e9-97f4-7bfb7ff5a944", "Eclairage"),
        ]
        .into_iter()
        .map(|(id, name)| EnergyUsage {
            id: id.into(),
            name: name.into(),
            color: None,
        })
        .collect(),
    };
    let locations = EnergyLocations::default();
    let mut current = EnergyMeters::default();
    let mut base = None;
    let mut count = 0;
    for (index, section) in guide.split("```csv\n").skip(1).enumerate() {
        let csv = section.split_once("```").expect("Bloc CSV fermé").0;
        // Chaque mise à jour doit fonctionner indépendamment des autres,
        // à partir des trois compteurs créés par le premier exemple.
        let plan = prepare(
            csv,
            "documentation",
            base.as_ref().unwrap_or(&current),
            &usages,
            &locations,
        );
        assert!(
            plan.valid(),
            "Exemple {} : {:?}",
            index + 1,
            plan.diagnostics
        );
        let records = table::parse(csv).unwrap();
        let headers = &records[0].cells;
        let minimal = !headers.iter().any(|column| column == "id");
        assert!(
            plan.diagnostics.iter().all(|d| minimal
                && d.level == "warning"
                && matches!(
                    d.code,
                    "GENERATED_IDS" | "ESTIMATED_LIMITATION" | "UNIT_CONVERSION_WARNING"
                )),
            "Exemple {} : {:?}",
            index + 1,
            plan.diagnostics
        );
        if index == 0 {
            assert_eq!(plan.changes.len(), 3);
            assert!(plan.changes.iter().all(|change| change.action == "created"));
            base = Some(EnergyMeters {
                meters: plan.meters.clone(),
            });
        } else if minimal {
            assert_eq!(plan.changes.len(), 1);
            let change = &plan.changes[0];
            assert_eq!(change.action, "created");
            assert_eq!(
                change.after.source,
                if headers.iter().any(|column| column == "source") {
                    MeterSource::Questdb
                } else {
                    MeterSource::Context
                }
            );
            let required_count = match &change.after.kind {
                MeterKind::Cumulative { unit_per_count, .. } => {
                    assert_eq!(*unit_per_count, 1.0);
                    5
                }
                MeterKind::Power { .. } => 6,
                MeterKind::Estimated { .. } => 5,
                MeterKind::PeriodConsumption { .. } => 7,
            };
            assert!(change.after.enabled);
            assert_eq!(change.after.sampling_interval_ms, 60000);
            assert!(change.after.parent_meter_id.is_none());
            assert!(change.after.location_id.is_none());
            assert!(change.after.alert_rules.is_empty());
            assert!(has(&plan, "GENERATED_IDS"));
            assert_eq!(
                headers.len(),
                required_count
                    + usize::from(headers.iter().any(|column| column == "source"))
                    + usize::from(headers.iter().any(|column| column == "integration_factor"))
            );
            // Vérifier que chaque colonne annoncée comme minimale est nécessaire.
            for (removed, column) in headers.iter().enumerate() {
                let reduced_rows: Vec<Vec<String>> = records
                    .iter()
                    .map(|record| {
                        record
                            .cells
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != removed)
                            .map(|(_, cell)| cell.clone())
                            .collect()
                    })
                    .collect();
                let reduced = prepare(
                    &table::stringify(&reduced_rows, ';'),
                    "documentation",
                    base.as_ref().unwrap(),
                    &usages,
                    &locations,
                );
                if column == "source" {
                    assert!(reduced.valid());
                    assert_eq!(reduced.changes[0].after.source, MeterSource::Context);
                } else {
                    assert!(
                        !reduced.valid(),
                        "Exemple {} : colonne {column} annoncée minimale mais facultative",
                        index + 1
                    );
                }
            }
        } else {
            assert!(plan.changes.iter().all(|change| change.action != "created"));
        }
        let sequential = prepare(csv, "documentation", &current, &usages, &locations);
        assert!(
            sequential.valid(),
            "Exemple {} après les précédents : {:?}",
            index + 1,
            sequential.diagnostics
        );
        current = EnergyMeters {
            meters: sequential.meters,
        };
        count += 1;
    }
    assert_eq!(
        count, 16,
        "Tous les exemples du guide doivent être vérifiés"
    );
}

#[test]
fn usage_names_resolve_to_stable_ids_and_roundtrip() {
    let plan = prepare_text("name;usage_names;kind;unit;context_path\nPrincipal; Électricité | Électricité ;cumulative;kWh;building.energy.total", vec![]);
    assert!(plan.valid());
    assert!(has(&plan, "USAGE_DUPLICATE"));
    assert_eq!(plan.meters[0].usage_ids, vec!["electricite"]);
    let update = prepare_text(
        "id;usage_ids;usage_names\na;;Électricité",
        vec![meter("a", None)],
    );
    assert!(update.valid());
    assert_eq!(update.meters[0].usage_ids, vec!["electricite"]);
    assert!(prepare_text("id;name\na;Renommé", vec![meter("a", None)]).valid());
}

#[test]
fn usage_names_reject_conflicts_unknown_empty_and_ambiguous_names() {
    for (text, code) in [
        (
            "id;usage_ids;usage_names\na;electricite;Électricité",
            "USAGE_COLUMNS_CONFLICT",
        ),
        ("id;usage_names\na;électricité", "REFERENCE_UNKNOWN"),
        ("id;usage_names\na;Inconnu", "REFERENCE_UNKNOWN"),
        ("id;usage_names\na;Électricité|", "FIELD_REQUIRED"),
        ("id;usage_names\na;", "FIELD_REQUIRED"),
    ] {
        let plan = prepare_text(text, vec![meter("a", None)]);
        assert!(!plan.valid(), "{text}");
        assert!(has(&plan, code), "{text}");
    }
    let mut catalog = usages();
    let mut duplicate = catalog.usages[0].clone();
    duplicate.id = "another-id".into();
    catalog.usages.push(duplicate);
    let plan = prepare(
        "id;usage_names\na;Électricité",
        "r",
        &EnergyMeters {
            meters: vec![meter("a", None)],
        },
        &catalog,
        &EnergyLocations::default(),
    );
    assert!(has(&plan, "USAGE_NAME_AMBIGUOUS"));
    assert!(!plan.valid());
}

#[test]
fn aller_retour_sans_modification_avec_json_guillemets_unicode_et_retours_ligne() {
    let mut parent = meter("parent", None);
    parent.name = "Étage; \"A\"\nGénéral".into();
    parent.alert_rules = serde_json::from_value(serde_json::json!([{
        "id":"rule", "name":"Débit; \"haut\"", "metric":"consumption_rate", "threshold": 20,
        "window_ms":120000, "for_ms":0, "cooldown_ms":0, "enabled":true
    }]))
    .unwrap();
    let meters = vec![meter("child", Some("parent")), parent];
    for separator in [';', ',', '\t'] {
        let (text, _) = export::stringify(&meters, None, false, separator).unwrap();
        let plan = prepare_text(&format!("\u{feff}{text}"), meters.clone());
        assert!(plan.valid(), "{:?}", plan.diagnostics);
        assert!(plan.changes.iter().all(|c| c.action == "unchanged"));
        assert_eq!(plan.changes[0].after.id, "parent");
    }
}
#[test]
fn mise_a_jour_partielle_conserve_les_champs_absents_et_retire_le_parent() {
    let plan = prepare_text(
        "id;parent_meter_id\nchild;\n",
        vec![meter("parent", None), meter("child", Some("parent"))],
    );
    assert!(plan.valid());
    let child = &plan.changes[0].after;
    assert!(child.parent_meter_id.is_none());
    assert_eq!(child.name, "Compteur child");
    assert_eq!(plan.meters.len(), 2);
}
#[test]
fn references_anticipees_et_creation_avec_identifiants_explicites() {
    let plan = prepare_text("id;name;usage_ids;kind;unit;context_path;parent_meter_id\nc;Enfant;electricite;cumulative;kWh;c;p\np;Parent;electricite;cumulative;kWh;p;\n", vec![]);
    assert!(plan.valid(), "{:?}", plan.diagnostics);
    assert_eq!(plan.changes.len(), 2);
}
#[test]
fn cycle_via_compteur_non_importe_sans_modifier_les_donnees_initiales() {
    let current = vec![meter("a", None), meter("b", Some("a"))];
    let plan = prepare_text("id;parent_meter_id\na;b\n", current.clone());
    assert!(has(&plan, "PARENT_CYCLE"));
    assert!(current[0].parent_meter_id.is_none());
}
#[test]
fn doublons_references_et_valeurs_invalides_sont_regroupes() {
    let plan = prepare_text("id;parent_meter_id;enabled;sampling_interval_ms\na;missing;true;1000\na;;true;1000\nb;;oui;0\n", vec![meter("a", None), meter("b", None)]);
    assert!(has(&plan, "ID_DUPLICATE"));
    assert!(has(&plan, "VALUE_INVALID"));
    assert!(has(&plan, "REFERENCE_UNKNOWN"));
}
#[test]
fn changement_de_type_exige_les_parametres_et_revalide_les_alertes() {
    let plan = prepare_text("id;kind\na;power\n", vec![meter("a", None)]);
    assert!(has(&plan, "FIELD_REQUIRED"));
    let plan = prepare_text(
        "id;kind;context_path;unit_per_count\na;power;new.path;2\n",
        vec![meter("a", None)],
    );
    assert!(has(&plan, "FIELD_NOT_APPLICABLE"));
}
#[test]
fn numeros_de_lignes_physiques_et_erreurs_de_syntaxe() {
    let plan = prepare_text(
        "id;name\na;\"Deux\nlignes\"\nb;Nom;extra\n",
        vec![meter("a", None)],
    );
    assert!(plan
        .diagnostics
        .iter()
        .any(|d| d.code == "CSV_COLUMN_COUNT" && d.line == 4));
    assert!(has(
        &prepare_text("id;name\na;\"Non fermé", vec![]),
        "CSV_SYNTAX"
    ));
    assert!(has(
        &prepare_text("id;inconnu\na;x", vec![]),
        "HEADER_UNKNOWN"
    ));
    assert!(has(&prepare_text("id;id\na;a", vec![]), "HEADER_DUPLICATE"));
}
#[test]
fn identifiants_generes_stables_entre_apercu_et_application() {
    let text =
        "name;usage_ids;kind;unit;input_unit;context_path\nNouveau;electricite;power;kWh;kW;p";
    let a = prepare_text(text, vec![]);
    let b = prepare_text(text, vec![]);
    assert!(a.valid());
    assert_eq!(a.meters[0].id, b.meters[0].id);
    assert!(has(&a, "GENERATED_IDS"));
}
#[test]
fn alertes_vides_conservees_tableau_vide_efface_et_champs_inconnus_refuses() {
    let mut m = meter("a", None);
    m.alert_rules = serde_json::from_value(serde_json::json!([{"id":"r", "name":"Débit", "metric":"consumption_rate", "threshold":1, "window_ms":120000}])).unwrap();
    let p = prepare_text("id;alert_rules_json\na;", vec![m.clone()]);
    assert!(p.valid());
    assert_eq!(p.meters[0].alert_rules.len(), 1);
    let p = prepare_text("id;alert_rules_json\na;[]", vec![m.clone()]);
    assert!(p.valid());
    assert!(p.meters[0].alert_rules.is_empty());
    let rows = vec![
        vec!["id".into(), "alert_rules_json".into()],
        vec!["a".into(), "[{\"typo\":1}]".into()],
    ];
    assert!(has(
        &prepare_text(&table::stringify(&rows, ';'), vec![m]),
        "ALERT_JSON_INVALID"
    ));
}
#[test]
fn export_filtre_conserve_le_parent_exterieur_et_peut_inclure_les_ancetres() {
    let meters = vec![meter("a", None), meter("b", Some("a"))];
    let ids = vec!["b".into()];
    let (text, external) = export::stringify(&meters, Some(&ids), false, ';').unwrap();
    assert_eq!(external, 1);
    assert!(text.contains("b;Compteur b;;a;"));
    let (text, external) = export::stringify(&meters, Some(&ids), true, ';').unwrap();
    assert_eq!(external, 0);
    assert_eq!(table::parse(&text).unwrap().len(), 3);
}

#[test]
fn regles_des_nombres_booleens_et_cellules_vides() {
    for value in ["0", "NaN", "Infinity", "1e2", "-1", "1 000"] {
        let plan = prepare_text(
            &format!("id;unit_per_count\na;{value}"),
            vec![meter("a", None)],
        );
        assert!(has(&plan, "VALUE_INVALID"), "{value}");
    }
    let plan = prepare_text(
        "id;unit_per_count;enabled\na;0,5;FALSE",
        vec![meter("a", None)],
    );
    assert!(plan.valid());
    assert!(!plan.meters[0].enabled);
    assert!(matches!(
        plan.meters[0].kind,
        MeterKind::Cumulative {
            unit_per_count: 0.5,
            ..
        }
    ));
    assert!(has(
        &prepare_text("id;name\na;", vec![meter("a", None)]),
        "FIELD_REQUIRED"
    ));
    assert!(has(
        &prepare_text("id;sampling_interval_ms\na;1000.5", vec![meter("a", None)]),
        "VALUE_INVALID"
    ));
}
#[test]
fn deduplication_des_usages_et_elements_vides() {
    let plan = prepare_text(
        "id;usage_ids\na; electricite | electricite ",
        vec![meter("a", None)],
    );
    assert!(plan.valid());
    assert!(has(&plan, "USAGE_DUPLICATE"));
    assert_eq!(plan.meters[0].usage_ids, vec!["electricite"]);
    assert!(has(
        &prepare_text("id;usage_ids\na;electricite||", vec![meter("a", None)]),
        "FIELD_REQUIRED"
    ));
}
#[test]
fn lignes_vides_et_mise_a_jour_a_une_colonne() {
    let plan = prepare_text("\n   \n\tid\tname\na\tNom", vec![meter("a", None)]);
    // Un en-tête vide reste invalide, même si les enregistrements vides sont ignorés.
    assert!(has(&plan, "HEADER_UNKNOWN"));
    let plan = prepare_text("\n  \n id\tname\na\tNom", vec![meter("a", None)]);
    assert!(plan.valid(), "{:?}", plan.diagnostics);
    assert_eq!(plan.changes[0].line, 4);
    let plan = prepare_text("id\na", vec![meter("a", None)]);
    assert!(plan.valid());
    assert_eq!(plan.changes[0].action, "unchanged");
}
#[test]
fn alertes_conservees_refusent_un_type_ou_une_cadence_incompatible() {
    let mut m = meter("a", None);
    m.alert_rules = serde_json::from_value(serde_json::json!([{"id":"r", "name":"Débit", "metric":"consumption_rate", "threshold":1, "window_ms":120000}])).unwrap();
    assert!(has(
        &prepare_text("id;sampling_interval_ms\na;120000", vec![m.clone()]),
        "ALERT_RULE_INVALID"
    ));
    assert!(has(
        &prepare_text("id;kind;formula\na;estimated;1", vec![m.clone()]),
        "ALERT_RULE_INVALID"
    ));
    let plan = prepare_text(
        "id;kind;formula;alert_rules_json\na;estimated;1;[]",
        vec![m],
    );
    assert!(plan.valid());
    assert!(has(&plan, "ESTIMATED_LIMITATION"));
}
#[test]
fn validation_et_export_iteratifs_des_arbres_profonds() {
    let mut meters = Vec::new();
    for i in 0..10000 {
        let parent = if i == 0 {
            None
        } else {
            Some((i - 1).to_string())
        };
        meters.push(meter(&i.to_string(), parent.as_deref()));
    }
    let plan = prepare_text("id\n9999", meters.clone());
    assert!(plan.valid());
    let (text, external) = export::stringify(&meters, Some(&["9999".into()]), true, ';').unwrap();
    assert_eq!(external, 0);
    assert_eq!(table::parse(&text).unwrap().len(), 10001);
}

#[test]
fn descriptions_preserve_clear_and_round_trip() {
    let mut original = meter("a", None);
    original.description = "Zone; \"atelier\"\nEtage 2".into();
    let absent = prepare_text("id;name\na;Renomme\n", vec![original.clone()]);
    assert!(!absent.diagnostics.iter().any(|d| d.level == "error"));
    assert_eq!(absent.meters[0].description, original.description);
    let cleared = prepare_text("id;description\na;\n", vec![original.clone()]);
    assert!(!cleared.diagnostics.iter().any(|d| d.level == "error"));
    assert_eq!(cleared.meters[0].description, "");
    let (csv, _) = export::stringify(&[original.clone()], None, false, ';').unwrap();
    let imported = prepare_text(&csv, vec![]);
    assert!(!imported.diagnostics.iter().any(|d| d.level == "error"));
    assert_eq!(imported.meters[0].description, original.description);
    let mut legacy = serde_json::to_value(&original).unwrap();
    legacy.as_object_mut().unwrap().remove("description");
    assert_eq!(
        serde_json::from_value::<EnergyMeter>(legacy)
            .unwrap()
            .description,
        ""
    );
}

#[test]
fn unknown_usage_names_are_proposed_and_created_only_on_request() {
    let text = "id;name;usage_names;kind;unit;context_path\na;A;New | New;cumulative;kWh;a\nb;B;New;cumulative;kWh;b";
    let usages = usages();
    let current = EnergyMeters::default();
    let locations = EnergyLocations::default();
    let preview = prepare(text, "r", &current, &usages, &locations);
    assert!(!preview.valid());
    assert_eq!(preview.proposed_usages.len(), 1);
    assert!(preview.new_usages.is_empty());
    let accepted = prepare_with_usage_creation(text, "r", &current, &usages, &locations, true);
    assert!(accepted.valid(), "{:?}", accepted.diagnostics);
    assert_eq!(accepted.new_usages.len(), 1);
    assert_eq!(accepted.new_usages[0].color.as_deref(), Some("#667eea"));
    assert_eq!(accepted.new_usages[0].id, preview.proposed_usages[0].id);
    assert_eq!(accepted.meters[0].usage_ids, accepted.meters[1].usage_ids);
    assert_eq!(
        accepted.meters[0].usage_ids,
        vec![accepted.new_usages[0].id.clone()]
    );
    assert_eq!(usages.usages.len(), 1);
    let invalid_id = prepare_with_usage_creation(
        "id;usage_ids\na;unknown",
        "r",
        &EnergyMeters {
            meters: vec![meter("a", None)],
        },
        &usages,
        &locations,
        true,
    );
    assert!(!invalid_id.valid());
    assert!(invalid_id.new_usages.is_empty());
}

#[test]
fn named_export_round_trips_and_locations_can_be_changed_or_cleared() {
    let locations = EnergyLocations {
        locations: vec![crate::energy::model::LocationNode {
            id: "floor".into(),
            name: "Étage".into(),
            parent_id: None,
            node_type: "zone".into(),
        }],
    };
    let mut original = meter("a", None);
    original.location_id = Some("floor".into());
    let current = EnergyMeters {
        meters: vec![original],
    };
    for separator in [';', '\t'] {
        let (text, _) = export::stringify_names(
            &current.meters,
            None,
            false,
            separator,
            &usages(),
            &locations,
        )
        .unwrap();
        assert!(text.contains("usage_names"));
        assert!(text.contains("location_name"));
        assert!(text.contains(&usages().usages[0].name));
        assert!(text.contains("Étage"));
        let plan = prepare(&text, "r", &current, &usages(), &locations);
        assert!(plan.valid(), "{:?}", plan.diagnostics);
        assert_eq!(plan.changes[0].action, "unchanged");
    }
    let cleared = prepare("id;location_name\na;", "r", &current, &usages(), &locations);
    assert!(cleared.valid());
    assert_eq!(cleared.meters[0].location_id, None);
    let unknown = prepare(
        "id;location_name\na;Absent",
        "r",
        &current,
        &usages(),
        &locations,
    );
    assert!(has(&unknown, "REFERENCE_UNKNOWN"));
    let conflict = prepare(
        "id;location_id;location_name\na;floor;Étage",
        "r",
        &current,
        &usages(),
        &locations,
    );
    assert!(has(&conflict, "LOCATION_COLUMNS_CONFLICT"));
    let mut duplicate = locations.clone();
    let mut other = duplicate.locations[0].clone();
    other.id = "other".into();
    duplicate.locations.push(other);
    let ambiguous = prepare(
        "id;location_name\na;Étage",
        "r",
        &current,
        &usages(),
        &duplicate,
    );
    assert!(has(&ambiguous, "LOCATION_NAME_AMBIGUOUS"));
    assert!(
        export::stringify_names(&current.meters, None, false, ';', &usages(), &duplicate).is_err()
    );
}
