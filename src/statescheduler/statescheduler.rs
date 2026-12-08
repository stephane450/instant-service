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
use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use crate::lock::Mutex;

use super::{
    exceptions::{self, EffectivePeriod, ScheduleException},
    holidays::Holidays,
};

/// Jour de la semaine
#[repr(i8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WeekDay {
    Monday = 0,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// Heure de la journée, ordonnée du début à la fin de journée.
/// Les champs sous la minute sont omis à zéro pour conserver le format des anciens fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub second: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hundredth: u8,
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

impl TimeOfDay {
    pub const MIDNIGHT: Self = Self {
        hour: 0,
        minute: 0,
        second: 0,
        hundredth: 0,
    };
    /// Borne de fin exclusive, distincte du minuit qui ouvre la journée.
    pub const END_OF_DAY: Self = Self {
        hour: 24,
        ..Self::MIDNIGHT
    };

    pub fn new(hour: u8, minute: u8) -> Self {
        let time = Self {
            hour,
            minute,
            ..Self::MIDNIGHT
        };
        assert!(time.is_valid(), "Invalid TimeOfDay");
        time
    }

    pub(crate) fn is_valid(self) -> bool {
        self == Self::END_OF_DAY
            || (self.hour < 24 && self.minute < 60 && self.second < 60 && self.hundredth < 100)
    }

    // À la lecture de l’horloge, tronquer au centième courant sans avancer la transition.
    fn from_naive(time: NaiveTime) -> Self {
        Self {
            hour: time.hour() as u8,
            minute: time.minute() as u8,
            second: time.second() as u8,
            hundredth: (time.nanosecond() / 10_000_000) as u8,
        }
    }

    /// Lit une heure au format HH:MM ou HH:MM:SS avec une fraction au centième.
    pub fn parse(text: &str) -> Result<Self, String> {
        if matches!(text, "24:00" | "24:00:00" | "24:00:00.0" | "24:00:00.00") {
            return Ok(Self::END_OF_DAY);
        }
        let time = NaiveTime::parse_from_str(text, "%H:%M:%S%.f")
            .or_else(|_| NaiveTime::parse_from_str(text, "%H:%M"))
            .map_err(|_| format!("Heure invalide : {text}"))?;
        if time.nanosecond() >= 1_000_000_000 || time.nanosecond() % 10_000_000 != 0 {
            return Err(format!(
                "Heure invalide à la précision du centième : {text}"
            ));
        }
        Ok(Self::from_naive(time))
    }

    fn to_naive(self) -> Option<NaiveTime> {
        if !self.is_valid() {
            return None;
        }
        NaiveTime::from_hms_milli_opt(
            self.hour.into(),
            self.minute.into(),
            self.second.into(),
            u32::from(self.hundredth) * 10,
        )
    }
}

impl std::fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)?;
        if self.second != 0 || self.hundredth != 0 {
            write!(f, ":{:02}.{:02}", self.second, self.hundredth)?;
        }
        Ok(())
    }
}

/// Définition d'un état (valeur, nom, couleur)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateDefinition {
    pub value: i32,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub is_default: bool,
}

/// Intervalle horaire associé à un état
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateInterval {
    pub day: WeekDay,
    pub start: TimeOfDay,
    pub end: TimeOfDay,
    pub state: i32,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
}

/// Transition importée, avec la précision horaire de l'équipement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeeklyTransition {
    pub time: String,
    pub state: Option<i32>,
}

/// Image en lecture seule du planning externe, avec l'état calculé par l'équipement.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedWeeklySchedule {
    #[serde(skip)]
    pub(crate) owner: u64,
    pub active: Option<i32>,
    pub weekly_supported: bool,
    #[serde(skip)]
    pub(crate) observed_at: chrono::DateTime<chrono::Local>,
    pub comparison: Option<ScheduleComparison>,
    pub default: Option<i32>,
    /// Du lundi au dimanche.
    pub weekly: Vec<Vec<WeeklyTransition>>,
}

/// Comparaison du résultat distant et du calcul local à l'heure du relevé.
#[derive(Debug, Clone, Serialize)]
pub struct ScheduleComparison {
    pub observed_at: chrono::DateTime<chrono::Local>,
    pub local: Option<i32>,
    pub diverged: bool,
}

