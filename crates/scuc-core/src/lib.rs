//! Hourly preventive DC unit commitment and plant convex-hull pricing.
mod grid;
mod profile;
pub use grid::{Branch, Grid};
pub use profile::Profile;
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
    pub balance_error: f64,
    pub reserve_shortfall: f64,
    pub make_whole: f64,
    pub pricing_gap: f64,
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

/// Number of consecutive hours packed together per branch in a screening tile.
pub const TILE: usize = 16;
/// Maximum signed emergency excess (MW) per hour for one outage. A nonpositive
/// maximum certifies every monitored line. Inputs are finite, validated factors.
/// Pack short horizons by zero padding unused lanes and ignoring their results.
#[inline]
pub fn screen_tile(
    base: &[[f64; TILE]],
    lodf: &[f64],
    lost: &[f64; TILE],
    limits: &[f64],
) -> [f64; TILE] {
    assert_eq!(base.len(), lodf.len());
    assert_eq!(base.len(), limits.len());
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: NEON is enabled. All loads/stores cover two consecutive
        // lanes of a 16-element array, and require no extra alignment.
        unsafe {
            let mut peak = [vdupq_n_f64(f64::NEG_INFINITY); TILE / 2];
            // Negate the lost flow once per tile. FABD then evaluates
            // |base - (-lost * h)| without contracting the multiply.
            let negated = lost.map(|v| -v);
            let lost = negated.as_chunks::<2>().0;
            for ((f, &h), &limit) in base.iter().zip(lodf).zip(limits) {
                for ((p, a), b) in peak.iter_mut().zip(f.as_chunks::<2>().0).zip(lost) {
                    let magnitude =
                        vabdq_f64(vld1q_f64(a.as_ptr()), vmulq_n_f64(vld1q_f64(b.as_ptr()), h));
                    *p = vmaxq_f64(*p, vsubq_f64(magnitude, vdupq_n_f64(limit)));
                }
            }
            let mut result = [0.; TILE];
            for (a, p) in result.as_chunks_mut::<2>().0.iter_mut().zip(peak) {
                vst1q_f64(a.as_mut_ptr(), p);
            }
            result
        }
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        let mut peak = [f64::NEG_INFINITY; TILE];
        for ((f, &h), &limit) in base.iter().zip(lodf).zip(limits) {
            for j in 0..TILE {
                let excess = (f[j] + h * lost[j]).abs() - limit;
                peak[j] = peak[j].max(excess);
            }
        }
        peak
    }
}
