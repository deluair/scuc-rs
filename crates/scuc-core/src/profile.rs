//! Turn hourly area meter readings into bus loads and reserve requirements.
use super::{Case, Network, Plant, Result};
use serde::Deserialize;
use std::io::Read;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub plants: Vec<Plant>,
    pub network: Option<Network>,
    pub shares: Vec<f64>,
    pub scale: f64,
    pub spin_fraction: f64,
    pub total_fraction: f64,
}

#[derive(Deserialize)]
struct Reading {
    hour_idx: usize,
    demand_mw: String,
    #[serde(default)]
    wind_mw: String,
    #[serde(default)]
    solar_mw: String,
    #[serde(default)]
    vre_mw: String,
}

fn meter(s: &str) -> Result<Option<f64>> {
    if ["", "na", "n/a", "nan", "null", "."]
        .iter()
        .any(|x| s.eq_ignore_ascii_case(x))
    {
        return Ok(None);
    }
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.)
        .map(Some)
        .ok_or_else(|| format!("invalid MW reading {s:?}"))
}

impl Reading {
    fn load(&self) -> Result<(f64, f64)> {
        let gross = meter(&self.demand_mw)?.ok_or("missing demand")?;
        let components = meter(&self.wind_mw)?
            .zip(meter(&self.solar_mw)?)
            .map(|(w, s)| w + s);
        let total = meter(&self.vre_mw)?;
        if total
            .zip(components)
            .is_some_and(|(a, b)| (a - b).abs() > 1e-6)
        {
            return Err("inconsistent renewable total".into());
        }
        Ok((
            gross,
            gross - total.or(components).ok_or("missing renewable supply")?,
        ))
    }
}

impl Profile {
    /// Read a contiguous window. Never bridge gaps by deleting intervals.
    pub fn window(self, input: impl Read, first: usize, hours: usize) -> Result<Case> {
        if hours == 0
            || first.checked_add(hours).is_none()
            || !self.scale.is_finite()
            || self.scale <= 0.
            || self.shares.iter().any(|x| !x.is_finite() || *x < 0.)
            || (self.shares.iter().sum::<f64>() - 1.).abs() > 1e-10
            || [self.spin_fraction, self.total_fraction]
                .iter()
                .any(|x| !(0.0..=1.0).contains(x))
        {
            return Err("invalid window, load scale, shares or reserve fractions".into());
        }
        let mut csv = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(input);
        let mut c = Case {
            plants: self.plants,
            network: self.network,
            demand: vec![],
            spin: vec![],
            total_reserve: vec![],
        };
        for (index, row) in csv.deserialize::<Reading>().enumerate() {
            let row = row.map_err(|e| e.to_string())?;
            if row.hour_idx != index {
                return Err(format!("expected hour {index}, got {}", row.hour_idx));
            }
            if index < first {
                continue;
            }
            let (gross, net) = row.load().map_err(|e| format!("hour {index}: {e}"))?;
            if !(gross * self.scale).is_finite() || !(net * self.scale).is_finite() {
                return Err(format!("hour {index}: load overflow"));
            }
            c.demand
                .push(self.shares.iter().map(|s| net * self.scale * s).collect());
            c.spin.push(gross * self.scale * self.spin_fraction);
            c.total_reserve
                .push(gross * self.scale * self.total_fraction);
            if c.demand.len() == hours {
                return Ok(c);
            }
        }
        Err(format!(
            "incomplete window: read {} of {hours} hours",
            c.demand.len()
        ))
    }
}
