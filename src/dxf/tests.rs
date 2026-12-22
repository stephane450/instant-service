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

//! Tests du domaine DXF sur des dessins synthétiques écrits à la main.

use super::cache::{Kind, NO_BLOCK};
use super::{pick, read, render, Drawing, Frame, ReadError, Recipe};

/// Assemble un DXF ASCII à partir de couples (code, valeur).
fn dxf(pairs: &[(i32, &str)]) -> String {
    let mut out = String::new();
    for (code, value) in pairs {
        out.push_str(&format!("{code}\n{value}\n"));
    }
    out
}

fn line(layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(i32, String)> {
    vec![
        (0, "LINE".into()),
        (8, layer.into()),
        (10, x0.to_string()),
        (20, y0.to_string()),
        (11, x1.to_string()),
        (21, y1.to_string()),
    ]
}

/// Plan type : deux calques, un bloc « PORTE » inséré deux fois, un texte et une hachure.
fn sample() -> String {
    let mut pairs: Vec<(i32, String)> = vec![
        (0, "SECTION".into()),
        (2, "HEADER".into()),
        (9, "$ACADVER".into()),
        (1, "AC1027".into()),
        (9, "$INSUNITS".into()),
        (70, "4".into()),
        (0, "ENDSEC".into()),
        (0, "SECTION".into()),
        (2, "TABLES".into()),
        (0, "TABLE".into()),
        (2, "LAYER".into()),
        (0, "LAYER".into()),
        (2, "MURS".into()),
        (62, "1".into()),
        (70, "0".into()),
        (0, "LAYER".into()),
        (2, "COTES".into()),
        (62, "-3".into()),
        (70, "0".into()),
        (0, "ENDTAB".into()),
        (0, "ENDSEC".into()),
        (0, "SECTION".into()),
        (2, "BLOCKS".into()),
        (0, "BLOCK".into()),
        (2, "PORTE".into()),
        (10, "0".into()),
        (20, "0".into()),
    ];
    // Contenu du bloc sur le calque « 0 » : il prendra le calque de l'insertion.
    pairs.extend(line("0", 0.0, 0.0, 10.0, 0.0));
    pairs.extend([(0, "ENDBLK".into()), (0, "ENDSEC".into()), (0, "SECTION".into()), (2, "ENTITIES".into())]);
    pairs.extend(line("MURS", 0.0, 0.0, 1000.0, 0.0));
    pairs.extend(line("MURS", 1000.0, 0.0, 1000.0, 500.0));
    pairs.extend(line("COTES", 0.0, -50.0, 1000.0, -50.0));
    for x in ["100", "600"] {
        pairs.extend([
            (0, "INSERT".into()),
            (8, "MURS".into()),
            (2, "PORTE".into()),
            (10, x.into()),
            (20, "200".into()),
        ]);
    }
    pairs.extend([
        (0, "TEXT".into()),
        (8, "MURS".into()),
        (10, "500".into()),
        (20, "250".into()),
        (40, "50".into()),
        (1, "Local <technique> & cie".into()),
    ]);
    pairs.extend([
        (0, "HATCH".into()),
        (8, "MURS".into()),
        (70, "1".into()),
        (91, "1".into()),
        (92, "2".into()),
        (72, "0".into()),
        (73, "1".into()),
        (93, "4".into()),
        (10, "800".into()),
        (20, "300".into()),
        (10, "900".into()),
        (20, "300".into()),
        (10, "900".into()),
        (20, "400".into()),
        (10, "800".into()),
        (20, "400".into()),
    ]);
    pairs.extend([(0, "ENDSEC".into()), (0, "EOF".into())]);
    let borrowed: Vec<(i32, &str)> = pairs.iter().map(|(c, v)| (*c, v.as_str())).collect();
    dxf(&borrowed)
}

fn drawing() -> Drawing {
    read(sample().as_bytes()).expect("lecture du dessin synthétique")
}

fn recipe(drawing: &Drawing) -> Recipe {
    Recipe::for_drawing(drawing, "plan.dxf")
}

#[test]
fn reads_layers_blocks_and_entities() {
    let d = drawing();
    assert_eq!(d.version, "AC1027");
    assert_eq!(d.units, "mm");
    let murs = d.cache.layer_named("MURS").unwrap();
    // Le contenu du bloc, sur le calque « 0 », rejoint le calque de l'insertion.
    let in_block: Vec<_> = d.cache.prims.iter().filter(|p| p.block != NO_BLOCK).collect();
    assert_eq!(in_block.len(), 2);
    assert!(in_block.iter().all(|p| p.layer == murs));
    let porte = d.cache.block_named("PORTE").unwrap();
    assert_eq!(d.cache.block_instances[porte as usize], 2);
    assert_eq!(d.cache.texts.len(), 1);
    assert!(d.cache.prims.iter().any(|p| p.kind == Kind::Fill));
    // Une couleur négative marque un calque éteint, que la recette initiale masque.
    let cotes = &d.cache.layers[d.cache.layer_named("COTES").unwrap() as usize];
    assert!(cotes.off);
    assert_eq!(recipe(&d).hidden_layers, vec!["COTES".to_string()]);
}

#[test]
fn rejects_binary_and_foreign_files() {
    assert!(matches!(read(&b"AutoCAD Binary DXF\r\n\x1a\0"[..]), Err(ReadError::Binary)));
    assert!(matches!(read(&b"<html>pas un plan</html>\n"[..]), Err(ReadError::NotDxf)));
    assert!(matches!(read(&b""[..]), Err(ReadError::NotDxf)));
}

#[test]
fn renders_a_compact_escaped_svg() {
    let d = drawing();
    let rendered = render(&d, &recipe(&d));
    assert!(rendered.svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(rendered.svg.trim_end().ends_with("</svg>"));
    assert!(rendered.svg.contains("Local &lt;technique&gt; &amp; cie"));
    // Les deux murs se suivent avec la même couleur : un seul chemin de traits rouges.
    assert_eq!(rendered.svg.matches("stroke=\"#ff0000\"").count(), 1);
    // L'aplat a son propre groupe pair-impair.
    assert!(rendered.svg.contains("fill-rule=\"evenodd\""));
    assert_eq!(rendered.texts, 1);
    // 2 murs + 2 portes + 1 hachure ; la cote est sur un calque éteint.
    assert_eq!(rendered.primitives, 5);
    assert!((rendered.width - 3000.0).abs() < 1e-9);
    assert!(rendered.height > 0.0 && rendered.height < rendered.width);
}

#[test]
fn text_filter_survives_recipe_round_trip_and_preserves_geometry() {
    let d = drawing();
    let mut r: Recipe = serde_json::from_str("{}").unwrap();
    let original = render(&d, &r);
    assert_eq!(original.texts, 1);
    let mut filter = serde_json::json!({"enabled": true, "include": ["CTA*"]});
    r.text_filter = serde_json::from_value(filter.clone()).unwrap();
    assert_eq!(render(&d, &r).texts, 0);
    filter["include"] = serde_json::json!(["CTA*", "local*"]);
    r.text_filter = serde_json::from_value(filter.clone()).unwrap();
    assert_eq!(render(&d, &r).texts, 1);
    filter["exclude"] = serde_json::json!(["*<technique>*"]);
    r.text_filter = serde_json::from_value(filter.clone()).unwrap();
    let saved = serde_json::to_value(&r).unwrap();
    assert_eq!(saved["textFilter"]["exclude"], filter["exclude"]);
    let replay = render(&d, &serde_json::from_value(saved).unwrap());
    assert_eq!(replay.texts, 0);
    assert_eq!(replay.primitives, original.primitives);
    filter["enabled"] = false.into();
    r.text_filter = serde_json::from_value(filter).unwrap();
    assert_eq!(render(&d, &r).svg, original.svg);
}

#[test]
fn hiding_layers_blocks_and_types_removes_them() {
    let d = drawing();
    let base = recipe(&d);
    let all = render(&d, &base).primitives;

    let without_doors = Recipe { hidden_blocks: vec!["PORTE".into()], ..base.clone() };
    assert_eq!(render(&d, &without_doors).primitives, all - 2);

    let without_hatches = Recipe { hidden_types: vec!["HATCH".into()], ..base.clone() };
    let rendered = render(&d, &without_hatches);
    assert_eq!(rendered.primitives, all - 1);
    assert!(!rendered.svg.contains("evenodd"));

    let only_dims = Recipe { hidden_layers: vec!["MURS".into()], ..base.clone() };
    let rendered = render(&d, &only_dims);
    assert_eq!(rendered.primitives, 1);
    assert_eq!(rendered.texts, 0);
}

#[test]
fn reports_names_missing_from_a_new_revision() {
    let d = drawing();
    let old = Recipe { hidden_layers: vec!["ANCIEN".into()], hidden_blocks: vec!["DISPARU".into()], ..recipe(&d) };
    let rendered = render(&d, &old);
    assert_eq!(rendered.missing_layers, vec!["ANCIEN".to_string()]);
    assert_eq!(rendered.missing_blocks, vec!["DISPARU".to_string()]);
}

#[test]
fn a_fixed_frame_keeps_the_layout_stable() {
    let d = drawing();
    let base = recipe(&d);
    let auto = render(&d, &base).frame.unwrap();
    // Le cadre automatique englobe le dessin avec une marge.
    assert!(auto.x0 < 0.0 && auto.x1 > 1000.0 && auto.y1 > 500.0);

    let fixed = Recipe { frame: Some(auto), ..base.clone() };
    let reduced = Recipe { hidden_types: vec!["HATCH".into(), "TEXT".into(), "INSERT".into()], ..fixed.clone() };
    assert_eq!(render(&d, &reduced).frame, Some(auto));
    assert!((render(&d, &reduced).height - render(&d, &fixed).height).abs() < 1e-9);

    // Un cadre resserré exclut ce qui est entièrement dehors.
    let zoom = Recipe { frame: Some(Frame { x0: 950.0, y0: 100.0, x1: 1100.0, y1: 450.0 }), ..base };
    assert_eq!(render(&d, &zoom).primitives, 1);
}

#[test]
fn layer_colors_are_substituted_and_kept_in_the_recipe() {
    let d = drawing();
    let mut recipe = recipe(&d);
    recipe.layer_colors.insert("MURS".into(), "#0055aa".into());
    recipe.layer_colors.insert("DISPARU".into(), "#00ff00".into());
    recipe.layer_colors.insert("COTES".into(), "pas une couleur".into());
    let recipe = recipe.sanitized();
    // Une couleur illisible est écartée ; un calque absent est signalé.
    assert!(!recipe.layer_colors.contains_key("COTES"));
    let rendered = render(&d, &recipe);
    assert!(!rendered.svg.contains("#ff0000"));
    // Traits, aplat et texte du calque, y compris le contenu des blocs posés dessus.
    assert!(rendered.svg.contains("stroke=\"#0055aa\""));
    assert!(rendered.svg.contains("<g fill=\"#0055aa\""));
    assert!(rendered.svg.contains("fill=\"#0055aa\">Local"));
    assert_eq!(rendered.missing_layers, vec!["DISPARU".to_string()]);

    let json = serde_json::to_value(&recipe).unwrap();
    assert_eq!(json["layerColors"]["MURS"], "#0055aa");
    assert_eq!(serde_json::from_value::<Recipe>(json).unwrap(), recipe);
}

#[test]
fn nothing_visible_gives_an_empty_svg() {
    let d = drawing();
    let none = Recipe { hidden_layers: vec!["MURS".into(), "COTES".into()], ..recipe(&d) };
    let rendered = render(&d, &none);
    assert!(rendered.frame.is_none());
    assert_eq!(rendered.primitives, 0);
    assert!(rendered.svg.starts_with("<svg"));
}

#[test]
fn pick_finds_the_block_layer_and_type_under_the_cursor() {
    let d = drawing();
    let base = recipe(&d);
    let frame = render(&d, &base).frame.unwrap();
    let rendered = render(&d, &Recipe { frame: Some(frame), ..base.clone() });
    let scale = rendered.width / (frame.x1 - frame.x0);
    let to_view = |x: f64, y: f64| [(x - frame.x0) * scale, (frame.y1 - y) * scale];

    // Sur la porte insérée en (600, 200).
    let picked = pick(&d, &base, to_view(605.0, 200.0), 4.0).unwrap();
    assert_eq!(picked.layer, "MURS");
    assert_eq!(picked.block.as_deref(), Some("PORTE"));
    assert_eq!(picked.kind, "LINE");

    // Sur le mur de droite, hors de tout bloc.
    let picked = pick(&d, &base, to_view(1000.0, 100.0), 4.0).unwrap();
    assert_eq!(picked.block, None);

    // Au cœur de la hachure, loin de tout trait : c'est l'aplat qui est désigné.
    let picked = pick(&d, &base, to_view(850.0, 350.0), 4.0).unwrap();
    assert_eq!(picked.kind, "HATCH");

    // Dans le vide.
    assert!(pick(&d, &base, to_view(300.0, 450.0), 4.0).is_none());
}

#[test]
fn recipe_survives_a_json_round_trip_and_is_sanitized() {
    let d = drawing();
    let recipe = Recipe { frame: Some(Frame { x0: 0.0, y0: 0.0, x1: 10.0, y1: 5.0 }), ..recipe(&d) };
    let json = serde_json::to_value(&recipe).unwrap();
    assert!(json.get("hiddenLayers").is_some() && json.get("knownLayers").is_some());
    assert_eq!(serde_json::from_value::<Recipe>(json).unwrap(), recipe);

    // Une recette partielle ou incohérente venue du navigateur est ramenée à des valeurs sûres.
    let hostile: Recipe = serde_json::from_value(serde_json::json!({
        "width": 1e9, "strokeWidth": -1, "background": "rouge",
        "frame": { "x0": 10, "y0": 0, "x1": 0, "y1": 5 }
    }))
    .unwrap();
    let safe = hostile.sanitized();
    assert_eq!(safe.width, 20_000.0);
    assert_eq!(safe.stroke_width, 0.05);
    assert_eq!(safe.background, "#ffffff");
    assert!(safe.frame.is_none());
    assert_eq!(safe.hidden_types, vec!["POINT".to_string()]);
}

/// Mesure sur un plan réel, désigné par la variable `DXF_TEST_PLAN` : les plans d'architecte
/// appartiennent à leurs auteurs et ne sont pas versionnés, ni même nommés dans le code.
///
/// `DXF_TEST_PLAN=<chemin du .dxf> cargo test --release --bin instant-service dxf::tests::real_plan -- --ignored --nocapture`
#[test]
#[ignore]
fn real_plan() {
    let path = std::env::var_os("DXF_TEST_PLAN").expect("DXF_TEST_PLAN doit désigner un fichier DXF");
    let start = std::time::Instant::now();
    let file = std::fs::File::open(&path).expect("plan de test introuvable");
    let d = read(std::io::BufReader::with_capacity(1 << 20, file)).expect("lecture");
    println!(
        "lecture {:.2} s : {} primitives, {} sommets, {} textes, cache {:.1} Mo, ignorés {:?}",
        start.elapsed().as_secs_f64(),
        d.cache.prims.len(),
        d.cache.points.len(),
        d.cache.texts.len(),
        d.cache.bytes() as f64 / 1048576.0,
        d.report.ignored
    );
    let base = recipe(&d);
    for (name, recipe) in [
        ("tout", base.clone()),
        ("sans hachures ni cotes", Recipe { hidden_types: vec!["POINT".into(), "HATCH".into(), "DIMENSION".into()], ..base.clone() }),
    ] {
        let start = std::time::Instant::now();
        let rendered = render(&d, &recipe);
        println!(
            "rendu {name} : {:.0} ms, {} primitives, {} textes, {:.2} Mo, {:.0}×{:.0}",
            start.elapsed().as_secs_f64() * 1000.0,
            rendered.primitives,
            rendered.texts,
            rendered.svg.len() as f64 / 1048576.0,
            rendered.width,
            rendered.height
        );
        assert!(rendered.primitives > 0);
        // Pour examiner le résultat : DXF_SVG_OUT=<dossier> cargo test … -- --ignored
        if let Ok(dir) = std::env::var("DXF_SVG_OUT") {
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.svg")), &rendered.svg).unwrap();
        }
    }
    let start = std::time::Instant::now();
    let picked = pick(&d, &base, [1500.0, 1000.0], 5.0);
    println!("désignation {:.0} ms : {picked:?}", start.elapsed().as_secs_f64() * 1000.0);
}
