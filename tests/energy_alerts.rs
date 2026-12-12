#[path = "../src/lock.rs"]
mod lock;

#[path = "../src/energy/kpi"]
pub mod kpi {
    mod calendar;
    mod expression;
    mod model;
    pub mod period_consumption;
    mod validation;
    pub use model::CalculationPeriod;
}

#[path = "../src/energy/model.rs"]
pub mod energy_model;

#[path = "../src/energy/alerts/model.rs"]
pub mod model;

#[path = "../src/energy/alerts/store.rs"]
pub mod store;

#[path = "../src/energy/alerts/engine.rs"]
pub mod engine;

#[path = "../src/energy/alerts/index.rs"]
pub mod index;

#[path = "../src/energy/alerts/service.rs"]
pub mod service;

#[path = "../src/energy/alerts/windows.rs"]
pub mod windows;

#[path = "../src/energy/alerts/periods.rs"]
pub mod periods;

#[path = "../src/energy/alerts/rules.rs"]
pub mod rules;

#[path = "../src/energy/calc.rs"]
pub mod calc;

#[path = "../src/energy/alerts/tests.rs"]
mod tests;

#[path = "../src/energy/units.rs"]
mod units;
use energy_model::{EnergyMeter, MeterKind};

pub mod energy {
    pub use crate::calc;
    pub use crate::energy_model as model;
    pub use model::{EnergyMeter, MeterKind};
    pub use crate::kpi;
}
