use super::{model::*, plant::Local, *};
use std::collections::HashSet;

const EPS: f64 = 1e-6;
struct Row {
    t: usize,
    weights: Vec<f64>,
    spin: f64,
    supp: f64,
    lo: f64,
    hi: f64,
}
impl Row {
    fn factors(&self, bus: usize, n: usize) -> [(usize, f64); 3] {
        [
            (self.t, self.weights[bus]),
            (self.t + n, self.spin),
            (self.t + 2 * n, self.supp),
        ]
    }
    fn value(&self, bus: usize, n: usize, x: &[f64]) -> f64 {
        self.factors(bus, n).iter().map(|&(i, w)| w * x[i]).sum()
    }
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
struct System<'a> {
    c: &'a Case,
    n: usize,
    b: usize,
    local: Vec<Local>,
    rows: Vec<Row>,
    seen: HashSet<(usize, usize, usize)>,
}
fn finite(a: &[f64]) -> bool {
    a.iter().all(|v| v.is_finite())
}
impl<'a> System<'a> {
    fn new(c: &'a Case) -> Result<Self> {
        let n = c.demand.len();
        let b = c.demand.first().map_or(0, Vec::len);
        if n == 0
            || b == 0
            || c.plants.is_empty()
            || c.demand.iter().any(|d| d.len() != b || !finite(d))
            || [&c.spin, &c.total_reserve]
                .iter()
                .any(|a| a.len() != n || !finite(a) || a.iter().any(|v| *v < 0.))
            || c.plants
                .iter()
                .any(|p| p.bus >= b || !p.spin_offer.is_finite() || !p.supp_offer.is_finite())
        {
            return Err("invalid system dimensions, bus, demand or reserves".into());
        }
        if let Some(g) = &c.network {
            let l = g.ptdf.len();
            if l == 0
                || g.ptdf.iter().any(|r| r.len() != b || !finite(r))
                || [&g.normal, &g.emergency]
                    .iter()
                    .any(|a| a.len() != l || !finite(a) || a.iter().any(|v| *v <= 0.))
                || g.outages.len() != g.lodf.len()
                || g.outages.iter().collect::<HashSet<_>>().len() != g.outages.len()
                || g.outages
                    .iter()
                    .zip(&g.lodf)
                    .any(|(&o, r)| o >= l || r.len() != l || !finite(r) || (r[o] + 1.).abs() > 1e-9)
            {
                return Err("invalid PTDF, LODF, outage or line limit".into());
            }
        }
        let local = c
            .plants
            .iter()
            .enumerate()
            .map(|(i, p)| plant::build(p, n).map_err(|e| format!("plant {i}: {e}")))
            .collect::<Result<_>>()?;
        let mut rows = Vec::new();
        for (t, d) in c.demand.iter().enumerate() {
            let load = d.iter().sum();
            rows.push(Row {
                t,
                weights: vec![1.; b],
                spin: 0.,
                supp: 0.,
                lo: load,
                hi: load,
            });
            for (supp, lo) in [(0., c.spin[t]), (1., c.total_reserve[t])] {
                rows.push(Row {
                    t,
                    weights: vec![0.; b],
                    spin: 1.,
                    supp,
                    lo,
                    hi: INF,
                });
            }
        }
        Ok(Self {
            c,
            n,
            b,
            local,
            rows,
            seen: HashSet::new(),
        })
    }
    fn separate(&mut self, x: &[Vec<f64>]) -> Result<bool> {
        let Some(g) = &self.c.network else {
            return Ok(false);
        };
        let before = self.rows.len();
        let mut injection = vec![0.; self.b];
        let mut f = vec![0.; g.ptdf.len()];
        let mut post = f.clone();
        for (t, d) in self.c.demand.iter().enumerate() {
            for (a, b) in injection.iter_mut().zip(d) {
                *a = -b
            }
            for (p, s) in self.c.plants.iter().zip(x) {
                injection[p.bus] += s[t]
            }
            for (flow, h) in f.iter_mut().zip(&g.ptdf) {
                *flow = dot(h, &injection)
            }
            for k in 0..=g.outages.len() {
                let (flows, limits) = if k == 0 {
                    (f.as_slice(), &g.normal)
                } else {
                    post_flows(&f, &g.lodf[k - 1], f[g.outages[k - 1]], &mut post);
                    (post.as_slice(), &g.emergency)
                };
                for (l, (&flow, &limit)) in flows.iter().zip(limits).enumerate() {
                    if flow.abs() <= limit + EPS {
                        continue;
                    }
                    if !self.seen.insert((t, k, l)) {
                        return Err(format!(
                            "persistent flow violation at hour {t}, scenario {k}, line {l}"
                        ));
                    }
                    let mut weights = g.ptdf[l].clone();
                    if k != 0 {
                        for (w, h) in weights.iter_mut().zip(&g.ptdf[g.outages[k - 1]]) {
                            *w += g.lodf[k - 1][l] * h
                        }
                    }
                    let load = dot(&weights, d);
                    self.rows.push(Row {
                        t,
                        weights,
                        spin: 0.,
                        supp: 0.,
                        lo: load - limit,
                        hi: load + limit,
                    });
                }
            }
        }
        Ok(before != self.rows.len())
    }
    fn commitment(&mut self) -> Result<(Vec<Vec<f64>>, Option<Solution>)> {
        let mut m = Model::default();
        let offsets: Vec<_> = self.local.iter().map(|p| m.append(&p.m)).collect();
        let start = m.rows.len();
        let mut added = 0;
        loop {
            for r in &self.rows[added..] {
                let a = self
                    .c
                    .plants
                    .iter()
                    .zip(&offsets)
                    .flat_map(|(p, &o)| r.factors(p.bus, self.n).map(|(j, v)| (j + o, v)))
                    .filter(|e| e.1 != 0.)
                    .collect();
                m.row(r.lo, a, r.hi)
            }
            added = self.rows.len();
            let sol = m.solve(&[])?;
            let x: Vec<_> = offsets
                .iter()
                .zip(&self.local)
                .map(|(&o, p)| sol.x[o..o + p.m.vars.len()].to_vec())
                .collect();
            if !self.separate(&x)? {
                // Coincident primal bounds certify that these LP prices support
                // the integer schedule. Still check each plant's best response.
                for var in &mut m.vars {
                    var.2 = false;
                }
                let lp = m.solve(&[])?;
                let certificate = if (lp.cost - sol.cost).abs() <= EPS {
                    let dual = &lp.dual[start..];
                    let prices = self.prices(dual);
                    let mut values: Vec<_> = x
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            cost(&self.local[i], v) - dot(&prices[self.c.plants[i].bus], v)
                        })
                        .collect();
                    values.extend_from_slice(dual);
                    Some(Solution {
                        x: vec![],
                        cost: sol.cost,
                        dual: values,
                    })
                } else {
                    None
                };
                return Ok((x, certificate));
            }
        }
    }
    fn master(&self, pool: &[Vec<Column>]) -> Result<(Solution, Vec<Vec<f64>>)> {
        let mut m = Model::default();
        let mut ids = Vec::new();
        for group in pool {
            let a: Terms = group
                .iter()
                .map(|col| (m.var(col.cost, INF, false), 1.))
                .collect();
            ids.push(a.clone());
            m.eq(a, 1.);
        }
        for r in &self.rows {
            let mut a = vec![];
            for (i, group) in pool.iter().enumerate() {
                for (j, col) in group.iter().enumerate() {
                    let v = r.value(self.c.plants[i].bus, self.n, &col.x);
                    if v != 0. {
                        a.push((ids[i][j].0, v))
                    }
                }
            }
            m.row(r.lo, a, r.hi);
        }
        let s = m.solve(&[])?;
        let mut x = vec![vec![0.; 3 * self.n]; pool.len()];
        for (i, group) in pool.iter().enumerate() {
            for (j, col) in group.iter().enumerate() {
                let lambda = s.x[ids[i][j].0];
                for (v, y) in x[i].iter_mut().zip(&col.x) {
                    *v += lambda * y
                }
            }
        }
        Ok((s, x))
    }
    fn prices(&self, dual: &[f64]) -> Vec<Vec<f64>> {
        (0..self.b)
            .map(|b| {
                let mut p = vec![0.; 3 * self.n];
                for (row, d) in self.rows.iter().zip(dual) {
                    for (j, w) in row.factors(b, self.n) {
                        p[j] += w * d
                    }
                }
                p
            })
            .collect()
    }
}
struct Column {
    x: Vec<f64>,
    cost: f64,
}
fn cost(local: &Local, x: &[f64]) -> f64 {
    local.m.vars.iter().zip(x).map(|(v, q)| v.0 * q).sum()
}

