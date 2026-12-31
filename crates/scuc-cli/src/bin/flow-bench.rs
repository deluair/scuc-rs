use scuc_core::{TILE, screen_tile};
use std::{env, fs, hint::black_box, time::Instant};

fn main() {
    let args: Vec<_> = env::args().collect();
    let n: usize = args[1].parse().unwrap();
    let k: usize = args[2].parse().unwrap();
    let bytes = fs::read(&args[3]).unwrap();
    assert_eq!(bytes.len() % 8, 0);
    let data: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .copied()
        .map(f64::from_le_bytes)
        .collect();
    let (limits, rest) = data.split_at(n);
    let (cases, flows) = rest.split_at(k * (n + 1));
    let tiles = flows.as_chunks::<TILE>();
    assert!(tiles.1.is_empty() && tiles.0.len().is_multiple_of(n));
    let mut output = vec![[0.; TILE]; tiles.0.len() / n * k];
    for run in 0..9 {
        let start = Instant::now();
        std::thread::scope(|scope| {
            let batch = (tiles.0.len() / n).div_ceil(4);
            for (input, peaks) in tiles.0.chunks(batch * n).zip(output.chunks_mut(batch * k)) {
                scope.spawn(move || {
                    for (base, out) in input.chunks_exact(n).zip(peaks.chunks_exact_mut(k)) {
                        for (row, peak) in cases.chunks_exact(n + 1).zip(out) {
                            *peak = screen_tile(base, &row[1..], &base[row[0] as usize], limits);
                        }
                    }
                });
            }
        });
        black_box(&output);
        if run >= 2 {
            println!("{}", start.elapsed().as_nanos())
        }
    }
    fs::write(
        &args[4],
        output
            .into_iter()
            .flatten()
            .flat_map(f64::to_le_bytes)
            .collect::<Vec<_>>(),
    )
    .unwrap()
}
