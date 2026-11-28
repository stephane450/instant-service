//! Conversion d'une puissance ou d'un débit intégré en heures vers une quantité.
//! Une conversion entre familles exige un facteur explicite et produit un avertissement.

use super::{EnergyMeter, MeterKind};

// Facteur vers l'unité de base de la famille, après une heure à valeur constante.
const INPUTS: &[(&str, &str, f64, &str)] = &[
    ("W", "energy", 1.0, "kWh"),
    ("kW", "energy", 1000.0, "kWh"),
    ("MW", "energy", 1_000_000.0, "MWh"),
    ("L/s", "volume", 3.6, "L"),
    ("L/min", "volume", 0.06, "L"),
    ("L/h", "volume", 0.001, "L"),
    ("m³/s", "volume", 3600.0, "m³"),
    ("m³/min", "volume", 60.0, "m³"),
    ("m³/h", "volume", 1.0, "m³"),
    ("Nm³/s", "normal_volume", 3600.0, "Nm³"),
    ("Nm³/min", "normal_volume", 60.0, "Nm³"),
    ("Nm³/h", "normal_volume", 1.0, "Nm³"),
    ("kg/s", "mass", 3600.0, "kg"),
    ("kg/min", "mass", 60.0, "kg"),
    ("kg/h", "mass", 1.0, "kg"),
    ("t/s", "mass", 3_600_000.0, "t"),
    ("t/min", "mass", 60_000.0, "t"),
    ("t/h", "mass", 1000.0, "t"),
];
const OUTPUTS: &[(&str, &str, f64)] = &[
    ("Wh", "energy", 1.0),
    ("kWh", "energy", 1000.0),
    ("MWh", "energy", 1_000_000.0),
    ("J", "energy", 1.0 / 3600.0),
    ("kJ", "energy", 1.0 / 3.6),
    ("MJ", "energy", 1000.0 / 3.6),
    ("GJ", "energy", 1_000_000.0 / 3.6),
    ("L", "volume", 0.001),
    ("m³", "volume", 1.0),
    ("Nm³", "normal_volume", 1.0),
    ("kg", "mass", 1.0),
    ("t", "mass", 1000.0),
];

#[derive(serde::Serialize)]
pub struct Conversion {
    pub input_unit: &'static str,
    pub output_unit: &'static str,
    pub factor: f64,
    pub default_output: bool,
}

/// Catalogue utilisé aussi par l'éditeur : une seule définition des facteurs.
pub fn catalogue() -> Vec<Conversion> {
    INPUTS
        .iter()
        .flat_map(|&(input, family, scale, default)| {
            OUTPUTS
                .iter()
                .filter_map(move |&(output, target_family, target_scale)| {
                    (family == target_family).then_some(Conversion {
                        input_unit: input,
                        output_unit: output,
                        factor: scale / target_scale,
                        default_output: output == default,
                    })
                })
        })
        .collect()
}

pub fn conversion_warning(input: &str, output: &str) -> Option<String> {
    let source = INPUTS.iter().find(|row| row.0 == input)?;
    let target = OUTPUTS.iter().find(|row| row.0 == output)?;
    (source.1 != target.1).then(|| format!(
        "Unités de familles différentes : {input} → {output}. Vérifiez la signification du facteur personnalisé."
    ))
}

pub fn factor(input: &str, output: &str, custom: Option<f64>) -> Result<f64, String> {
    if input.trim().is_empty() || output.trim().is_empty() {
        return Err("Les unités mesurée et de résultat sont requises".into());
    }
    let source = INPUTS.iter().find(|row| row.0 == input);
    let target = OUTPUTS.iter().find(|row| row.0 == output);
    if let (Some(source), Some(target)) = (source, target) {
        if source.1 == target.1 {
            return match custom {
                None => Ok(source.2 / target.2),
                Some(value) if value.is_finite() && value > 0.0 => Ok(value),
                _ => Err("Le facteur doit être fini et strictement positif".into()),
            };
        }
    }
    custom.filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| format!("Conversion inconnue : {input} → {output}. Un facteur fini strictement positif est requis (par heure)."))
}

impl EnergyMeter {
    /// Facteur appliqué à l'intégrale en heures ; jamais aux relevés instantanés.
    pub fn integration_factor(&self) -> Result<f64, String> {
        match &self.kind {
            MeterKind::Power {
                input_unit,
                integration_factor,
                ..
            } => factor(input_unit, &self.unit, *integration_factor),
            _ => Ok(1.0),
        }
    }

    pub fn measured_unit(&self) -> &str {
        match &self.kind {
            MeterKind::Power { input_unit, .. } => input_unit,
            _ => &self.unit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_configuration_requires_an_explicit_measured_unit() {
        assert!(serde_json::from_value::<EnergyMeter>(serde_json::json!({
            "id":"flow", "name":"Flow", "unit":"kWh",
            "kind":{"Power":{"context_path":"flow"}}
        }))
        .is_err());
    }
    #[test]
    fn automatic_energy_volume_mass_and_normal_volume() {
        for (input, output, expected) in [
            ("W", "kWh", 0.001),
            ("MW", "kWh", 1000.0),
            ("kW", "MJ", 3.6),
            ("W", "J", 3600.0),
            ("L/min", "m³", 0.06),
            ("L/s", "L", 3600.0),
            ("m³/s", "L", 3_600_000.0),
            ("kg/s", "t", 3.6),
            ("Nm³/min", "Nm³", 60.0),
        ] {
            assert!((factor(input, output, None).unwrap() - expected).abs() < 1e-9);
        }
    }
    #[test]
    fn accepts_cross_family_factors_with_warnings_and_rejects_invalid_factors() {
        for (input, output) in [("kg/h", "m³"), ("m³/h", "Nm³"), ("kW", "kg")] {
            assert!(factor(input, output, None).is_err());
            assert_eq!(factor(input, output, Some(1.0)).unwrap(), 1.0);
            assert!(conversion_warning(input, output).is_some());
        }
        assert!(conversion_warning("kW", "kWh").is_none());
        assert_eq!(factor("kW", "kWh", Some(2.0)).unwrap(), 2.0);
        assert!(factor("kw", "kWh", None).is_err());
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(factor("custom/s", "custom", Some(invalid)).is_err());
            assert!(factor("kW", "kWh", Some(invalid)).is_err());
        }
        assert_eq!(factor("custom/s", "custom", Some(3600.0)).unwrap(), 3600.0);
    }
}
