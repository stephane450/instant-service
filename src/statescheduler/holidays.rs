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
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Représentation d'une entrée de jour férié
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HolidayEntry {
    /// Date complète (fixe à une année)
    FixedDate { date: NaiveDate },
    /// Période inclusive, éventuellement ouverte à chaque extrémité.
    DateRange {
        start: Option<NaiveDate>,
        end: Option<NaiveDate>,
    },
    /// Jour de la semaine dans une tranche de sept jours du mois.
    MonthWeek { month: u8, week: u8, weekday: u8 },
    /// Motif de date. 255 signifie « indifférent ». 13/14 désignent les mois
    /// impairs/pairs ; 32/33/34, le dernier jour et les jours impairs/pairs.
    DatePattern {
        year: Option<i32>,
        month: u8,
        day: u8,
        weekday: u8,
    },
    /// Répétition annuelle (même jour/mois chaque année)
    Annual { month: u32, day: u32 },
    /// Répétition hebdomadaire (tous les X weekday)
    Weekly { weekday: u32 }, // 0 = Monday .. 6 = Sunday
    /// Nth weekday of month (nth can be 1..5 or -1 for last). If month is None, applies to every month.
    NthWeekday {
        nth: i8,
        weekday: u32,
        month: Option<u32>,
    },
}

/// Collection de jours fériés/non travaillés
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Holidays {
    pub name: String,
    #[serde(default)]
    pub entries: Vec<HolidayEntry>,
}

impl Default for Holidays {
    fn default() -> Self {
        Self {
            name: String::new(),
            entries: Vec::new(),
        }
    }
}

impl Holidays {
    /// Crée une nouvelle instance avec un nom
    pub fn new(name: String) -> Self {
        Self {
            name,
            entries: Vec::new(),
        }
    }

    /// Sauvegarde les holidays dans un fichier JSON (config/schedulers/nom.json)
    pub fn save(&self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err(
                "Impossible de sauvegarder: le nom de l'instance Holidays est vide".to_string(),
            );
        }
        let filepath = crate::config_paths::find_scheduler_file_str(&format!("{}.json", self.name));
        self.save_to_file(&filepath)
    }

    /// Sauvegarde les holidays dans un fichier spécifique
    pub fn save_to_file(&self, filepath: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Erreur de sérialisation JSON des holidays: {}", e))?;

        if let Some(parent) = std::path::Path::new(filepath).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Erreur de création du dossier '{}': {}",
                        parent.display(),
                        e
                    )
                })?;
            }
        }

        std::fs::write(filepath, json)
            .map_err(|e| format!("Erreur d'écriture du fichier '{}': {}", filepath, e))?;

        Ok(())
    }

    /// Charge les holidays depuis un fichier JSON
    pub fn load_from_file(filepath: &str) -> Result<Self, String> {
        let content = std::fs::read_to_string(filepath)
            .map_err(|e| format!("Erreur de lecture du fichier '{}': {}", filepath, e))?;
        // First try to parse the new format (with entries)
        if let Ok(holidays) = serde_json::from_str::<Holidays>(&content) {
            return Ok(holidays);
        }

        // Fallback: legacy format was { name: string, dates: ["YYYY-MM-DD", ...] }
        #[derive(Deserialize)]
        struct LegacyHolidays {
            name: String,
            dates: Vec<String>,
        }

        let legacy: LegacyHolidays = serde_json::from_str(&content).map_err(|e| {
            format!(
                "Erreur de parsing JSON (nouveau et ancien format invalides): {}",
                e
            )
        })?;

        let mut entries = Vec::new();
        for ds in legacy.dates {
            if let Ok(d) = NaiveDate::parse_from_str(&ds, "%Y-%m-%d") {
                entries.push(HolidayEntry::FixedDate { date: d });
            }
        }

        Ok(Holidays {
            name: legacy.name,
            entries,
        })
    }
}

impl Holidays {
    /// Vérifie une date sans développer l'année entière à chaque calcul du planning.
    pub fn contains(&self, date: NaiveDate) -> bool {
        self.entries.iter().any(|entry| match *entry {
            HolidayEntry::FixedDate { date: fixed } => date == fixed,
            HolidayEntry::Annual { month, day } => date.month() == month && date.day() == day,
            HolidayEntry::Weekly { weekday } => date.weekday().num_days_from_monday() == weekday,
            HolidayEntry::NthWeekday {
                nth,
                weekday,
                month,
            } => {
                let matches_week = match nth {
                    -1 => date
                        .checked_add_days(chrono::Days::new(7))
                        .is_none_or(|next| next.month() != date.month()),
                    1..=5 => (date.day() - 1) / 7 + 1 == nth as u32,
                    _ => false,
                };
                matches_week
                    && month.is_none_or(|month| date.month() == month)
                    && date.weekday().num_days_from_monday() == weekday
            }
            _ => entry.matches_pattern(date),
        })
    }

    /// Développe les entrées pour un affichage sur une année entière.
    pub fn expand_for_year(&self, year: i32) -> HashSet<NaiveDate> {
        NaiveDate::from_ymd_opt(year, 1, 1)
            .into_iter()
            .flat_map(|date| date.iter_days())
            .take_while(|date| date.year() == year)
            .filter(|&date| self.contains(date))
            .collect()
    }
}

impl HolidayEntry {
    /// Évalue les motifs calendaires indépendamment de la provenance du calendrier.
    fn matches_pattern(&self, date: NaiveDate) -> bool {
        let days_to_end = || {
            date.iter_days()
                .skip(1)
                .take_while(|day| day.month() == date.month())
                .count()
        };
        let matches_month = |month: u8| match month {
            13 => date.month() % 2 == 1,
            14 => date.month() % 2 == 0,
            255 => true,
            value => date.month() == u32::from(value),
        };
        let matches_weekday = |weekday: u8| {
            weekday == 255 || date.weekday().number_from_monday() == u32::from(weekday)
        };
        match *self {
            Self::DateRange { start, end } => {
                start.is_none_or(|start| date >= start) && end.is_none_or(|end| date <= end)
            }
            Self::MonthWeek {
                month,
                week,
                weekday,
            } => {
                matches_month(month)
                    && matches_weekday(weekday)
                    && match week {
                        1..=5 => (date.day() - 1) / 7 + 1 == u32::from(week),
                        6..=9 => days_to_end() / 7 == usize::from(week - 6),
                        255 => true,
                        _ => false,
                    }
            }
            Self::DatePattern {
                year,
                month,
                day,
                weekday,
            } => {
                year.is_none_or(|year| year == date.year())
                    && matches_month(month)
                    && matches_weekday(weekday)
                    && match day {
                        32 => days_to_end() == 0,
                        33 => date.day() % 2 == 1,
                        34 => date.day() % 2 == 0,
                        255 => true,
                        value => date.day() == u32::from(value),
                    }
            }
            _ => false,
        }
    }
}
