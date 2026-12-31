//! Lossless branches with positive series reactance and fixed tap ratios.
use super::{Network, Result};
use nalgebra::DMatrix;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub from: usize,
    pub to: usize,
    pub reactance: f64,
    pub tap: f64,
    pub normal: f64,
    pub emergency: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub buses: usize,
    pub slack: usize,
    pub lines: Vec<Branch>,
    /// Omit to request every outage. Islanding requests fail explicitly.
    pub outages: Option<Vec<usize>>,
}

impl Grid {
    pub fn factors(&self) -> Result<Network> {
        let n = self.buses;
        let l = self.lines.len();
        if n < 2 || self.slack >= n || l < n - 1 {
            return Err("invalid or disconnected grid".into());
        }
        let mut a = DMatrix::<f64>::zeros(l, n - 1);
        let mut b = a.clone();
        let col = |j: usize| j - usize::from(j > self.slack);
        for (i, line) in self.lines.iter().enumerate() {
            let x = line.reactance * line.tap;
            if line.from == line.to
                || line.from >= n
                || line.to >= n
                || [
                    line.reactance,
                    line.tap,
                    line.normal,
                    line.emergency,
                    x,
                    x.recip(),
                ]
                .iter()
                .any(|v| !v.is_finite() || *v <= 0.)
            {
                return Err(format!("invalid branch {i}"));
            }
            for (j, sign) in [(line.from, 1.), (line.to, -1.)] {
                if j != self.slack {
                    a[(i, col(j))] = sign;
                    b[(i, col(j))] = sign / x;
                }
            }
        }
        let bus = a.transpose() * &b;
        if !bus.iter().all(|v| v.is_finite()) {
            return Err("susceptance overflow".into());
        }
        let svd = bus
            .try_svd(true, true, 1e-14, 10000)
            .ok_or("grid SVD failed")?;
        let tol = svd.singular_values.max() * 1e-12;
        if svd.rank(tol) != n - 1 {
            return Err("disconnected or ill-conditioned grid".into());
        }
        let h = svd.solve(&b.transpose(), tol)?.transpose();
        let residual = a.transpose() * &h - DMatrix::identity(n - 1, n - 1);
        if residual.iter().any(|x| !x.is_finite() || x.abs() > 1e-8) {
            return Err("PTDF residual too large".into());
        }
        let ptdf: Vec<Vec<_>> = (0..l)
            .map(|i| {
                (0..n)
                    .map(|j| if j == self.slack { 0. } else { h[(i, col(j))] })
                    .collect()
            })
            .collect();
        let outages = self.outages.clone().unwrap_or_else(|| (0..l).collect());
        let mut seen = vec![false; l];
        let mut lodf = Vec::new();
        for &k in &outages {
            if k >= l || seen[k] {
                return Err(format!("invalid or duplicate outage {k}"));
            }
            seen[k] = true;
            let line = &self.lines[k];
            let transfer = |i: usize| ptdf[i][line.from] - ptdf[i][line.to];
            let denom = 1. - transfer(k);
            if denom <= 1e-9 {
                return Err(format!("islanding or unstable outage {k}"));
            }
            lodf.push(
                (0..l)
                    .map(|i| if i == k { -1. } else { transfer(i) / denom })
                    .collect(),
            );
        }
        Ok(Network {
            ptdf,
            lodf,
            outages,
            normal: self.lines.iter().map(|v| v.normal).collect(),
            emergency: self.lines.iter().map(|v| v.emergency).collect(),
        })
    }
}