/// Solve the integer schedule, then certify the plant convex-hull dual by MILP pricing.
pub fn solve(c: &Case) -> Result<Report> {
    let mut sys = System::new(c)?;
    let (x, mut certificate) = sys.commitment()?;
    let n = sys.n;
    let mut pool: Vec<_> = x
        .iter()
        .zip(&sys.local)
        .map(|(v, l)| {
            vec![Column {
                x: v[..3 * n].to_vec(),
                cost: cost(l, v),
            }]
        })
        .collect();
    for it in 1..=10000 {
        let master = if let Some(s) = certificate.take() {
            s
        } else {
            let (s, mix) = sys.master(&pool)?;
            if sys.separate(&mix)? {
                continue;
            }
            s
        };
        let prices = sys.prices(&master.dual[pool.len()..]);
        let mut plants = vec![];
        let mut improving = false;
        let mut bound = master.cost;
        for (i, local) in sys.local.iter().enumerate() {
            let price = &prices[c.plants[i].bus];
            let best = local.m.solve(price)?;
            let rc = best.cost - master.dual[i];
            bound += rc.min(0.);
            if rc < -EPS {
                improving = true;
                pool[i].push(Column {
                    x: best.x[..3 * n].to_vec(),
                    cost: cost(local, &best.x),
                });
                continue;
            }
            let v = &x[i];
            let cost = pool[i][0].cost;
            let profit = dot(price, v) - cost;
            plants.push(Dispatch {
                cost,
                profit,
                lost_opportunity: (-best.cost - profit).max(0.),
                make_whole: (-profit).max(0.),
                mw: v[..n].to_vec(),
                spin: v[n..2 * n].to_vec(),
                supplemental: v[2 * n..3 * n].to_vec(),
                mode: (0..n)
                    .map(|t| local.modes.iter().position(|ids| v[ids[t][0]] > 0.5))
                    .collect(),
            });
        }
        if !improving {
            return Ok(Report {
                cost: plants.iter().map(|p| p.cost).sum(),
                hull_cost: master.cost,
                dual_bound: bound,
                uplift: plants.iter().map(|p| p.lost_opportunity).sum(),
                energy_price: (0..n)
                    .map(|t| prices.iter().map(|p| p[t]).collect())
                    .collect(),
                spin_price: prices[0][n..2 * n].to_vec(),
                supplemental_price: prices[0][2 * n..].to_vec(),
                plants,
                cuts: sys.seen.len(),
                pricing_iterations: it,
            });
        }
    }
    Err("pricing iteration limit reached".into())
}
