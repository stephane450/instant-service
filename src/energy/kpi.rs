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
//! Indicateurs Energy : resolution des sources, formules et tendances calendaires.
//! Les calculs purs restent separes des lectures Historian et de la configuration.

mod calc;
mod calendar;
pub(crate) mod config;
mod expression;
mod model;
mod objective;
pub(crate) mod period_consumption;
pub(crate) mod project;
pub(crate) mod public;
mod service;
mod sources;
mod trend;
mod trend_calc;
mod validation;

pub(crate) use model::KpiResult;
pub use model::{CalculationPeriod, KpiConfig, KpiEvaluation, KpiSource, ObjectiveComparison};
pub use service::evaluate;
pub(crate) use sources::read_trend as read_period_series;
pub use trend::{evaluate_trend, meter_trend, TrendResult};
