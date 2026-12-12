#[path = "../src/energy/calc.rs"]
pub mod energy_calc;
#[path = "../src/energy/model.rs"]
pub mod energy_model;

pub mod energy {
    pub use crate::energy_calc as calc;
    pub use crate::energy_model as model;
    pub use model::{EnergyMeter, LocationNode, MeterKind};
    pub use crate::{dashboards, kpi};
    pub mod alerts {
        pub use crate::alert_windows as windows;
    }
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

#[path = "../src/energy/kpi/period_consumption.rs"]
pub mod period_consumption;
use model::CalculationPeriod;

pub mod kpi {
    pub use crate::model::CalculationPeriod;
    pub use crate::period_consumption;
}

#[path = "../src/energy/alerts/windows.rs"]
pub mod alert_windows;

#[path = "../src/energy/dashboards"]
pub mod dashboards {
    pub mod model;
    mod period;
    pub mod selection;
}

#[path = "../src/energy/units.rs"]
mod units;
use energy_model::{EnergyMeter, MeterKind};
