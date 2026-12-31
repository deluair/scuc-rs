# Codebase ledger

## 2026-12-31 · SCUC v2

| Path | Responsibility and checks |
|---|---|
| `crates/scuc-core/src/lib.rs` | Public types, scalar post-flow API and 16-hour screening kernel. AArch64 uses NEON absolute differences. Other targets use the scalar definition. |
| `grid.rs` | Positive-reactance DC topology, slack removal, rank-revealing SVD, PTDF conservation check and guarded LODF denominators. |
| `profile.rs` | Contiguous CSV windows, missing-value handling, consistent renewable totals, scaled bus allocations and gross-demand reserves. |
| `model.rs` | Sparse HiGHS interface, optimal status and finite solution checks, MILP lower bounds and scaled fixed-commitment dispatch polytope. |
| `plant.rs` | First 3T columns project energy and reserve products. Lag bands are half-open. Transition paths consume occupancy. Per-product caps scale with commitment. |
| `system.rs` | Integer commitment, screened lazy cuts, compact certificate or schedule master and plant best responses. Check balance, reserve adequacy and pricing bounds. |
| `crates/scuc-cli/src` | Case files and stdin, profile and factors commands, scoped parallel benchmark driver. |
| `data/`, `scripts/extract.py` | [Input inventory](../data/MANIFEST.md), upstream hashes and six-year extraction. Separate complete historical snapshots from contiguous commitment windows. |
| `benchmarks/check.py`, `oracle.py` | SciPy state-network and enumeration objectives, independent DC contingency solves, data alignment and output parity. |
| `benchmarks/reference.c`, `reference.R` | Pthread and vectorized R implementations of maximum signed emergency overload. |
| `scripts/verify.sh`, `benchmarks/report.py` | Local release checks and fresh timing receipt. Only `--record` updates the published JSON and README table. |

## Evidence

- The original benchmark repeated one case118 flow vector. The [current receipt](../benchmarks/results.json) covers 104,991 observations and 16 selected outages. Verification also checks the original 177 non-islanding outages against independent nodal solves.
- In the first 24 ERCOT hours, the original schedule-only master took 234 iterations. Including feasible dispatch for the incumbent commitment and strengthening reserve bounds reduced that to 12. The integer and hull objectives agree with the SciPy state-network formulation within 1e-10. The 168-hour PJM window closes at the compact LP certificate.
- The two-hour PGLib-UC generator test exercises a positive convexification gap. Eleven Rust integration tests cover lag bands including nonmonotone fees, initial state and ramp constraints, minimum durations, trajectory occupancy, directed switches, reserves, thermal cuts, long horizons, malformed inputs, topology rank, islands and vector screening.
- Verification runs formatting, release Clippy with warnings denied, release tests, native builds, data and workflow checks, objective and settlement checks and four in-process timing runs of seven samples each.

## Remaining limitations

Full ISO fleet solve time and tariff-specific settlement validation remain open. Network screening assumes preventive, fixed-injection DC outages. The dense SVD is intended for moderate networks. The historical stress mapping and the small illustrative dispatch fleet do not reconstruct actual ISO generation schedules.
