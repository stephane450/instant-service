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
use std::sync::{Arc, Mutex};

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

/// Heure de la journée
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
}

impl TimeOfDay {
    pub fn new(hour: u8, minute: u8) -> Self {
        // 24:00 est accepté comme marqueur de fin de journée (ex: intervalle se terminant à minuit)
        assert!(
            (hour < 24 && minute < 60) || (hour == 24 && minute == 0),
            "Invalid TimeOfDay"
        );
        Self { hour, minute }
    }

    pub fn to_minutes(&self) -> u16 {
        (self.hour as u16) * 60 + (self.minute as u16)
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

        let start = TimeOfDay::new(start_hour, start_minute);
        let end = TimeOfDay::new(end_hour, end_minute);

        if start.to_minutes() >= end.to_minutes() {
            return Err("L'heure de début doit être avant l'heure de fin".to_string());
        }

        if let (Some(start_d), Some(end_d)) = (start_date, end_date) {
            if start_d > end_d {
                return Err(
                    "La date de début doit être avant ou égale à la date de fin".to_string()
                );
            }
        }

        // Vérifier les chevauchements dans holidays_interval uniquement
        if let Err(e) = self.check_interval_overlap_in(
            &self.holidays_interval,
            day,
            start,
            end,
            start_date,
            end_date,
        ) {
            return Err(e);
        }

        self.holidays_interval.push(StateInterval {
            day,
            start,
            end,
            state,
            start_date,
            end_date,
        });
        Ok(())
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

        let start = TimeOfDay::new(start_hour, start_minute);
        let end = TimeOfDay::new(end_hour, end_minute);

        if start.to_minutes() >= end.to_minutes() {
            return Err("L'heure de début doit être avant l'heure de fin".to_string());
        }

        if let (Some(start_d), Some(end_d)) = (start_date, end_date) {
            if start_d > end_d {
                return Err(
                    "La date de début doit être avant ou égale à la date de fin".to_string()
                );
            }
        }

        Self::overwrite_interval_in(
            &mut self.holidays_interval,
            day,
            start,
            end,
            state,
            start_date,
            end_date,
        );
        Ok(())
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

        let start = TimeOfDay::new(start_hour, start_minute);
        let end = TimeOfDay::new(end_hour, end_minute);

        if start.to_minutes() >= end.to_minutes() {
            return Err("L'heure de début doit être avant l'heure de fin".to_string());
        }

        if let (Some(start_d), Some(end_d)) = (start_date, end_date) {
            if start_d > end_d {
                return Err(
                    "La date de début doit être avant ou égale à la date de fin".to_string()
                );
            }
        }

        // Vérifier les chevauchements dans intervals uniquement
        if let Err(e) =
            self.check_interval_overlap_in(&self.intervals, day, start, end, start_date, end_date)
        {
            return Err(e);
        }

        // Ajouter TOUJOURS dans intervals, c'est à l'utilisateur de choisir la méthode appropriée
        self.intervals.push(StateInterval {
            day,
            start,
            end,
            state,
            start_date,
            end_date,
        });
        Ok(())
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

        let start = TimeOfDay::new(start_hour, start_minute);
        let end = TimeOfDay::new(end_hour, end_minute);

        if start.to_minutes() >= end.to_minutes() {
            return Err("L'heure de début doit être avant l'heure de fin".to_string());
        }

        if let (Some(start_d), Some(end_d)) = (start_date, end_date) {
            if start_d > end_d {
                return Err(
                    "La date de début doit être avant ou égale à la date de fin".to_string()
                );
            }
        }

        Self::overwrite_interval_in(
            &mut self.intervals,
            day,
            start,
            end,
            state,
            start_date,
            end_date,
        );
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
    fn overwrite_interval_in(
        collection: &mut Vec<StateInterval>,
        day: WeekDay,
        start: TimeOfDay,
        end: TimeOfDay,
        state: i32,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) {
        let start_minutes = start.to_minutes();
        let end_minutes = end.to_minutes();
        let mut result = Vec::with_capacity(collection.len() + 1);

        for existing in collection.drain(..) {
            let overlaps_day_and_dates = existing.day == day
                && Self::dates_overlap(
                    start_date,
                    end_date,
                    existing.start_date,
                    existing.end_date,
                );

            if !overlaps_day_and_dates {
                result.push(existing);
                continue;
            }

            let existing_start = existing.start.to_minutes();
            let existing_end = existing.end.to_minutes();

            if end_minutes <= existing_start || start_minutes >= existing_end {
                // Pas de chevauchement horaire
                result.push(existing);
                continue;
            }

            // Portion restante avant la nouvelle plage
            if existing_start < start_minutes {
                result.push(StateInterval {
                    day,
                    start: existing.start,
                    end: TimeOfDay::new((start_minutes / 60) as u8, (start_minutes % 60) as u8),
                    state: existing.state,
                    start_date: existing.start_date,
                    end_date: existing.end_date,
                });
            }
            // Portion restante après la nouvelle plage
            if existing_end > end_minutes {
                result.push(StateInterval {
                    day,
                    start: TimeOfDay::new((end_minutes / 60) as u8, (end_minutes % 60) as u8),
                    end: existing.end,
                    state: existing.state,
                    start_date: existing.start_date,
                    end_date: existing.end_date,
                });
            }
            // La portion chevauchante est écrasée par le nouvel intervalle (ni conservée, ni recréée)
        }

        result.push(StateInterval {
            day,
            start,
            end,
            state,
            start_date,
            end_date,
        });
        *collection = result;
    }

    /// Vérifie les chevauchements d'un intervalle avec une collection donnée
    fn check_interval_overlap_in(
        &self,
        collection: &[StateInterval],
        day: WeekDay,
        start: TimeOfDay,
        end: TimeOfDay,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<(), String> {
        let start_minutes = start.to_minutes();
        let end_minutes = end.to_minutes();

        for existing in collection {
            // Vérifier seulement les intervalles du même jour
            if existing.day != day {
                continue;
            }

            // Vérifier si les périodes de dates se chevauchent
            let dates_overlap =
                Self::dates_overlap(start_date, end_date, existing.start_date, existing.end_date);

            if !dates_overlap {
                continue;
            }

            // Vérifier si les heures se chevauchent
            let existing_start = existing.start.to_minutes();
            let existing_end = existing.end.to_minutes();

            // Deux intervalles se chevauchent si l'un commence avant que l'autre ne se termine
            if start_minutes < existing_end && end_minutes > existing_start {
                let day_name = format!("{:?}", day);
                let existing_period =
                    if existing.start_date.is_some() || existing.end_date.is_some() {
                        let start_str = existing
                            .start_date
                            .map(|d| d.to_string())
                            .unwrap_or_else(|| "...".to_string());
                        let end_str = existing
                            .end_date
                            .map(|d| d.to_string())
                            .unwrap_or_else(|| "...".to_string());
                        format!(" ({} → {})", start_str, end_str)
                    } else {
                        String::new()
                    };

                return Err(format!(
                    "Chevauchement détecté sur {} entre {:02}:{:02}-{:02}:{:02} et l'intervalle existant {:02}:{:02}-{:02}:{:02}{}",
                    day_name,
                    start.hour, start.minute,
                    end.hour, end.minute,
                    existing.start.hour, existing.start.minute,
                    existing.end.hour, existing.end.minute,
                    existing_period
                ));
            }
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
        self.state_at(
            day,
            date,
            NaiveTime::from_hms_opt(time.hour.into(), time.minute.into(), 0),
        )
    }

    fn state_at(&self, day: WeekDay, date: NaiveDate, time: Option<NaiveTime>) -> Option<i32> {
        let time = time?;
        if self.effective_period.is_some_and(|period| !period.contains(date)) {
            return self.get_default_state();
        }
        let time_minutes = (time.hour() * 60 + time.minute()) as u16;

        // Déterminer si la date est un jour férié (défini par l'instance Holidays uniquement)
        let mut is_holiday = false;
        if let Some(holidays_arc) = &self.holidays_ref {
            let holidays = holidays_arc.lock().unwrap();
            if holidays.contains(date) {
                is_holiday = true;
            }
        }

        if let Some(state) = exceptions::state_at(&self.exceptions, date, time, is_holiday) {
            return Some(state);
        }

        // Si c'est un jour férié, chercher UNIQUEMENT dans holidays_interval
        // Les holidays_interval ont priorité absolue sur les intervals pour les jours fériés
        if is_holiday {
            for interval in &self.holidays_interval {
                if interval.day == day {
                    if !Self::interval_covers_date(interval, date) {
                        continue;
                    }

                    let start_minutes = interval.start.to_minutes();
                    let end_minutes = interval.end.to_minutes();

                    if time_minutes >= start_minutes && time_minutes < end_minutes {
                        return Some(interval.state);
                    }
                }
            }
            // Si on est sur un jour férié et qu'aucun holidays_interval ne correspond,
            // retourner None (pas d'état défini pour ce jour férié)
            return None;
        }

        // Si ce n'est PAS un jour férié, chercher uniquement dans les intervalles hebdomadaires normaux (intervals)
        for interval in &self.intervals {
            if interval.day == day {
                if !Self::interval_covers_date(interval, date) {
                    continue;
                }

                let start_minutes = interval.start.to_minutes();
                let end_minutes = interval.end.to_minutes();

                if time_minutes >= start_minutes && time_minutes < end_minutes {
                    return Some(interval.state);
                }
            }
        }

        None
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
