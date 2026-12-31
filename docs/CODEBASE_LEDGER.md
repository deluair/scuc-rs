# Codebase ledger

## 2026-12-30 | Verified locally on main

| Path | Responsibility and invariant |
|---|---|
| `crates/scuc-core/src/lib.rs` | Public JSON types and allocation-free post-outage flow loop. LODF rows follow outage order. |
| `model.rs` | Sparse rows and HiGHS solve. Accept only optimal status. |
| `plant.rs` | First 3T columns project energy, spinning and supplemental reserves. Mode occupancy includes transition paths. Startup bands use half-open lag intervals. |
| `system.rs` | Commitment and schedule master share system rows. Separate base and outage limits on both solutions. Recheck plant profits even when compact bounds coincide. |
| `crates/scuc-cli/src` | JSON stdin/stdout and independent in-process timing binary. |
| `benchmarks/check.py` | Digest-pinned PGLib-UC and MATPOWER inputs, SciPy oracles, C and Rust parity, local timing receipts. |

`scripts/verify.sh` exited 0. Formatting, release Clippy with warnings denied, six release integration tests, release binaries, Clang reference and the local workflow exclusion check passed.

- Startup lag boundaries, residual obligations, min-up/down, shutdown capability, paired trajectories, directed switches, reserve substitution and prices, initial ramps, invalid self-LODF, parallel-line cuts and 24/168-hour dispatch passed.
- SciPy enumeration reproduced integer cost 2,223.31, hull cost 2,056.754 and lost opportunity 166.556 within 0.000001 in the two-hour CT case. The [input source](https://github.com/power-grid-lib/pglib-uc/blob/39a7f38cf4703de92f0291f0c873c2e98c789301/rts_gmlc/2020-01-27.json) supplies generator characteristics.
- Independent DC solves agreed within 0.00000001 MW for 177 non-islanding case118 outages. Rust, C and NumPy output hashes agreed. [Recorded environment, samples and digests](../benchmarks/results.json).
- A week-long degenerate pricing master motivated the compact LP certificate. A failed two-line regression caught an oversized scratch buffer after a batching experiment. Both cases pass in the verified build.

## Open limits

2026-12-30, high priority for operational use. Fleet-scale branch-and-bound and column-generation runtime remain unmeasured. The kernel benchmark measures flow arithmetic only. No islanding model or market-specific tariff certification.
