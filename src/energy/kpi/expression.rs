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
//! Compilation et evaluation des formules avec le parseur meval.
//! Les variables autorisees sont explicites et les resultats doivent etre finis.

use std::collections::HashMap;

/// Parse la formule et vérifie que ses variables peuvent être liées aux noms fournis.
/// Les fonctions et constantes standards de meval restent accessibles.
/// La limite de 2048 porte sur les octets UTF-8 ; cette étape ne garantit pas
/// qu'une évaluation numérique sera finie (par exemple une division par zéro).
pub(super) fn compile(formula: &str, variables: &[&str]) -> Result<meval::Expr, String> {
    if formula.is_empty() || formula.len() > 2048 {
        return Err("La formule doit contenir entre 1 et 2048 caracteres".into());
    }
    let parsed = formula
        .parse::<meval::Expr>()
        .map_err(|err| err.to_string())?;
    let _bound = parsed
        .clone()
        .bindn(variables)
        .map_err(|err| err.to_string())?;
    Ok(parsed)
}

/// Évalue avec les sources nommées, sans accès au contexte ni à Historian.
/// Refuse toute entrée non finie, même inutilisée par la formule, ainsi qu'un
/// résultat NaN ou infini : une erreur numérique ne devient jamais une valeur zéro.
pub(super) fn evaluate(formula: &str, values: &HashMap<String, f64>) -> Result<f64, String> {
    if values.values().any(|value| !value.is_finite()) {
        return Err("Une source est non finie".into());
    }
    let variables: Vec<&str> = values.keys().map(String::as_str).collect();
    let result = compile(formula, &variables)?
        .eval_with_context((values, meval::Context::new()))
        .map_err(|err| err.to_string())?;
    if !result.is_finite() {
        return Err("Resultat indisponible : division par zero ou domaine invalide".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_ratio_and_invalid_results() {
        let mut values = HashMap::from([("energie".into(), 120.0), ("production".into(), 40.0)]);
        assert_eq!(evaluate("energie / production", &values).unwrap(), 3.0);
        values.insert("production".into(), 0.0);
        assert!(evaluate("energie / production", &values).is_err());
        assert!(evaluate("inconnue + 1", &values).is_err());
        assert!(evaluate("sqrt(-1)", &values).is_err());
    }
}