/// Scheduler complet : liste d'intervalles et de définitions d'états.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateScheduler {
    /// Données d'exécution actualisées par le driver, exclues des fichiers locaux.
    #[serde(skip)]
    pub imported_weekly: Option<ImportedWeeklySchedule>,
    pub intervals: Vec<StateInterval>,
    pub holidays_interval: Vec<StateInterval>,
    /// Dérogations au planning, dans l'ordre de résolution à priorité égale.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) exceptions: Vec<ScheduleException>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) effective_period: Option<EffectivePeriod>,
    #[serde(default)]
    pub states: Vec<StateDefinition>,
    /// Préserve une valeur par défaut explicitement nulle après rechargement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) preserve_null_default: bool,
    #[serde(skip)]
    pub source_file: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Nom de l'instance Holidays référencée (sérialisé)
    #[serde(default)]
    pub holidays_ref_name: Option<String>,
    /// Référence vers une instance Holidays partagée (builtin, non sérialisé)
    #[serde(skip)]
    pub holidays_ref: Option<Arc<Mutex<Holidays>>>,
}

impl StateScheduler {
    /// Ajoute un intervalle en spécifiant les paramètres
    pub fn add_interval_params(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
    ) -> Result<(), String> {
        self.add_interval_params_with_dates(
            day,
            start_hour,
            start_minute,
            end_hour,
            end_minute,
            state,
            None,
            None,
        )
    }

    /// Ajoute un intervalle sans dates en écrasant les intervalles existants qui chevauchent
    /// la nouvelle plage horaire (voir `add_interval_overwrite_params_with_dates`)
    pub fn add_interval_overwrite_params(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
    ) -> Result<(), String> {
        self.add_interval_overwrite_params_with_dates(
            day,
            start_hour,
            start_minute,
            end_hour,
            end_minute,
            state,
            None,
            None,
        )
    }

    /// Définit une référence vers une instance Holidays partagée
    pub fn set_holidays_ref(&mut self, holidays: Arc<Mutex<Holidays>>) {
        // Extraire le nom de l'instance
        let name = holidays.lock().unwrap().name.clone();
        self.holidays_ref_name = if name.is_empty() { None } else { Some(name) };
        self.holidays_ref = Some(holidays);
    }

    pub fn clear_holidays(&mut self) {
        self.holidays_ref = None;
        self.holidays_ref_name = None;
    }

    /// Récupère les holidays effectifs
    pub fn get_holidays(&self) -> Option<Arc<Mutex<Holidays>>> {
        self.holidays_ref.clone()
    }

