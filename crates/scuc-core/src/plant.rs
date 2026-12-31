use super::{Plant, Result, Unit, model::*};

pub struct Local {
    pub m: Model,
    pub modes: Vec<Vec<[usize; 4]>>,
}
fn validate(u: &Unit) -> bool {
    let max = u.maximum();
    u.initial_hours != 0
        && u.min_up > 0
        && u.min_down > 0
        && [
            u.minimum,
            u.ramp_up,
            u.ramp_down,
            u.spin_cap,
            u.supp_cap,
            u.initial_mw,
            max,
        ]
        .into_iter()
        .all(|x| x.is_finite() && x >= 0.)
        && [u.start_limit, u.stop_limit]
            .iter()
            .all(|x| (u.minimum..=max).contains(x))
        && (if u.initial_hours > 0 {
            (u.minimum..=max).contains(&u.initial_mw)
        } else {
            u.initial_mw == 0.
        })
        && u.blocks.iter().all(|&(w, c)| w > 0. && c.is_finite())
        && u.blocks.windows(2).all(|w| w[0].1 <= w[1].1)
        && u.starts
            .first()
            .is_some_and(|s| s.0 >= 1 && s.0 <= u.min_down)
        && u.starts.windows(2).all(|w| w[0].0 < w[1].0)
        && u.starts.iter().all(|s| s.1.is_finite())
        && u.fixed.is_finite()
        && u.stop_cost.is_finite()
        && u.start_path
            .iter()
            .chain(&u.stop_path)
            .all(|x| (0.0..=u.minimum).contains(x))
        && u.start_path.windows(2).all(|w| w[0] <= w[1])
        && u.stop_path.windows(2).all(|w| w[0] >= w[1])
}

