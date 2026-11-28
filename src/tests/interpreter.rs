/*
 * Copyright 2025 St├®phane Berruer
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

#[cfg(test)]
pub mod tests {
    use std::fs;
    use std::fs::OpenOptions;
    use std::io::Write;

    use super::*;
    use crate::context;
    use crate::startup;
    use std::path::Path;

    /// Charge un fichier source pour l'exécution dans le contexte donné.
    /// Analyse le code source en retour d'un AST et charge le code dans le contexte.
    /// Lance l'analyse des validations sur le code chargé
    /// Retourne une erreur si la lecture, l'analyse ou le chargement du fichier échoue.
    /// # Arguments
    ///
    /// * `ctx` - Le contexte d'exécution dans lequel charger le fichier.
    /// * `path` - Le chemin vers le fichier source à charger.
    ///
    /// # Returns
    ///
    /// * `Ok(())` si le fichier a été chargé et validé avec succès.
    /// * `Err(String)` contenant un message d'erreur si une étape échoue.

    pub fn load_file_for_execution(
        ctx: &mut context::Context,
        path: impl AsRef<Path>,
    ) -> Result<(), String> {
        let path = path.as_ref();

        let code = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read source file '{}': {}", path.display(), e))?;

        ctx.source_code = code.clone();

        let ast = crate::validation::parse_code(&code)
            .map_err(|e| format!("Failed to parse source file '{}': {:?}", path.display(), e))?;

        crate::validation::load_code_full(ctx, &ast).map_err(|error| {
            format!(
                "Failed to load source file '{}': {:?}",
                path.display(),
                error
            )
        })?;

        Ok(())
    }

    /// Exécute `is_file` (dans tests/) en redirigeant print/println vers un fichier plutôt que
    /// stdout (qui est capturé par le harness de `cargo test`), puis compare le résultat avec le
    /// golden file `tests/golden/<golden_name>.expected.txt`.
    /// Relancer avec la variable d'environnement UPDATE_GOLDEN=1 pour (re)générer le golden file.

    pub fn run_golden_test(is_file: &str, golden_name: &str) {
        let output_dir = format!("{}/output", startup::tests_dir());
        let golden_dir = format!("{}/golden", startup::tests_dir());
        fs::create_dir_all(&output_dir).expect("Failed to create output dir");
        fs::create_dir_all(&golden_dir).expect("Failed to create golden dir");

        let actual_path = format!("{}/{}.actual.txt", output_dir, golden_name);
        let expected_path = format!("{}/{}.expected.txt", golden_dir, golden_name);

        let mut ctx = context::Context::new();
        let actual_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&actual_path)
            .expect("Failed to create output file");

        ctx.set_output(Box::new(actual_file));

        load_file_for_execution(&mut ctx, format!("{}/{}", &startup::tests_dir(), is_file))
            .expect("Failed to load file");
        ctx.run_function("main")
            .unwrap_or_else(|error| panic!("Execution of '{}' failed: {}", is_file, error));

        ctx.output
            .lock()
            .unwrap()
            .flush()
            .expect("Failed to flush output");

        let actual = fs::read_to_string(&actual_path).expect("Failed to read actual output");

        if std::env::var("UPDATE_GOLDEN").is_ok() {
            fs::write(&expected_path, &actual).expect("Failed to write golden file");
            return;
        }

        let expected = fs::read_to_string(&expected_path).unwrap_or_else(|_| {
            panic!(
                "Golden file '{}' introuvable. Relancez avec UPDATE_GOLDEN=1 pour le générer.",
                expected_path
            )
        });

        assert_eq!(
            actual.replace("\r\n", "\n"),
            expected.replace("\r\n", "\n"),
            "La sortie de '{}' ne correspond pas au golden file '{}'",
            is_file,
            expected_path
        );
    }

    #[test]
    fn golden_test_not_operators() {
        run_golden_test("test_not_operators.is", "test_not_operators");
    }

    #[test]
    fn golden_test_control_flow() {
        run_golden_test("test_control_flow.is", "test_control_flow");
    }

    #[test]
    fn golden_test_builtins() {
        run_golden_test("test_builtins.is", "test_builtins");
    }

    #[test]
    fn golden_test_lists() {
        run_golden_test("test_lists.is", "test_lists");
    }

    #[test]
    fn golden_test_maps() {
        run_golden_test("test_maps.is", "test_maps");
    }

    #[test]
    fn golden_test_foreach() {
        run_golden_test("test_foreach.is", "test_foreach");
    }

    #[test]
    fn golden_test_range() {
        run_golden_test("test_range.is", "test_range");
    }

    #[test]
    fn golden_test_typed_functions() {
        run_golden_test("test_typed_functions.is", "test_typed_functions");
    }

    #[test]
    fn golden_test_alarms() {
        run_golden_test("test_alarms.is", "test_alarms");
    }

    #[test]
    fn golden_test_current_project_alarm_metadata() {
        let source = [
            include_str!("../../tests/fixtures/project/templates/FaceplateMotor.is"),
            include_str!("../../tests/fixtures/project/templates/FaceplatePump.is"),
            include_str!("../../tests/fixtures/project/global/faceplate_demo.is"),
            include_str!("../../tests/fixtures/project/functions/toggle_faceplate_pump.is"),
        ].join("\n");
        let mut ctx = context::Context::with_source(source.clone());
        let ast = crate::validation::parse_code(&source).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let metadata = ctx.editor_metadata();
        for (template, alarm) in [("FaceplatePump", "pompe_arretee"), ("FaceplateMotor", "survitesse")] {
            let definition = metadata.templates.iter().find(|item| item.name == template).unwrap();
            assert_eq!(definition.alarms, [alarm]);
        }
        let definition = metadata.templates.iter().find(|item| item.name == "Alarm").unwrap();
        assert_eq!(definition.fields.len(), 11);
        let pump = "faceplate_demo.pump.pompe_arretee.active";
        let motor = "faceplate_demo.pump.motor.survitesse.active";
        let active = |ctx: &context::Context, path| matches!(ctx.get_value_by_path(path), Some(crate::ast::Value::Boolean(true)));
        assert!(!active(&ctx, pump));
        assert!(!active(&ctx, motor));
        for _ in 0..3 { ctx.run_function("toggle_faceplate_pump").unwrap(); }
        assert!(active(&ctx, pump));
        assert!(active(&ctx, motor));

        let pump_template = crate::validation::parse_code(include_str!("../../tests/fixtures/project/templates/FaceplatePump.is")).unwrap();
        crate::validation::validate_and_load_code(&mut ctx, &pump_template).unwrap();
        for _ in 0..3 { ctx.run_function("toggle_faceplate_pump").unwrap(); }
        assert!(active(&ctx, motor));
        assert!(matches!(
            ctx.get_value_by_path("faceplate_demo.pump2.motor.survitesse.active"),
            Some(crate::ast::Value::Boolean(false)),
        ));
    }

    #[test]
    fn golden_test_alarm_synoptic_properties() {
        let mut ctx = context::Context::new();
        let observer = crate::rest::websocket::observer::ContextObserver::new(128);
        let mut events = observer.subscribe();
        ctx.set_websocket_observer(observer);
        load_file_for_execution(&mut ctx, "tests/test_alarms.is").unwrap();
        while events.try_recv().is_ok() {}

        let priority = "point_global.hors_plan.priority";
        assert!(ctx.bindable_variables().iter().any(|property| property.path == priority && property.field_type == "int"));
        assert!(ctx.variable_values().iter().any(|property| property.path == priority && property.value == 10));
        assert!(ctx.variable_values().iter().any(|property| property.path == "point_global.limite.priority" && property.value == 0));
        assert!(ctx.set_variable_value(priority, serde_json::json!(5)).is_err());

        let short = "point_global.hors_plan.display_label";
        let qualified = "supervision.point_global.hors_plan.display_label";
        assert!(ctx.bindable_variables().iter().any(|property| property.path == short && property.field_type == "string"));
        for path in [short, qualified] {
            assert!(ctx.variable_values().iter().any(|property| property.path == path && property.value == "Dans le plan"));
            assert!(ctx.set_variable_value(path, serde_json::json!("faux libellé")).is_err());
        }
        ctx.set_runtime_value_by_path("point_global.x", crate::ast::Value::Integer(-1)).unwrap();
        let mut changes = Vec::new();
        while let Ok(batch) = events.try_recv() {
            changes.extend(batch);
        }
        for path in [short, qualified] {
            assert!(changes.iter().any(|event| event.path == path && event.value == "Sortie du plan"));
        }
    }


    #[test]
    fn golden_test_templates_complex() {
        run_golden_test("test_templates_complex.is", "test_templates_complex");
    }

    #[test]
    fn golden_test_global_section() {
        run_golden_test("test_global_section.is", "test_global_section");
    }

    #[test]
    fn golden_test_drilldown_source() {
        run_golden_test("test_drilldown_source.is", "test_drilldown_source");
    }

    #[test]
    fn published_collection_requires_published_metadata() {
        let mut ctx = context::Context::new();
        let source_path = format!("{}/test_drilldown_source.is", startup::tests_dir());
        load_file_for_execution(&mut ctx, source_path).expect("Failed to load drill-down source");

        let Some(crate::ast::Value::List(items)) =
            ctx.get_published_collection_by_path("navigation.items")
        else {
            panic!("La collection publiée devrait être lisible");
        };
        assert_eq!(items.lock().unwrap().len(), 3);
        assert!(ctx
            .get_published_collection_by_path("navigation.draft_items")
            .is_none());
        assert_eq!(ctx.published_collection_paths(), vec!["navigation.items"]);
    }

    #[test]
    fn external_publication_stops_at_private_template_fields() {
        let source = r#"
            template Inverseur {
                attribute published value: IoBool;
                attribute published items: list<int> = [];
                alarm fault when false;
            }
            template Pump {
                attribute attribute1: Inverseur {};
                attribute published drive: Inverseur {};
            }
            global plant { pump: Pump; }
        "#;
        let ast = crate::validation::parse_code(source).unwrap();
        let mut context = crate::context::Context::with_source(source.into());
        crate::validation::load_code_full(&mut context, &ast).unwrap();
        for field in ["value.data", "items", "fault.active"] {
            let private = format!("plant.pump.attribute1.{field}");
            let public = format!("plant.pump.drive.{field}");
            assert!(context.get_value_by_path(&private).is_some());
            assert!(context.validate_external_path(&private).is_err());
            assert!(context.validate_external_path(&public).is_ok());
        }
        assert!(context.set_variable_value("plant.pump.attribute1.value.data", serde_json::json!(true)).is_err());
        assert!(context.bindable_variables().iter().all(|field| !field.path.contains(".attribute1.")));
        assert!(context.variable_values().iter().all(|field| !field.path.contains(".attribute1.")));
        assert_eq!(context.published_collection_paths(), ["pump.drive.items"]);
        assert!(context.get_published_collection_by_path("pump.attribute1.items").is_none());
        assert!(context.get_published_collection_by_path("plant.pump.drive.items").is_some());
    }

    #[test]
    fn template_attribute_initializers_are_checked_and_instantiated() {
        use crate::ast::Value;

        let source = r#"
            template DrillNode { attribute label: string = "node"; }
            template Inverseur { attribute enabled: bool = false; }
            template NavigationData {
                attribute published items: list<DrillNode> = [];
                attribute draft_items: list<DrillNode> = [];
                attribute attribute1: Inverseur {};
                attribute published override_drive: Inverseur { enabled: true };
            }
            global app { nav: NavigationData; }
        "#;
        let ast = crate::validation::parse_code(source).unwrap();
        let mut ctx = crate::context::Context::with_source(source.into());
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        for field in ["items", "draft_items"] {
            let Some(Value::List(items)) = ctx.get_value_by_path(&format!("app.nav.{field}")) else {
                panic!("Expected an initialized list for {field}");
            };
            assert!(items.lock().unwrap().is_empty());
        }
        assert!(matches!(ctx.get_value_by_path("nav.attribute1.enabled"), Some(Value::Boolean(false))));
        assert!(matches!(ctx.get_value_by_path("nav.override_drive.enabled"), Some(Value::Boolean(true))));

        for (initializer, expected, actual) in [
            ("Inverseur = 5", "Inverseur", "int"),
            ("Inverseur = []", "Inverseur", "list"),
            ("list<DrillNode> = [5]", "DrillNode", "int"),
        ] {
            let source = format!("template Invalid {{ attribute field: {initializer}; }}");
            let ast = crate::validation::parse_code(&source).unwrap();
            let error = crate::validation::validate_code(&ctx, &ast).unwrap_err();
            assert!(error.message().contains(&format!("attendu {expected} mais obtenu {actual}")));
        }
        let unknown = crate::validation::parse_code("template Invalid { attribute field: Inverseur { missing: 5 }; }").unwrap();
        let error = crate::validation::validate_code(&ctx, &unknown).unwrap_err();
        assert!(error.message().contains("missing"));
    }

    #[test]
    fn runtime_visitor_preserves_published_collection_declaration() {
        use crate::visitors::visitor::StatementAcceptor;

        let source_path = format!("{}/test_drilldown_source.is", startup::tests_dir());
        let source = fs::read_to_string(source_path).expect("Failed to read drill-down source");
        let ast =
            crate::validation::parse_code(&source).expect("Failed to parse drill-down source");
        let mut visitor = crate::visitors::runtime_visitor::RuntimeVisitor::new();
        for statement in &ast {
            statement.accept(&mut visitor);
        }

        let regenerated = visitor.get_output();
        assert!(regenerated.contains("attribute published items: list<DrillNode>"));
        assert!(regenerated.contains("new DrillNode {"));
        assert!(regenerated.contains("navigation: NavigationData {\n        items: ["));
        crate::validation::parse_code(regenerated).expect("Regenerated DSL must remain parseable");
    }

    #[test]
    fn golden_test_spawn_join() {
        run_golden_test("test_spawn_join.is", "test_spawn_join");
    }

    #[test]
    fn golden_test_statescheduler_boundaries() {
        run_golden_test(
            "test_statescheduler_boundaries.is",
            "test_statescheduler_boundaries",
        );
    }

    #[test]
    fn golden_test_statescheduler_exception_priority() {
        run_golden_test(
            "test_statescheduler_exception_priority.is",
            "test_statescheduler_exception_priority",
        );
    }

    #[test]
    fn golden_test_statescheduler_exception_calendar() {
        run_golden_test(
            "test_statescheduler_exception_calendar.is",
            "test_statescheduler_exception_calendar",
        );
    }

    #[test]
    fn golden_test_statescheduler_exception_period() {
        run_golden_test(
            "test_statescheduler_exception_period.is",
            "test_statescheduler_exception_period",
        );
    }

    #[test]
    fn golden_test_statescheduler_holidays() {
        run_golden_test(
            "test_statescheduler_holidays.is",
            "test_statescheduler_holidays",
        );
    }
}
