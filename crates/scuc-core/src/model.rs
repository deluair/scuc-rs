use super::Result;
use highs::{HighsModelStatus, RowProblem, Sense};
pub type Terms = Vec<(usize, f64)>;
pub const INF: f64 = f64::INFINITY;
#[derive(Default)]
pub struct Model {
    pub vars: Vec<(f64, f64, bool)>,
    pub rows: Vec<(f64, Terms, f64)>,
}
pub struct Solution {
    pub x: Vec<f64>,
    pub dual: Vec<f64>,
    pub cost: f64,
    pub lower: f64,
}
impl Model {
    pub fn var(&mut self, c: f64, max: f64, int: bool) -> usize {
        let j = self.vars.len();
        self.vars.push((c, max, int));
        j
    }
    pub fn row(&mut self, l: f64, a: Terms, h: f64) {
        self.rows.push((l, a, h))
    }
    pub fn eq(&mut self, a: Terms, b: f64) {
        self.row(b, a, b)
    }
    pub fn le(&mut self, a: Terms, b: f64) {
        self.row(-INF, a, b)
    }
    pub fn append(&mut self, m: &Model) -> usize {
        let off = self.vars.len();
        self.vars.extend(&m.vars);
        for (l, a, h) in &m.rows {
            self.row(*l, a.iter().map(|&(j, v)| (off + j, v)).collect(), *h)
        }
        off
    }
    // Homogenize x in the continuous dispatch set as y=lambda*x.
    // All local rows are equalities or upper bounds, all variables nonnegative.
    pub fn dispatch_copy(&mut self, local: &Model, x: &[f64], lambda: usize) -> usize {
        let off = self.vars.len();
        for (&(cost, max, binary), &value) in local.vars.iter().zip(x) {
            let j = self.var(cost, INF, false);
            if binary {
                self.eq(vec![(j, 1.), (lambda, -value.round())], 0.)
            } else if max.is_finite() {
                self.le(vec![(j, 1.), (lambda, -max)], 0.)
            }
        }
        for (l, a, h) in &local.rows {
            debug_assert!(l == h || *l == -INF);
            let mut terms: Terms = a.iter().map(|&(j, v)| (off + j, v)).collect();
            terms.push((lambda, -h));
            self.row(if l == h { 0. } else { -INF }, terms, 0.);
        }
        off
    }
    pub fn solve(&self, prices: &[f64]) -> Result<Solution> {
        let mut p = RowProblem::new();
        let cols: Vec<_> = self
            .vars
            .iter()
            .enumerate()
            .map(|(i, &(c, max, int))| {
                p.add_column_with_integrality(
                    c - prices.get(i).copied().unwrap_or_default(),
                    0.0..=max,
                    int,
                )
            })
            .collect();
        for (l, a, h) in &self.rows {
            p.add_row(
                *l..=*h,
                a.iter().filter(|e| e.1 != 0.).map(|&(i, v)| (cols[i], v)),
            )
        }
        let mut m = p
            .try_optimise(Sense::Minimise)
            .map_err(|e| format!("matrix: {e:?}"))?;
        m.make_quiet();
        m.set_option("threads", 1);
        m.set_option("mip_rel_gap", 0.0);
        m.set_option("mip_abs_gap", 1e-8);
        m.set_option("mip_feasibility_tolerance", 1e-8);
        let s = m.try_solve().map_err(|e| format!("solve: {e:?}"))?;
        if s.status() != HighsModelStatus::Optimal {
            return Err(format!("optimization: {:?}", s.status()));
        }
        let v = s.get_solution();
        let cost = s.objective_value();
        let lower = if self.vars.iter().any(|v| v.2) {
            s.double_info_value(c"mip_dual_bound")
                .map_err(|_| "missing MILP bound")?
                .min(cost)
        } else {
            cost
        };
        if !cost.is_finite()
            || !lower.is_finite()
            || v.columns()
                .iter()
                .chain(v.dual_rows())
                .any(|x| !x.is_finite())
        {
            return Err("nonfinite solution".into());
        }
        Ok(Solution {
            lower,
            x: v.columns().to_vec(),
            dual: v.dual_rows().to_vec(),
            cost,
        })
    }
}