pub fn build(p: &Plant, n: usize) -> Result<Local> {
    let k = p.modes.len();
    if k == 0
        || p.modes.iter().any(|u| !validate(u))
        || p.transitions
            .iter()
            .any(|&(i, j)| i >= k || j >= k || i == j)
        || p.modes.iter().filter(|u| u.initial_hours > 0).count() > 1
    {
        return Err("invalid mode parameters, initial state or graph".into());
    }
    let mut m = Model::default();
    // First 3n columns are the projection used by both system masters.
    for _ in 0..3 * n {
        m.var(0., INF, false);
    }
    let mut balances: Vec<Terms> = (0..3 * n).map(|i| vec![(i, -1.)]).collect();
    let mut occupied = vec![Terms::new(); n];
    let mut modes = Vec::new();
    for u in &p.modes {
        let on = f64::from(u.initial_hours > 0);
        let age = u.initial_hours.unsigned_abs() as usize;
        let max = u.maximum();
        let ids: Vec<_> = (0..n)
            .map(|_| {
                [
                    m.var(u.fixed, 1., true),
                    m.var(0., 1., true),
                    m.var(u.stop_cost, 1., true),
                    m.var(0., max, false),
                ]
            })
            .collect();
        for (t, &[y, v, w, g]) in ids.iter().enumerate() {
            let mut logic = vec![(y, 1.), (v, -1.), (w, 1.)];
            if t > 0 {
                logic.push((ids[t - 1][0], -1.))
            }
            m.eq(logic, if t == 0 { on } else { 0. });
            if t < (if on > 0. { u.min_up } else { u.min_down }).saturating_sub(age) {
                m.eq(vec![(y, 1.)], on)
            }
            for (j, len, sign, rhs) in [(1, u.min_up, -1., 0.), (2, u.min_down, 1., 1.)] {
                let mut a = vec![(y, sign)];
                a.extend(
                    ids[(t + 1).saturating_sub(len)..=t]
                        .iter()
                        .map(|id| (id[j], 1.)),
                );
                m.le(a, rhs);
            }
            // A start selects exactly the band containing the latest shutdown.
            let mut bands = vec![(v, -1.)];
            for (i, &(lag, c)) in u.starts.iter().enumerate() {
                let z = m.var(c, 1., false);
                bands.push((z, 1.));
                // The last band has no upper age bound. Earlier bands
                // need a shutdown in their half-open lag window.
                if let Some(&(end, _)) = u.starts.get(i + 1) {
                    let mut eligible = vec![(z, 1.)];
                    for d in lag..end.min(t + 1) {
                        eligible.push((ids[t - d][2], -1.))
                    }
                    m.le(
                        eligible,
                        f64::from(on == 0. && (lag..end).contains(&(age + t))),
                    );
                }
                if lag > u.min_down {
                    for d in u.min_down.saturating_add(1)..=lag.min(t) {
                        m.le(vec![(z, 1.), (ids[t - d][0], 1.)], 1.)
                    }
                    if lag > t && (on > 0. || age + t < lag) {
                        m.eq(vec![(z, 1.)], 0.)
                    }
                }
            }
            m.eq(bands, 0.);
            let s = m.var(p.spin_offer, u.spin_cap, false);
            let r = m.var(p.supp_offer, u.supp_cap, false);
            // Perspective bounds strengthen the relaxation for fractional
            // commitment even when headroom exceeds the product-specific cap.
            m.le(vec![(s, 1.), (y, -u.spin_cap)], 0.);
            m.le(vec![(r, 1.), (y, -u.supp_cap)], 0.);
            balances[t].push((g, 1.));
            balances[n + t].push((s, 1.));
            balances[2 * n + t].push((r, 1.));
            occupied[t].push((y, 1.));
            let mut energy = vec![(g, 1.), (y, -u.minimum)];
            for &(width, c) in &u.blocks {
                let x = m.var(c, width, false);
                energy.push((x, -1.));
                m.le(vec![(x, 1.), (y, -width)], 0.);
            }
            m.eq(energy, 0.);
            let mut cap = vec![(g, 1.), (s, 1.), (r, 1.), (y, -max)];
            cap.push((v, max - u.start_limit));
            m.le(cap.clone(), 0.);
            if t + 1 < n {
                if u.min_up == 1 {
                    cap.pop();
                }
                cap.push((ids[t + 1][2], max - u.stop_limit));
                m.le(cap, 0.);
            }
            let mut up = vec![(g, 1.), (s, 1.), (r, 1.), (v, -u.start_limit)];
            let mut down = vec![(g, -1.), (y, -u.ramp_down), (w, -u.stop_limit)];
            if t > 0 {
                up.extend([(ids[t - 1][3], -1.), (ids[t - 1][0], -u.ramp_up)]);
                down.push((ids[t - 1][3], 1.));
                m.le(up, 0.);
                m.le(down, 0.);
            } else {
                m.le(up, u.initial_mw + on * u.ramp_up);
                m.le(down, -u.initial_mw)
            }
            if t < u.start_path.len() {
                m.eq(vec![(v, 1.)], 0.)
            } else {
                for (i, &mw) in u.start_path.iter().enumerate() {
                    let h = t - u.start_path.len() + i;
                    occupied[h].push((v, 1.));
                    balances[h].push((v, mw));
                }
            }
            for (i, &mw) in u.stop_path.iter().take(n - t).enumerate() {
                occupied[t + i].push((w, 1.));
                balances[t + i].push((w, mw));
            }
        }
        modes.push(ids);
    }
    for a in occupied {
        m.le(a, 1.)
    }
    for a in balances {
        m.eq(a, 0.)
    }
    for (i, from) in modes.iter().enumerate() {
        for (j, to) in modes.iter().enumerate() {
            if i == j || p.transitions.contains(&(i, j)) {
                continue;
            }
            if p.modes[i].initial_hours > 0 {
                m.eq(vec![(to[0][0], 1.)], 0.)
            }
            for t in 1..n {
                m.le(vec![(from[t - 1][0], 1.), (to[t][0], 1.)], 1.)
            }
        }
    }
    Ok(Local { m, modes })
}
