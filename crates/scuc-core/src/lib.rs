//! Hourly preventive DC unit commitment and plant convex-hull pricing.
mod model;
mod plant;
mod system;
use serde::{Deserialize, Serialize};
pub use system::solve;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub minimum: f64,
    pub blocks: Vec<(f64, f64)>,
    pub fixed: f64,
    pub stop_cost: f64,
    pub starts: Vec<(usize, f64)>,
    pub min_up: usize,
    pub min_down: usize,
    pub ramp_up: f64,
    pub ramp_down: f64,
    pub start_limit: f64,
    pub stop_limit: f64,
    pub start_path: Vec<f64>,
    pub stop_path: Vec<f64>,
    pub initial_hours: i32,
    pub initial_mw: f64,
    pub spin_cap: f64,
    pub supp_cap: f64,
}
impl Unit {
    pub fn maximum(&self) -> f64 {
        self.minimum + self.blocks.iter().map(|b| b.0).sum::<f64>()
    }
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    pub bus: usize,
    pub modes: Vec<Unit>,
    pub transitions: Vec<(usize, usize)>,
    pub spin_offer: f64,
    pub supp_offer: f64,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub ptdf: Vec<Vec<f64>>,
    pub normal: Vec<f64>,
    pub emergency: Vec<f64>,
    pub outages: Vec<usize>,
    pub lodf: Vec<Vec<f64>>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub demand: Vec<Vec<f64>>,
    pub spin: Vec<f64>,
    pub total_reserve: Vec<f64>,
    pub plants: Vec<Plant>,
    pub network: Option<Network>,
}
#[derive(Serialize)]
pub struct Dispatch {
    pub mw: Vec<f64>,
    pub spin: Vec<f64>,
    pub supplemental: Vec<f64>,
    pub mode: Vec<Option<usize>>,
    pub cost: f64,
    pub profit: f64,
    pub lost_opportunity: f64,
    pub make_whole: f64,
}
#[derive(Serialize)]
pub struct Report {
    pub cost: f64,
    pub hull_cost: f64,
    pub dual_bound: f64,
    pub uplift: f64,
    pub energy_price: Vec<Vec<f64>>,
    pub spin_price: Vec<f64>,
    pub supplemental_price: Vec<f64>,
    pub plants: Vec<Dispatch>,
    pub cuts: usize,
    pub pricing_iterations: usize,
}

/// Write one outage's post-contingency branch flows, including the outaged line.
#[inline]
pub fn post_flows(base: &[f64], lodf: &[f64], lost: f64, out: &mut [f64]) {
    assert_eq!(base.len(), lodf.len());
    assert_eq!(base.len(), out.len());
    for i in 0..base.len() {
        out[i] = base[i] + lost * lodf[i]
    }
}
