use scuc_core::*;

// PGLib-UC rts_gmlc/2020-01-27.json, 115_STEAM_1.
// Boundary conditions below are algebraic tests, not historical operations.
fn steam() -> Unit {
    Unit {
        minimum: 5.,
        blocks: vec![
            (2.33, 290.10 / 2.33),
            (2.34, 292.62 / 2.34),
            (2.33, 311.38 / 2.33),
        ],
        fixed: 897.29,
        stop_cost: 0.,
        starts: vec![(2, 393.28), (4, 455.37), (12, 703.76)],
        min_up: 4,
        min_down: 2,
        ramp_up: 20.,
        ramp_down: 20.,
        start_limit: 5.,
        stop_limit: 5.,
        start_path: vec![],
        stop_path: vec![],
        initial_hours: -168,
        initial_mw: 0.,
        spin_cap: 7.,
        supp_cap: 7.,
    }
}
fn case(mw: &[f64]) -> Case {
    Case {
        demand: mw.iter().map(|&x| vec![x]).collect(),
        spin: vec![0.; mw.len()],
        total_reserve: vec![0.; mw.len()],
        plants: vec![Plant {
            bus: 0,
            modes: vec![steam()],
            transitions: vec![],
            spin_offer: 0.,
            supp_offer: 0.,
        }],
        network: None,
    }
}
fn close(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-5, "{x} != {y}")
}
#[test]
fn startup_bands_and_facets() {
    for (age, fee) in [
        (2, 393.28),
        (3, 393.28),
        (4, 455.37),
        (11, 455.37),
        (12, 703.76),
    ] {
        let mut c = case(&[5.]);
        c.plants[0].modes[0].initial_hours = -age;
        close(solve(&c).unwrap().cost, 897.29 + fee)
    }
    for load in [
        &[5., 0.][..],
        &[5., 5., 5., 5., 0., 5.],
        &[5., 5., 5., 12., 0.],
        &[12.],
    ] {
        assert!(solve(&case(load)).err().unwrap().contains("Infeasible"));
    }
    let r = solve(&case(&[5., 5., 5., 5., 0., 0., 5.])).unwrap();
    close(r.cost, 5. * 897.29 + 703.76 + 393.28);
}
#[test]
fn trajectory_and_reserve() {
    let mut c = case(&[2., 5., 5., 5., 5., 2., 0.]);
    let u = &mut c.plants[0].modes[0];
    u.start_path = vec![2.];
    u.stop_path = vec![2.];
    c.spin[2] = 2.;
    c.total_reserve[2] = 7.;
    let r = solve(&c).unwrap();
    let p = &r.plants[0];
    assert_eq!(
        p.mode,
        vec![None, Some(0), Some(0), Some(0), Some(0), None, None]
    );
    close(p.spin[2] + p.supplemental[2], 7.);
    assert!(p.spin[2] >= 2. - 1e-6);
    c.total_reserve[2] += 1.;
    assert!(solve(&c).is_err());
}
#[test]
fn graph_and_initial_obligation() {
    let mut c = case(&[5.]);
    let mut first = steam();
    first.initial_hours = 4;
    first.initial_mw = 5.;
    first.fixed *= 2.;
    c.plants[0].modes.insert(0, first);
    close(solve(&c).unwrap().cost, 2. * 897.29);
    c.plants[0].transitions.push((0, 1));
    close(solve(&c).unwrap().cost, 897.29 + 703.76);
    c.plants[0].modes[0].initial_hours = 1;
    close(solve(&c).unwrap().cost, 2. * 897.29);
}
#[test]
fn parallel_line_outage() {
    let mut c = case(&[0.]);
    c.demand[0].push(10.);
    let mut local = c.plants[0].clone();
    local.bus = 1;
    local.modes[0].fixed *= 2.;
    c.plants.push(local);
    for p in &mut c.plants {
        p.modes[0].start_limit = 12.;
    }
    c.network = Some(Network {
        normal: vec![5.; 2],
        emergency: vec![5.; 2],
        ptdf: vec![vec![0.5, 0.]; 2],
        outages: vec![0, 1],
        lodf: vec![vec![-1., 1.], vec![1., -1.]],
    });
    let r = solve(&c).unwrap();
    assert!(r.cuts >= 1);
    close(r.plants[0].mw[0], 0.);
    close(r.plants[1].mw[0], 10.);
    assert!(r.energy_price[0][1] > r.energy_price[0][0]);
    c.network.as_mut().unwrap().lodf[0][0] = 0.;
    assert!(solve(&c).is_err());
}
#[test]
fn hourly_horizons() {
    for n in [24, 168] {
        let mut c = case(&vec![12.; n]);
        let u = &mut c.plants[0].modes[0];
        u.initial_hours = 4;
        u.initial_mw = 12.;
        let r = solve(&c).unwrap();
        close(r.cost, 1791.39 * n as f64);
        close(r.hull_cost, r.cost);
        close(r.uplift, 0.);
    }
}

#[test]
fn initial_ramp_and_reserve_prices() {
    let mut c = case(&[5.]);
    let p = &mut c.plants[0];
    p.spin_offer = 3.;
    p.supp_offer = 1.;
    let u = &mut p.modes[0];
    u.initial_hours = 1;
    u.initial_mw = 5.;
    u.ramp_up = 5.;
    c.spin[0] = 2.;
    c.total_reserve[0] = 4.;
    let r = solve(&c).unwrap();
    close(r.spin_price[0], 3.);
    close(r.supplemental_price[0], 1.);
    close(r.plants[0].spin[0], 2.);
    close(r.plants[0].supplemental[0], 2.);
    c.total_reserve[0] = 6.;
    assert!(solve(&c).is_err());
    c.total_reserve[0] = 0.;
    c.spin[0] = 0.;
    c.plants[0].modes[0].initial_mw = 12.;
    c.plants[0].modes[0].ramp_down = 5.;
    assert!(solve(&c).is_err());
}

#[test]
fn invalid_fleet_and_overflow_are_errors() {
    let mut c = case(&[5.]);
    c.plants[0].modes[0].blocks[1].1 = 1.;
    assert!(solve(&c).is_err());
    let mut c = case(&[5.]);
    c.plants[0].modes[0].min_down = usize::MAX;
    c.plants[0].modes[0].initial_hours = i32::MIN;
    assert!(solve(&c).is_err());
    let mut c = case(&[5.]);
    c.demand[0] = vec![f64::MAX; 2];
    assert!(solve(&c).is_err());
    c.demand[0] = vec![f64::NAN];
    assert!(solve(&c).is_err());
}

#[test]
fn latest_shutdown_beats_older_cold_band() {
    let mut c = case(&[5., 0., 0., 5.]);
    let u = &mut c.plants[0].modes[0];
    u.min_up = 1;
    // Nonmonotone fees expose formulations that select the cheapest eligible history.
    u.starts = vec![(2, 500.), (4, 200.), (12, 50.)];
    let r = solve(&c).unwrap();
    close(r.cost, 2. * 897.29 + 50. + 500.);
    close(r.uplift, r.plants[0].lost_opportunity);
    close(r.make_whole, r.plants[0].make_whole);
    close(r.pricing_gap, r.hull_cost - r.dual_bound);
}
