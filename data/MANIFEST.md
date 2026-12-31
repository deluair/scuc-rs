# Data provenance

The two 2025 CSV files are byte-for-byte copies of the public data extracts staged in `/tmp/sota-data/` on this host. The original extraction date and filling algorithm were not supplied. Their vintage is calendar 2025, January 1 00:00 through December 31 23:00 local standard time, hour beginning. Counts exclude headers.

| File | Rows × columns | SHA-256 |
|---|---:|---|
| ercot_hourly_2025.csv | 8,760 × 6 | `7ff15391e0ea0ff50f24298d3a98f6972095cd49f5e2ae492b4737e8905de84b` |
| pjm_hourly_2025.csv | 8,760 × 6 | `3371983e72c79b7cb89eba35afe283fd5b2a920195d5895cc5626bee0bb9aa17` |
| balance.csv.gz | 105,216 × 5 | `443184c748c91222f4346f4e9d9ed868f5b1ca8a48d12671fc1a11ad3772a508` |

## Public source and reconstruction

[U.S. EIA Hourly Electric Grid Monitor](https://www.eia.gov/electricity/gridmonitor/) Form EIA-930 half-year balance files, data years 2020 through 2025, retrieved 2026-12-31 UTC. For each name in [upstream.sha256](upstream.sha256), append the filename to `https://www.eia.gov/electricity/gridmonitor/sixMonthFiles/`. For example, the [first half of 2025](https://www.eia.gov/electricity/gridmonitor/sixMonthFiles/EIA930_BALANCE_2025_Jan_Jun.csv) and [second half](https://www.eia.gov/electricity/gridmonitor/sixMonthFiles/EIA930_BALANCE_2025_Jul_Dec.csv) cover both comparison areas.

Run `python3 scripts/extract.py` from the repository root to rebuild the compressed history and upstream digest list. The script caches the twelve downloads in target/. Upstream revisions and compression libraries can change digests. [SHA256SUMS](SHA256SUMS) pins this snapshot and the illustrative three-plant fleet configuration.

The history keeps ERCO and PJM area codes, UTC hour ending, unadjusted demand, wind and solar MW. When EIA splits integrated battery generation into separate fields, the extract takes the columns without integrated batteries. Blank readings stay blank. Each area contributes 52,608 hours. The stress test drops 222 incomplete records and three PJM demand records above the 300,000 MW screening threshold on 2021-10-19 UTC. It retains other outliers. The resulting 104,991 rows are independent grid snapshots.

## Cross-check of the staged extracts

The 2025 columns are zero-based hour, local timestamp, demand, wind, solar and combined wind plus solar MW. To align EIA's UTC hour ending with local standard hour beginning subtract seven hours for ERCO and six for PJM. Every available 2025 EIA reading agrees with the staged files. The latter contain values for 48 ERCO hours and 28 PJM hours with at least one blank source measurement. Annual statistics use the staged values including these fills. The stress benchmark uses only complete raw records.

Generator costs, reserve offers and the two-bus configuration in fleet.json are examples. Verification also downloads pinned MATPOWER and PGLib-UC test cases. Their revision paths and digests are recorded in [results.json](../benchmarks/results.json).
