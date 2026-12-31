# scuc-rs

Hourly preventive security-constrained unit commitment and convex-hull pricing in Rust. The library builds sparse MILPs and LPs for HiGHS. The CLI reads one JSON case from stdin and writes dispatch, nodal energy prices, system reserve prices and plant settlements as JSON.

## Run locally

Use a recent stable Rust toolchain with rustfmt and Clippy, CMake, a C++ compiler, Clang with libclang, curl and uv. The first verification downloads dependencies and two digest-checked cases.

```sh
scripts/verify.sh
target/release/scuc-cli < target/ct.json
```

The verification script generates this two-hour boundary case using [PGLib-UC generator 101_CT_1](https://github.com/power-grid-lib/pglib-uc/blob/39a7f38cf4703de92f0291f0c873c2e98c789301/rts_gmlc/2020-01-27.json) at minimum output. Its integer cost is 2,223.31 and its convex-hull cost is 2,056.754. The demand is a test condition, not an observed system load.

For a Rust application, add `scuc-core` as a path dependency on `crates/scuc-core` and `serde_json` version 1.

```rust
fn schedule(json: &str) -> Result<scuc_core::Report, String> {
    let case: scuc_core::Case = serde_json::from_str(json).map_err(|e| e.to_string())?;
    scuc_core::solve(&case)
}
```

### Input conventions

All indices start at zero. Use MW, hourly intervals and a consistent currency. The [public structs](crates/scuc-core/src/lib.rs) define the JSON fields.

- `demand[hour][bus]` is net load. `spin` and `total_reserve` are hourly lower bounds on spinning and combined reserves. Both products consume online headroom and ramp capability. Offers are per MW-hour.
- Each plant has one bus and mutually exclusive modes. Directed `transitions` pairs allow immediate changes between modes. Going through the off state is always allowed subject to each mode's time limits. A switch pays the outgoing stop and incoming start costs.
- `initial_hours` is positive for consecutive hours on and negative for hours off. Supply `initial_mw` at the previous hour. `fixed` includes hourly cost at minimum output. Each `blocks` pair gives incremental width and nondecreasing marginal cost per MWh.
- `starts` lists increasing pairs of minimum downtime and startup cost. The first threshold must cover the minimum downtime. Include trajectory costs in the event fees. `start_path` gives chronological MW before synchronization, `stop_path` starts at the first offline hour. Both occupy the plant. Start and stop limits apply to the first and last online hours.
- Omit `network` for a copper plate. Otherwise supply `ptdf[line][bus]`, normal and emergency line limits, outaged line indices and `lodf[outage_position][line]` with self-factor −1. Supply every non-islanding outage needed for the study.

## Optimization

The model adapts the [Morales-España, Latorre and Ramos three-binary formulation](https://research.tudelft.nl/en/publications/tight-and-compact-milp-formulation-for-the-thermal-unit-commitmen/) with [startup and shutdown trajectories](https://www.iit.comillas.edu/publicacion/revista/es/661/tight-and-compact-milp-formulation-of-start-up-and-shut-down-ramping-in-unit-commitment). For status, start and stop binaries $u,v,w$, the core rows are

```text
u[t] - u[t-1] = v[t] - w[t]
sum(v[t-U+1..t]) <= u[t]      sum(w[t-D+1..t]) <= 1 - u[t]
g[t] = Pmin u[t] + sum(block MW)
g[t] + spin[t] + supp[t] - g[t-1] <= RU u[t-1] + SU v[t]
g[t-1] - g[t] <= RD u[t] + SD w[t]
```

Initial residual obligations supplement truncated windows. Start and next-stop capacity deductions share one bound when minimum uptime exceeds one hour. Lag windows and recent online states select the latest applicable shutdown. Trajectory MW enters balance separately from online generation.

For net injections $q$, calculate $f=Hq$. The separator adds violated two-sided limits on $f_l+L_{kl}f_k$ and on base flows. It re-solves between batches of cuts, including during pricing.

[Plant-level Dantzig–Wolfe pricing](https://arxiv.org/abs/2012.13331) starts with the integer schedule. The LP master mixes complete feasible schedules. Each plant MILP minimizes cost less energy and reserve revenue. Negative reduced costs add schedules until none is below −0.000001. When the compact LP closes the integer gap, the same plant best-response checks certify its prices directly.

`dual_bound` includes residual negative reduced costs. `uplift` sums best attainable profit less dispatched profit. Each plant also reports `make_whole = max(0, -profit)`. These measures differ. With binding transmission or reserve inequalities, the system duality gap can also include the value of unused capacity at the quoted prices.

## Measured kernel performance

[Recorded run and checksums](benchmarks/results.json) on Apple M5 Max, Rust 1.98.1 and Apple Clang 21.0.0. Each sweep computes all 177 non-islanding outages across 186 branches of [MATPOWER case118](https://github.com/MATPOWER/matpower/blob/244995c665425097404df6e929fade55d53b7b3c/data/case118.m). Median of 11 in-process batches of 2,000 sweeps after five warmup batches.

| Implementation | ns per sweep | Time / Rust |
|---|---:|---:|
| Rust release | 3,228.458 | 1.00× |
| Clang -O3, contraction disabled | 3,793.000 | 1.17× |
| NumPy, preallocated output | 12,939.375 | 4.01× |

All output bytes matched. Timings exclude input preparation, process launch, limit checks, cut construction and solver time. SciPy separately re-solves each outage and checks the two-hour integer and hull objectives. Run `scripts/verify.sh` to regenerate the local results.

## Scope

The network is lossless DC with fixed injections after outages. Islanding events, corrective redispatch, offline quick-start reserve and AC feasibility require separate models. The caller supplies physically consistent sensitivities. Trajectories are fixed per mode. No startup can begin before the horizon, and terminal obligations beyond the horizon are truncated.

Prices implement a convex-hull market model. Individual ISO tariff rules and MISO settlement adjustments are outside scope. The solver returns an error on nonoptimal solves or after 10,000 pricing iterations. Validation includes 24- and 168-hour single-unit cases. Large-fleet solve times and operational readiness remain unverified.

MIT license. Verification runs locally.
