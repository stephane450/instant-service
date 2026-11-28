#[path = "../src/energy/calc.rs"]
pub mod energy_calc;
#[path = "../src/energy/model.rs"]
pub mod energy_model;

pub mod energy {
    pub use crate::energy_calc as calc;
    pub use crate::energy_model as model;
    pub use model::{EnergyMeter, MeterKind};
}

#[path = "../src/energy/kpi/calc.rs"]
mod calc;
#[path = "../src/energy/kpi/calendar.rs"]
mod calendar;
#[path = "../src/energy/kpi/expression.rs"]
mod expression;
#[path = "../src/energy/kpi/model.rs"]
mod model;
#[path = "../src/energy/kpi/objective.rs"]
mod objective;
#[path = "../src/energy/kpi/trend_calc.rs"]
mod trend_calc;
#[path = "../src/energy/kpi/validation.rs"]
mod validation;
