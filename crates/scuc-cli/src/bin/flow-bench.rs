use scuc_core::post_flows;
use std::{env, fs, hint::black_box, time::Instant};

fn main() {
    let args: Vec<_> = env::args().collect();
    let n: usize = args[1].parse().unwrap();
    let bytes = fs::read(&args[2]).unwrap();
    let values: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .copied()
        .map(f64::from_le_bytes)
        .collect();
    let (base, scenarios) = values.split_at(n);
    assert_eq!(scenarios.len() % (n + 1), 0);
    let mut output = vec![0.; n * (scenarios.len() / (n + 1))];
    let mut rows: Vec<_> = scenarios
        .chunks_exact(n + 1)
        .zip(output.chunks_exact_mut(n))
        .map(|(row, out)| (&row[1..], row[0], out))
        .collect();

    for run in 0..16 {
        let start = Instant::now();
        for _ in 0..2000 {
            for (lodf, lost, out) in &mut rows {
                post_flows(base, lodf, *lost, out);
            }
            black_box(&rows);
        }
        if run >= 5 {
            println!("{}", start.elapsed().as_nanos())
        }
    }
    fs::write(
        &args[3],
        output
            .into_iter()
            .flat_map(f64::to_le_bytes)
            .collect::<Vec<_>>(),
    )
    .unwrap()
}