    /// Ajoute un intervalle directement dans holidays_interval (périodes spéciales)
    pub fn add_holidays_interval(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<(), String> {
        Self::validate_interval_bounds(start_hour, start_minute, end_hour, end_minute)?;
        self.add_timed_interval(
            StateInterval {
                day,
                start: TimeOfDay::new(start_hour, start_minute),
                end: TimeOfDay::new(end_hour, end_minute),
                state,
                start_date,
                end_date,
            },
            true,
            false,
        )
    }

    /// Ajoute un intervalle dans `holidays_interval` en écrasant (découpant/supprimant) les
    /// intervalles existants qui chevauchent la nouvelle plage horaire. Utilisé par l'éditeur
    /// graphique en mode pinceau pour permettre de repeindre directement sur une plage existante.
    pub fn add_holidays_interval_overwrite(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<(), String> {
        Self::validate_interval_bounds(start_hour, start_minute, end_hour, end_minute)?;
        self.add_timed_interval(
            StateInterval {
                day,
                start: TimeOfDay::new(start_hour, start_minute),
                end: TimeOfDay::new(end_hour, end_minute),
                state,
                start_date,
                end_date,
            },
            true,
            true,
        )
    }

    /// Ajoute un intervalle en spécifiant les paramètres et les dates optionnelles
    /// Cette méthode ajoute TOUJOURS dans `intervals` (intervalles hebdomadaires normaux)
    /// Pour ajouter dans `holidays_interval`, utiliser `add_holidays_interval`
    pub fn add_interval_params_with_dates(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<(), String> {
        Self::validate_interval_bounds(start_hour, start_minute, end_hour, end_minute)?;
        self.add_timed_interval(
            StateInterval {
                day,
                start: TimeOfDay::new(start_hour, start_minute),
                end: TimeOfDay::new(end_hour, end_minute),
                state,
                start_date,
                end_date,
            },
            false,
            false,
        )
    }

    /// Ajoute un intervalle dans `intervals` en écrasant (découpant/supprimant) les intervalles
    /// existants qui chevauchent la nouvelle plage horaire. Utilisé par l'éditeur graphique en
    /// mode pinceau: dessiner sur une plage déjà occupée remplace l'état précédent au lieu de
    /// renvoyer une erreur de chevauchement.
    pub fn add_interval_overwrite_params_with_dates(
        &mut self,
        day: WeekDay,
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
        state: i32,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<(), String> {
        Self::validate_interval_bounds(start_hour, start_minute, end_hour, end_minute)?;
        self.add_timed_interval(
            StateInterval {
                day,
                start: TimeOfDay::new(start_hour, start_minute),
                end: TimeOfDay::new(end_hour, end_minute),
                state,
                start_date,
                end_date,
            },
            false,
            true,
        )
    }

    /// Valide et insère une plage précise dans le planning ordinaire ou férié.
    pub fn add_timed_interval(
        &mut self,
        interval: StateInterval,
        holiday: bool,
        overwrite: bool,
    ) -> Result<(), String> {
        let collection = if holiday {
            &mut self.holidays_interval
        } else {
            &mut self.intervals
        };
        if !interval.start.is_valid() || !interval.end.is_valid() {
            return Err("Heure d'intervalle invalide".to_string());
        }
        if interval.start >= interval.end {
            return Err("L'heure de début doit être avant l'heure de fin".to_string());
        }
        if let (Some(start), Some(end)) = (interval.start_date, interval.end_date) {
            if start > end {
                return Err(
                    "La date de début doit être avant ou égale à la date de fin".to_string()
                );
            }
        }
        if overwrite {
            Self::overwrite_interval_in(collection, interval);
        } else {
            Self::check_interval_overlap_in(collection, &interval)?;
            collection.push(interval);
        }
        Ok(())
    }

    /// Valide les bornes d'un intervalle horaire. `end_hour == 24` (avec `end_minute == 0`) est
    /// accepté pour représenter une fin de journée à minuit (ex: intervalle 23:00 → 24:00).
    fn validate_interval_bounds(
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
    ) -> Result<(), String> {
        if start_hour >= 24 {
            return Err("L'heure de début doit être entre 0 et 23".to_string());
        }
        if end_hour > 24 || (end_hour == 24 && end_minute != 0) {
            return Err("L'heure de fin doit être entre 00:00 et 24:00".to_string());
        }
        if start_minute >= 60 || end_minute >= 60 {
            return Err("Les minutes doivent être entre 0 et 59".to_string());
        }
        Ok(())
    }

    /// Insère un intervalle dans `collection` en découpant ou supprimant les intervalles
    /// existants (même jour, période de dates compatible) qui chevauchent la nouvelle plage
    /// horaire, afin que le nouvel intervalle remplace entièrement l'ancien état sur cette plage.
    /// Découpe les plages recouvertes aux bornes exactes de la nouvelle plage.
    fn overwrite_interval_in(collection: &mut Vec<StateInterval>, interval: StateInterval) {
        let mut result = Vec::with_capacity(collection.len() + 1);
        for existing in collection.drain(..) {
            if existing.day != interval.day
                || !Self::dates_overlap(
                    interval.start_date,
                    interval.end_date,
                    existing.start_date,
                    existing.end_date,
                )
                || interval.end <= existing.start
                || interval.start >= existing.end
            {
                result.push(existing);
                continue;
            }

            if existing.start < interval.start {
                result.push(StateInterval {
                    end: interval.start,
                    ..existing.clone()
                });
            }
            if existing.end > interval.end {
                result.push(StateInterval {
                    start: interval.end,
                    ..existing
                });
            }
        }
        result.push(interval);
        *collection = result;
    }

    fn check_interval_overlap_in(
        collection: &[StateInterval],
        interval: &StateInterval,
    ) -> Result<(), String> {
        for existing in collection {
            if existing.day != interval.day
                || !Self::dates_overlap(
                    interval.start_date,
                    interval.end_date,
                    existing.start_date,
                    existing.end_date,
                )
                || interval.start >= existing.end
                || interval.end <= existing.start
            {
                continue;
            }

            let existing_period = if existing.start_date.is_some() || existing.end_date.is_some() {
                let start = existing
                    .start_date
                    .map(|date| date.to_string())
                    .unwrap_or_else(|| "...".to_string());
                let end = existing
                    .end_date
                    .map(|date| date.to_string())
                    .unwrap_or_else(|| "...".to_string());
                format!(" ({start} → {end})")
            } else {
                String::new()
            };
            return Err(format!(
                "Chevauchement détecté sur {:?} entre {}-{} et l'intervalle existant {}-{}{}",
                interval.day,
                interval.start,
                interval.end,
                existing.start,
                existing.end,
                existing_period
            ));
        }
        Ok(())
    }

    /// Vérifie si deux périodes de dates se chevauchent
    fn dates_overlap(
        start1: Option<NaiveDate>,
        end1: Option<NaiveDate>,
        start2: Option<NaiveDate>,
        end2: Option<NaiveDate>,
    ) -> bool {
        // Si aucune période n'a de dates, elles se chevauchent (toute l'année)
        if start1.is_none() && end1.is_none() && start2.is_none() && end2.is_none() {
            return true;
        }

        // Si une période n'a pas de dates, elle couvre toute l'année donc chevauche l'autre
        if (start1.is_none() && end1.is_none()) || (start2.is_none() && end2.is_none()) {
            return true;
        }

        // Déterminer les bornes effectives (début de l'année si pas de start, fin de l'année si pas de end)
        let actual_start1 = start1.unwrap_or_else(|| NaiveDate::from_ymd_opt(1900, 1, 1).unwrap());
        let actual_end1 = end1.unwrap_or_else(|| NaiveDate::from_ymd_opt(2100, 12, 31).unwrap());
        let actual_start2 = start2.unwrap_or_else(|| NaiveDate::from_ymd_opt(1900, 1, 1).unwrap());
        let actual_end2 = end2.unwrap_or_else(|| NaiveDate::from_ymd_opt(2100, 12, 31).unwrap());

        // Deux périodes se chevauchent si l'une commence avant que l'autre ne se termine
        actual_start1 <= actual_end2 && actual_end1 >= actual_start2
    }

    /// Vérifie si un intervalle est applicable pour une date donnée
    fn interval_covers_date(interval: &StateInterval, date: NaiveDate) -> bool {
        if let Some(start_date) = interval.start_date {
            if date < start_date {
                return false;
            }
        }
        if let Some(end_date) = interval.end_date {
            if date > end_date {
                return false;
            }
        }
        true
    }

    /// Trouve l'état pour un jour, une heure et une date donnés
    pub fn get_state_at_date(&self, day: WeekDay, time: TimeOfDay, date: NaiveDate) -> Option<i32> {
        self.state_at(day, date, time.to_naive())
    }

    fn state_at(&self, day: WeekDay, date: NaiveDate, time: Option<NaiveTime>) -> Option<i32> {
        let time = time?;
        if self
            .effective_period
            .is_some_and(|period| !period.contains(date))
        {
            return self.get_default_state();
        }

        // Déterminer si la date est un jour férié (défini par l'instance Holidays uniquement)
        let mut is_holiday = false;
        if let Some(holidays_arc) = &self.holidays_ref {
            // Un verrou empoisonné ne doit pas propager la panique au planning.
            let holidays = holidays_arc
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if holidays.contains(date) {
                is_holiday = true;
            }
        }

        if let Some(state) = exceptions::state_at(&self.exceptions, date, time, is_holiday) {
            return Some(state);
        }

        let time = TimeOfDay::from_naive(time);
        let intervals = if is_holiday {
            &self.holidays_interval
        } else {
            &self.intervals
        };
        intervals
            .iter()
            .find(|interval| {
                interval.day == day
                    && Self::interval_covers_date(interval, date)
                    && interval.start <= time
                    && time < interval.end
            })
            .map(|interval| interval.state)
    }

    /// Trouve l'état pour un jour et une heure donnés (sans vérifier la date)
    pub fn get_state(&self, day: WeekDay, time: TimeOfDay) -> Option<i32> {
        use chrono::Local;
        let today = Local::now().date_naive();
        self.get_state_at_date(day, time, today)
    }

    /// Obtient l'état pour l'heure actuelle
    pub fn get_current_state(&self) -> Option<i32> {
        use chrono::Local;

        self.get_state_at_instant(Local::now())
    }

    pub(crate) fn get_state_at_instant(&self, now: chrono::DateTime<chrono::Local>) -> Option<i32> {
        let day = match now.weekday().num_days_from_monday() {
            0 => WeekDay::Monday,
            1 => WeekDay::Tuesday,
            2 => WeekDay::Wednesday,
            3 => WeekDay::Thursday,
            4 => WeekDay::Friday,
            5 => WeekDay::Saturday,
            6 => WeekDay::Sunday,
            _ => unreachable!(),
        };

        match self.state_at(day, now.date_naive(), Some(now.time())) {
            Some(v) => Some(v),
            None => self.get_default_state(),
        }
    }

    /// Indique la divergence du dernier relevé disponible. Un relevé absent donne None.
    pub fn bacnet_schedule_mismatch(&self) -> Option<bool> {
        self.imported_weekly.as_ref()?.comparison.as_ref().map(|sample| sample.diverged)
    }

    /// Charge la configuration depuis une chaîne JSON
    pub fn load_from_json(&mut self, json_str: &str) -> Result<(), String> {
        let scheduler: StateScheduler =
            serde_json::from_str(json_str).map_err(|e| format!("Erreur de parsing JSON: {}", e))?;

        for interval in scheduler
            .intervals
            .iter()
            .chain(&scheduler.holidays_interval)
        {
            if !interval.start.is_valid()
                || !interval.end.is_valid()
                || interval.start >= interval.end
            {
                return Err(format!(
                    "Intervalle horaire invalide : {}–{}",
                    interval.start, interval.end
                ));
            }
        }
        self.configure_exceptions(scheduler.exceptions, scheduler.effective_period)?;
        self.intervals = scheduler.intervals;
        self.holidays_interval = scheduler.holidays_interval;
        self.states = scheduler.states;
        self.preserve_null_default = scheduler.preserve_null_default;
        // Normaliser le champ is_default: ne garder que la dernière définition marquée par défaut
        self.normalize_default();
        Ok(())
    }

    /// Remplace les exceptions après validation de la configuration complète.
    pub fn set_exceptions_json(&mut self, json: &str) -> Result<(), String> {
        let exceptions = serde_json::from_str(json)
            .map_err(|error| format!("Configuration des exceptions invalide : {error}"))?;
        self.configure_exceptions(exceptions, self.effective_period)
    }

    /// Charge les exceptions et la période dans une seule opération de validation.
    pub fn configure_exceptions_json(&mut self, json: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Configuration {
            exceptions: Vec<ScheduleException>,
            effective_period: Option<EffectivePeriod>,
        }
        let configuration: Configuration = serde_json::from_str(json)
            .map_err(|error| format!("Configuration des exceptions invalide : {error}"))?;
        self.configure_exceptions(configuration.exceptions, configuration.effective_period)
    }

    pub(crate) fn configure_exceptions(
        &mut self,
        exceptions: Vec<ScheduleException>,
        period: Option<EffectivePeriod>,
    ) -> Result<(), String> {
        if let Some(period) = period {
            period.validate()?;
        }
        for (index, exception) in exceptions.iter().enumerate() {
            exception
                .validate()
                .map_err(|error| format!("Exception {} : {error}", index + 1))?;
        }
        self.exceptions = exceptions;
        self.effective_period = period;
        Ok(())
    }

    /// Normalise les états pour qu'il n'y ait qu'un seul état marqué `is_default`.
    /// On conserve le dernier `is_default == true` rencontré (dernier ajouté).
    fn normalize_default(&mut self) {
        let mut last_index: Option<usize> = None;
        for (i, s) in self.states.iter().enumerate() {
            if s.is_default {
                last_index = Some(i);
            }
        }

        if let Some(idx) = last_index {
            for (i, s) in self.states.iter_mut().enumerate() {
                s.is_default = i == idx;
            }
        } else if !self.preserve_null_default {
            // Aucun marqué par défaut -> on retourne le premier état s'il existe
            if let Some(first_state) = self.states.first_mut() {
                first_state.is_default = true;
            }
        }
    }

    /// Retourne la valeur de l'état par défaut s'il y en a un
    pub fn get_default_state(&self) -> Option<i32> {
        // On prend le dernier élément marqué par défaut (dernier ajouté)
        self.states
            .iter()
            .rev()
            .find(|s| s.is_default)
            .map(|s| s.value)
    }

    /// Charge la configuration depuis un fichier JSON
    pub fn load_from_file(&mut self, filepath: &str) -> Result<(), String> {
        // Si le fichier n'existe pas, créer un fichier vide
        if !std::path::Path::new(filepath).exists() {
            let empty_scheduler = StateScheduler::default();
            let json = serde_json::to_string_pretty(&empty_scheduler)
                .map_err(|e| format!("Erreur de sérialisation: {}", e))?;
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
                .map_err(|e| format!("Erreur de création du fichier '{}': {}", filepath, e))?;
        }

        let json_str = std::fs::read_to_string(filepath)
            .map_err(|e| format!("Erreur de lecture du fichier '{}': {}", filepath, e))?;

        self.load_from_json(&json_str)?;
        self.source_file = Some(filepath.to_string());
        Ok(())
    }

    /// Applique une édition sur une copie et ne la rend visible qu'après sauvegarde.
    pub(crate) fn edit_and_save<T>(
        &mut self,
        name: &str,
        edit: impl FnOnce(Arc<Mutex<Self>>) -> Result<T, String>,
    ) -> Result<T, String> {
        let staged = Arc::new(Mutex::new(self.clone()));
        let result = edit(Arc::clone(&staged))?;
        let mut staged = staged.lock().unwrap();
        let path = staged
            .source_file
            .get_or_insert_with(|| {
                crate::config_paths::find_scheduler_file_str(&format!("{name}.json"))
            })
            .clone();
        staged.save_to_file(&path)?;
        *self = std::mem::take(&mut *staged);
        Ok(result)
    }

    /// Sauvegarde la configuration dans le fichier source (si connu)
    pub fn save(&self) -> Result<(), String> {
        match &self.source_file {
            Some(filepath) => self.save_to_file(filepath),
            None => Err(
                "Aucun fichier source défini. Utilisez save_to_file() avec un chemin.".to_string(),
            ),
        }
    }

    /// Sauvegarde la configuration dans un fichier JSON spécifique
    pub fn save_to_file(&self, filepath: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Erreur de sérialisation JSON: {}", e))?;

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

        use std::io::Write;
        let target = std::path::Path::new(filepath);
        let temporary = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| format!("Erreur d'écriture du fichier '{filepath}': {error}"))?;
        let written = file
            .write_all(json.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written.and_then(|()| std::fs::rename(&temporary, target)) {
            let _ = std::fs::remove_file(temporary);
            return Err(format!(
                "Erreur d'écriture du fichier '{filepath}': {error}"
            ));
        }
        Ok(())
    }

    /// Exporte la configuration et le planning externe visible par l'éditeur.
    pub fn to_json(&self) -> Result<String, String> {
        let Some(schedule) = &self.imported_weekly else {
            return serde_json::to_string_pretty(self).map_err(|error| error.to_string());
        };
        let mut view = serde_json::to_value(self).map_err(|error| error.to_string())?;
        view["imported_weekly"] =
            serde_json::to_value(schedule).map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(&view)
            .map_err(|e| format!("Erreur de sérialisation JSON: {}", e))
    }

    /// Supprime tous les intervalles
    pub fn clear(&mut self) {
        self.intervals.clear();
        self.holidays_interval.clear();
        self.exceptions.clear();
    }

    /// Retourne le nombre d'intervalles
    pub fn len(&self) -> usize {
        self.intervals.len() + self.holidays_interval.len()
    }

    /// Vérifie si le scheduler est vide
    pub fn is_empty(&self) -> bool {
        self.intervals.is_empty() && self.holidays_interval.is_empty() && self.exceptions.is_empty()
    }

    // === Gestion des états ===

    /// Ajoute une définition d'état
    pub fn add_state(
        &mut self,
        value: i32,
        name: String,
        color: String,
        is_default: bool,
    ) -> Result<(), String> {
        // Vérifier si l'état existe déjà
        if self.states.iter().any(|s| s.value == value) {
            return Err(format!("Un état avec la valeur {} existe déjà", value));
        }

        // Vérifier l'unicité du nom (indépendamment de la casse)
        if self
            .states
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Un état nommé '{}' existe déjà", name));
        }

        // Si ce nouvel état est marqué par défaut, désactiver l'autre état par défaut
        if is_default {
            for s in &mut self.states {
                s.is_default = false;
            }
        }

        self.states.push(StateDefinition {
            value,
            name,
            color,
            is_default,
        });

        Ok(())
    }

    /// Supprime un état par sa valeur
    pub fn remove_state(&mut self, value: i32) -> Result<(), String> {
        let index = self
            .states
            .iter()
            .position(|s| s.value == value)
            .ok_or_else(|| format!("État avec valeur {} non trouvé", value))?;

        // Remove the state definition
        self.states.remove(index);

        // Remove any intervals that reference this state value
        self.intervals.retain(|interval| interval.state != value);
        self.holidays_interval
            .retain(|interval| interval.state != value);
        // Une transition supprimée doit rendre la main à son heure prévue.
        for transition in self
            .exceptions
            .iter_mut()
            .flat_map(|entry| &mut entry.transitions)
        {
            if transition.state == Some(value) {
                transition.state = None;
            }
        }
        Ok(())
    }

    /// Met à jour le nom, la couleur et le statut par défaut d'un état existant,
    /// sans toucher aux intervalles qui le référencent (contrairement à remove_state + add_state)
    pub fn update_state(
        &mut self,
        value: i32,
        name: String,
        color: String,
        is_default: bool,
    ) -> Result<(), String> {
        if !self.states.iter().any(|s| s.value == value) {
            return Err(format!("État avec valeur {} non trouvé", value));
        }

        // Vérifier l'unicité du nom parmi les AUTRES états (indépendamment de la casse)
        if self
            .states
            .iter()
            .any(|s| s.value != value && s.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Un état nommé '{}' existe déjà", name));
        }

        if is_default {
            for s in &mut self.states {
                s.is_default = false;
            }
        }

        if let Some(s) = self.states.iter_mut().find(|s| s.value == value) {
            s.name = name;
            s.color = color;
            s.is_default = is_default;
        }

        Ok(())
    }

    /// Obtient un état par sa valeur
    #[allow(dead_code)]
    pub fn get_state_def(&self, value: i32) -> Option<&StateDefinition> {
        self.states.iter().find(|s| s.value == value)
    }

    /// Retourne tous les états sous forme de JSON
    pub fn get_states_json(&self) -> Result<String, String> {
        serde_json::to_string(&self.states).map_err(|e| format!("Erreur de sérialisation: {}", e))
    }

    /// Efface tous les états
    pub fn clear_states(&mut self) {
        self.states.clear();
    }

    /// Nombre d'états définis
    pub fn states_count(&self) -> usize {
        self.states.len()
    }

    /// Définit une description pour ce scheduler
    pub fn set_description(&mut self, description: String) {
        self.description = Some(description);
    }

    /// Obtient la description du scheduler
    pub fn get_description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_and_preview_agree_at_hundredth_boundaries() {
        use chrono::{Local, TimeZone};

        let mut scheduler = StateScheduler::default();
        scheduler.states.push(StateDefinition {
            value: 0,
            name: "Default".into(),
            color: "#000000".into(),
            is_default: true,
        });
        scheduler.intervals.push(StateInterval {
            day: WeekDay::Monday,
            start: TimeOfDay::parse("08:00:15.25").unwrap(),
            end: TimeOfDay::parse("08:00:15.26").unwrap(),
            state: 1,
            start_date: None,
            end_date: None,
        });
        let date = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        for (nanos, expected) in [
            (249_999_999, 0),
            (250_000_000, 1),
            (259_999_999, 1),
            (260_000_000, 0),
        ] {
            let time = NaiveTime::from_hms_nano_opt(8, 0, 15, nanos).unwrap();
            let instant = Local
                .from_local_datetime(&date.and_time(time))
                .single()
                .unwrap();
            let preview = scheduler
                .get_state_at_date(WeekDay::Monday, TimeOfDay::from_naive(time), date)
                .or_else(|| scheduler.get_default_state());
            assert_eq!(preview, Some(expected));
            assert_eq!(scheduler.get_state_at_instant(instant), preview);
        }
    }

    #[test]
    fn precise_intervals_keep_legacy_json_and_overwrite_boundaries() {
        let mut scheduler = StateScheduler::default();
        scheduler
            .load_from_json(
                r#"{
            "intervals": [{"day":"Monday","start":{"hour":8,"minute":0},
                "end":{"hour":9,"minute":0},"state":1}],
            "holidays_interval": [],
            "states": []
        }"#,
            )
            .unwrap();
        assert_eq!(scheduler.intervals[0].start, TimeOfDay::new(8, 0));
        assert_eq!(
            serde_json::to_value(scheduler.intervals[0].start).unwrap(),
            serde_json::json!({"hour": 8, "minute": 0})
        );

        let date = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        let interval = StateInterval {
            day: WeekDay::Monday,
            start: TimeOfDay::parse("08:00:15.25").unwrap(),
            end: TimeOfDay::parse("08:00:15.26").unwrap(),
            state: 2,
            start_date: None,
            end_date: None,
        };
        assert!(scheduler
            .add_timed_interval(interval.clone(), false, false)
            .is_err());
        scheduler
            .add_timed_interval(interval.clone(), false, true)
            .unwrap();
        assert_eq!(scheduler.intervals[0].end, interval.start);
        assert_eq!(scheduler.intervals[1].start, interval.end);

        let mut holiday = Holidays::default();
        holiday
            .entries
            .push(super::super::holidays::HolidayEntry::FixedDate { date });
        scheduler.set_holidays_ref(Arc::new(Mutex::new(holiday)));
        scheduler.add_timed_interval(interval, true, false).unwrap();
        for (time, weekly, holiday_state) in [
            ("08:00:15.24", Some(1), None),
            ("08:00:15.25", Some(2), Some(2)),
            ("08:00:15.26", Some(1), None),
        ] {
            let time = TimeOfDay::parse(time).unwrap();
            assert_eq!(
                scheduler.get_state_at_date(WeekDay::Monday, time, date),
                holiday_state
            );
            assert_eq!(
                scheduler.get_state_at_date(WeekDay::Monday, time, date + chrono::Days::new(7)),
                weekly
            );
        }
        assert!(TimeOfDay::parse("08:00:15.001").is_err());
        assert!(TimeOfDay::parse("24:00:00.01").is_err());
        assert!(TimeOfDay::parse("23:59:60").is_err());
    }

    #[test]
    fn scheduler_autosave_commits_state_and_clear_only_after_persistence() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("schedule.json");
        let mut scheduler = StateScheduler::default();
        scheduler.source_file = Some(path.to_string_lossy().into_owned());

        scheduler
            .edit_and_save("schedule", |staged| {
                let mut staged = staged.lock().unwrap();
                staged.states.push(StateDefinition {
                    value: 1,
                    name: "Confort".into(),
                    color: "#123456".into(),
                    is_default: true,
                });
                staged.intervals.push(StateInterval {
                    day: WeekDay::Monday,
                    start: TimeOfDay::new(8, 0),
                    end: TimeOfDay::new(18, 0),
                    state: 1,
                    start_date: None,
                    end_date: None,
                });
                Ok(())
            })
            .unwrap();
        let first = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            serde_json::from_str::<StateScheduler>(&first)
                .unwrap()
                .get_default_state(),
            Some(1)
        );

        // Un dossier ne peut pas être remplacé par le fichier de sauvegarde.
        scheduler.source_file = Some(
            directory
                .path()
                .join("blocked")
                .to_string_lossy()
                .into_owned(),
        );
        std::fs::create_dir(scheduler.source_file.as_ref().unwrap()).unwrap();
        let clear = |staged: Arc<Mutex<StateScheduler>>| {
            staged.lock().unwrap().clear();
            Ok(())
        };
        assert!(scheduler.edit_and_save("schedule", clear).is_err());
        assert_eq!(scheduler.len(), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);

        scheduler.source_file = Some(path.to_string_lossy().into_owned());
        scheduler.edit_and_save("schedule", clear).unwrap();
        let saved: StateScheduler = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(saved.is_empty());
        assert_eq!(saved.get_default_state(), Some(1));
    }
}
