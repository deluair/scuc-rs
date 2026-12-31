"""Publish a completed local run, or check the recorded table without changing it."""
import json
import statistics
import sys
from pathlib import Path


def table(r):
    labels = {"rust": "Rust release", "c": "Clang C", "numpy": "Python / NumPy", "R": "R"}
    lines = ["| Engine | Workers | Median ms | Time / Rust | Max abs difference vs NumPy (MW) |",
             "|---|---:|---:|---:|---:|"]
    for k, name in labels.items():
        samples = r["samples_ns"][k]
        assert len(samples) == 7
        ms = statistics.median(samples)/1e6
        ratio = ms/r["median_ms"]["rust"]
        assert ms == r["median_ms"][k] and ratio == r["speedup"][k]
        error = r["max_abs_mw_vs_numpy"][k]
        assert error <= 1e-10
        lines.append(f'| {name} | {r["workers"][k]} | {ms:.6f} | {ratio:.3f}× | {error:g} |')
    assert len(set(r["sha256_le_f64"].values())) == 1
    return "\n".join(lines)


readme = Path("README.md")
recorded = Path("benchmarks/results.json")
fresh = Path("target/results.json")
before, rest = readme.read_text().split("<!-- timing -->")
old, after = rest.split("<!-- end timing -->")
if sys.argv[1:] == ["--record"]:
    new = table(json.loads(fresh.read_text()))
    recorded.write_bytes(fresh.read_bytes())
    readme.write_text(before+"<!-- timing -->\n"+new+"\n<!-- end timing -->"+after)
elif sys.argv[1:]:
    sys.exit("usage: scripts/verify.sh [--record]")
else:
    saved = json.loads(recorded.read_text())
    assert table(saved) == old.strip(), "README timing table is stale"
    assert saved["inputs"] == json.loads(fresh.read_text())["inputs"]
