# scuc-rs

Solve hourly preventive DC security-constrained unit commitment and compute plant convex-hull prices with HiGHS. The Rust library and CLI report dispatch, reserve awards, energy and reserve prices, lost opportunity, make-whole payments and feasibility diagnostics.

## Run locally

Use recent stable Rust with rustfmt and Clippy, Clang and libclang, CMake, curl, Rscript, and Python with NumPy and SciPy. If CMake is missing, the script uses uv to install it under target/. Set `PYTHON` to a Python executable to override the staged environment. First verification downloads two digest-pinned test cases. All checks run locally.

```sh
./scripts/verify.sh
target/release/scuc-cli profile data/fleet.json data/ercot_hourly_2025.csv 0 24
target/release/scuc-cli profile data/fleet.json data/pjm_hourly_2025.csv 0 168
target/release/scuc-cli factors target/grid.json > target/network.json
target/release/scuc-cli target/ct.json
target/release/scuc-cli < target/ct.json
```

The last two commands solve the same two-hour boundary case with [PGLib-UC generator 101_CT_1](https://github.com/power-grid-lib/pglib-uc/blob/39a7f38cf4703de92f0291f0c873c2e98c789301/rts_gmlc/2020-01-27.json). Verification generates both example JSON inputs.

## What the hourly data show

The [2025 files](data/MANIFEST.md) contain 8,760 hours each. Net load subtracts wind and solar from demand. Wind and solar share is total production divided by total demand over the year. The supplied profiles include fills for 48 ERCOT and 28 PJM hours with missing EIA readings.

| 2025 area | Mean demand MW | Peak demand MW | Mean net MW | Peak net MW | Largest 1 h net rise MW | Wind and solar share |
|---|---:|---:|---:|---:|---:|---:|
| ERCOT | 55,702.86 | 83,597 | 34,857.06 | 69,167 | 15,940 | 37.42% |
| PJM | 96,255.03 | 160,560 | 89,771.38 | 150,466 | 9,527 | 6.74% |

ERCOT had the larger single-hour rise in net load despite its smaller demand peak. To exercise commitment, [fleet.json](data/fleet.json) scales MW by 0.001, assigns net load 25% and 75% across two buses and requires 2% spinning and 5% combined reserve against scaled gross demand. Three illustrative plants serve two parallel 15 MW circuits with 22 MW emergency ratings. Costs are in model currency. These are simulations using measured profiles. The fleet, limits and prices are hypothetical.

| Window starting January 1 | Integer cost | Hull cost | Lost opportunity | Make-whole | Cuts | Pricing iterations |
|---|---:|---:|---:|---:|---:|---:|
| ERCOT 24 h | 16,653.85513 | 16,333.57047 | 269.49091 | 269.49091 | 20 | 12 |
| PJM 168 h | 790,084.86854 | 790,084.86854 | 0.00000 | 0.00000 | 0 | 1 |

[Independent SciPy formulation](benchmarks/oracle.py) uses time-expanded on/off paths and checks both objectives to 1e-10 absolute error. It relies on full ramp capability and empty trajectories in this example. SciPy and Rust both use HiGHS. The small cases exercise the formulations and do not establish performance on an ISO fleet.

For a Rust application, add `scuc-core` as a path dependency on `crates/scuc-core` and `serde_json` version 1.

```rust
fn schedule(json: &str) -> Result<scuc_core::Report, String> {
    let case: scuc_core::Case = serde_json::from_str(json).map_err(|e| e.to_string())?;
    scuc_core::solve(&case)
}
```

### CSV and network inputs

`Profile::window(reader, first, hours)` reads zero-based contiguous `hour_idx`, `demand_mw`, and either `vre_mw` or both `wind_mw` and `solar_mw`. A reported total and complete components must agree within 1e-6 MW. Empty cells, NA, N/A, NaN, null and a period are missing. Unresolved gaps in the requested window, negative readings, nonfinite values and incomplete windows fail with an error. Net load may be negative. The compressed six-year history has a separate raw schema for the benchmark.

`Grid::factors()` accepts `buses`, `slack`, and `lines` with zero-based `from` and `to`, positive `reactance`, `tap` (1 for ordinary branches), `normal` and `emergency`. It builds PTDFs by SVD of the reduced nodal matrix, rejects relative singular values at or below 1e-12, and checks the incidence residual. Specify `outages` to select lines. The default requests all lines. An islanding or ill-conditioned outage is an error. Use the resulting object as the case's `network`.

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

[Plant-level Dantzig–Wolfe pricing](https://arxiv.org/abs/2012.13331) starts with the integer schedule. The LP master mixes feasible schedules. It retains continuous redispatch for the incumbent binary pattern by scaling its bounds and local constraints by the mixing weight. This lets the first master price marginal energy and reserves. Each plant MILP minimizes cost less energy and reserve revenue. Negative reduced costs add schedules until none is below −0.000001. When the compact LP closes the integer gap, the same plant best-response checks certify its prices directly.

`dual_bound` accounts for residual negative reduced costs using the plant MILP lower bounds. `uplift` sums best attainable profit less dispatched profit. Each plant also reports `make_whole = max(0, -profit)`. These measures differ. With binding transmission or reserve inequalities, the system duality gap can also include the value of unused capacity at the quoted prices.

## Same-host security screening

[Recorded run](benchmarks/results.json) on Apple M4, 10 cores, 16 GiB, macOS arm64. Each kernel computes the largest signed emergency excess across all 186 branches for each hour and selected outage. The solver can skip line-by-line cut construction when this maximum is within tolerance.

<!-- timing -->
| Engine | Workers | Median ms | Time / Rust | Max abs difference vs NumPy (MW) |
|---|---:|---:|---:|---:|
| Rust release | 4 | 11.239042 | 1.000× | 0 |
| Clang C | 4 | 14.009000 | 1.246× | 0 |
| Python / NumPy | 1 | 220.915708 | 19.656× | 0 |
| R | 1 | 653.000000 | 58.101× | 0 |
<!-- end timing -->

Each median covers seven in-process sweeps after two warmups. Rust and C use four workers, the same 16-hour tiles, native CPU optimization and separate multiply and add. Thread creation is timed. Rust uses NEON on arm64 with a portable fallback. C uses Clang `-O3 -mcpu=native -ffp-contract=off`. NumPy and base R each use a single process with vectorized time series. Ratios reflect these worker counts. Timings exclude startup, I/O, case construction, packing, cut insertion and optimization. They measure the screening kernel only. All four output arrays have identical SHA-256 hashes.

The [EIA-930 history](data/MANIFEST.md) supplies 104,991 complete, screened observations from 2020–2025. The benchmark maps them to [MATPOWER case118](https://github.com/MATPOWER/matpower/blob/244995c665425097404df6e929fade55d53b7b3c/data/case118.m) for a reproducible stress test. It scales mean demand to case118 load, allocates gross demand and thermal supply in proportion to the case loads and generation, and distributes wind and solar equally over alternating generator buses. Emergency limits are the larger of 150 MW and 1.75 times the absolute original branch flow. These choices describe a test network.

The 16 largest absolute original flows among 177 non-islanding outages produce 312,453,216 monitored line checks. Of 1,679,856 hour-outage pairs, 730,419 exceeded an emergency limit. One zero-filled padding hour is timed and checked for parity but excluded from counts. Verification also rebuilds and solves the DC equations independently for all 177 outages. Run `./scripts/verify.sh --record` to replace the results and timing table. A normal run writes target/results.json and checks the published table.

## Scope

The network is lossless DC with fixed injections after outages. Islanding, corrective redispatch, offline quick-start reserve, losses, storage, demand response and AC feasibility require separate models. Each mode has a fixed trajectory. No startup can begin before the horizon, and terminal obligations are truncated. Window selection does not carry state from an earlier solve.

Convex-hull pricing does not implement individual ISO tariff adjustments or certify the minimum of a separate make-whole objective. The solver returns an error on nonoptimal solves, failed residual checks or after 10,000 pricing iterations. Diagnostics report maximum absolute energy imbalance, maximum reserve deficit and the pricing upper minus lower bound. MILP and cut tolerances differ from the benchmark's numerical parity threshold. Runtime can grow substantially with fleet size, congestion and degeneracy.

MIT license for the code.
