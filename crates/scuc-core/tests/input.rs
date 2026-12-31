use scuc_core::*;

fn profile() -> Profile {
    Profile {
        shares: vec![0.2, 0.8],
        plants: vec![],
        network: None,
        scale: 0.5,
        spin_fraction: 0.1,
        total_fraction: 0.2,
    }
}

#[test]
fn csv_readings_and_windows() {
    let csv =
        b"hour_idx,demand_mw,wind_mw,solar_mw,vre_mw\n0,NA,,,2\n1,100,10,20,NaN\n2,100,NA,,110\n";
    let c = profile().window(csv.as_slice(), 1, 2).unwrap();
    assert_eq!(c.demand, vec![vec![7., 28.], vec![-1., -4.]]);
    assert_eq!(c.spin, vec![5.; 2]);
    assert_eq!(c.total_reserve, vec![10.; 2]);
    for (first, n) in [(0, 1), (1, 0), (1, 3), (usize::MAX, 1)] {
        assert!(profile().window(csv.as_slice(), first, n).is_err());
    }
    for bad in [
        "0,1,1,1,9",
        "0,1,NaN,0,",
        "0,inf,0,0,",
        "0,5,-1,0,",
        "2,5,0,0,",
    ] {
        let text = format!("hour_idx,demand_mw,wind_mw,solar_mw,vre_mw\n{bad}");
        assert!(profile().window(text.as_bytes(), 0, 1).is_err());
    }
}

fn line(from: usize, to: usize) -> Branch {
    Branch {
        from,
        to,
        reactance: 0.1,
        tap: 1.,
        normal: 20.,
        emergency: 25.,
    }
}

#[test]
fn rank_and_outage_guards() {
    let mut grid = Grid {
        buses: 3,
        slack: 1,
        lines: vec![line(0, 1), line(0, 1)],
        outages: None,
    };
    assert!(grid.factors().err().unwrap().contains("disconnected"));
    grid.lines.push(line(1, 2));
    assert!(grid.factors().err().unwrap().contains("islanding"));
    grid.outages = Some(vec![1]);
    let g = grid.factors().unwrap();
    assert!((g.ptdf[0][0] - 0.5).abs() < 1e-12);
    assert_eq!(g.ptdf[0][1], 0.);
    assert!((g.lodf[0][0] - 1.).abs() < 1e-12);
    assert_eq!(g.lodf[0][1], -1.);
    grid.outages = Some(vec![0, 0]);
    assert!(grid.factors().is_err());
    grid.lines[0].tap = 0.;
    assert!(grid.factors().is_err());
}

#[test]
fn signed_excess_agrees_with_scalar_sweep() {
    let base = [
        [-30.; TILE],
        std::array::from_fn(|i| (i as f64 - 7.) * 4.),
        [2.; TILE],
    ];
    let factors = [-0.5, -1., 0.25];
    let limits = [31., 8., 6.];
    let peak = screen_tile(&base, &factors, &base[1], &limits);
    for (j, &value) in peak.iter().enumerate() {
        let mut out = [0.; 3];
        post_flows(
            &[base[0][j], base[1][j], base[2][j]],
            &factors,
            base[1][j],
            &mut out,
        );
        assert_eq!(
            value,
            out.iter()
                .zip(limits)
                .map(|(f, l)| f.abs() - l)
                .fold(f64::NEG_INFINITY, f64::max)
        );
    }
}
