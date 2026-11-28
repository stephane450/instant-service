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

pub mod energy {
    pub use crate::calc;
    pub use crate::energy_model as model;
}
