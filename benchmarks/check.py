"""Independent two-hour UC oracle and full contingency array parity."""
import hashlib
import json
import platform
import statistics
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import scipy
from scipy.linalg import solve
from scipy.optimize import linprog, milp, LinearConstraint

TARGET = Path("target")
MATPOWER = "MATPOWER/matpower/244995c665425097404df6e929fade55d53b7b3c/data/case118.m"
PGLIB = "power-grid-lib/pglib-uc/39a7f38cf4703de92f0291f0c873c2e98c789301/rts_gmlc/2020-01-27.json"


def source(path, digest):
    file = TARGET / path.split("/")[-1]
    if not file.exists():
        subprocess.run(["curl", "-fsSL", "--max-time", "30",
                        "https://raw.githubusercontent.com/" + path, "-o", file], check=True)
    raw = file.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"unexpected input digest for {file}")
    return raw.decode()


def unit_check():
    raw = source(PGLIB, "c6d81435e84898b71d0253aed0fb87449b957129f441d45b776d041e3eba9058")
    u = json.loads(raw)["thermal_generators"]["101_CT_1"]
    points = [(p["mw"], p["cost"]) for p in u["piecewise_production"]]
    minimum, fixed = points[0]
    fee = u["startup"][0]["cost"]
    mode = dict(minimum=minimum, fixed=fixed, starts=[[1, fee]], stop_cost=0,
                min_up=u["time_up_minimum"], min_down=u["time_down_minimum"],
                initial_hours=-u["time_down_t0"], initial_mw=u["power_output_t0"],
                start_limit=u["ramp_startup_limit"], stop_limit=u["ramp_shutdown_limit"],
                ramp_up=u["ramp_up_limit"], ramp_down=u["ramp_down_limit"],
                start_path=[], stop_path=[], spin_cap=0, supp_cap=0,
                blocks=[[y-x, (b-a)/(y-x)] for (x, a), (y, b) in zip(points, points[1:])])
    case = dict(plants=[dict(bus=0, modes=[mode], transitions=[], spin_offer=0, supp_offer=0)],
                demand=[[minimum], [minimum]], spin=[0, 0], total_reserve=[0, 0])
    payload = json.dumps(case)
    (TARGET / "ct.json").write_text(payload + "\n")
    result = json.loads(subprocess.check_output(["target/release/scuc-cli"], input=payload, text=True))
    # Off/off, off/on, on/off and all on/on breakpoints. Startup forces minimum MW.
    columns = [(0, 0, 0), (0, minimum, fixed+fee), (minimum, 0, fixed+fee)]
    columns.extend((minimum, mw, fixed+fee+cost) for mw, cost in points)
    x, y, c = np.array(columns).T
    a = np.vstack([x, y, np.ones(len(x))])
    b = [minimum, minimum, 1]
    integer = milp(c, integrality=1, constraints=LinearConstraint(a, b, b))
    hull = linprog(c, A_eq=a, b_eq=b)
    assert integer.success and hull.success and integer.fun > hull.fun
    prices = np.ravel(result["energy_price"])
    profits = prices @ a[:2] - c
    actual = sum(prices)*minimum - integer.fun
    np.testing.assert_allclose(
        [result["cost"], result["hull_cost"], result["dual_bound"], result["uplift"],
         profits.max() - actual, result["plants"][0]["make_whole"]],
        [integer.fun, hull.fun, hull.fun, integer.fun-hull.fun,
         integer.fun-hull.fun, max(-actual, 0)], atol=1e-6, rtol=0)
    return dict(integer=integer.fun, hull=hull.fun, uplift=integer.fun-hull.fun)


def network():
    raw = source(MATPOWER, "bc2e6f22b4b9e776572885ee4b50e4f4ab2ee0c5577e9126e86d906f14c4b5f7")

    def matrix(name):
        data = raw.split("mpc." + name + " = [")[1].split("];")[0]
        return np.array([line.strip().rstrip(";").split() for line in data.splitlines()
                         if line.strip()], dtype=float)

    buses, branches, gen = map(matrix, ["bus", "branch", "gen"])
    assert np.array_equal(buses[:, 0], np.arange(1, len(buses)+1))
    assert np.all(branches[:, 10] == 1) and np.all(branches[:, 9] == 0)
    slack = np.flatnonzero(buses[:, 1] == 3).item()
    injections = -buses[:, 2]
    np.add.at(injections, gen[:, 0].astype(int)-1, gen[:, 1]*gen[:, 7])
    incidence = np.zeros((len(branches), len(buses)))
    rows = np.arange(len(branches))
    incidence[rows, branches[:, 0].astype(int)-1] = 1
    incidence[rows, branches[:, 1].astype(int)-1] = -1
    incidence = np.delete(incidence, slack, axis=1)
    b = incidence / (branches[:, 3]*np.where(branches[:, 8], branches[:, 8], 1))[:, None]
    ptdf = solve(incidence.T @ b, b.T, assume_a="pos").T
    base = ptdf @ np.delete(injections, slack)
    h = ptdf @ incidence.T
    denom = 1 - np.diag(h)
    valid = np.flatnonzero(abs(denom) > 1e-9)
    lodf = np.ascontiguousarray(h[:, valid].T / denom[valid, None])
    lodf[np.arange(len(valid)), valid] = -1
    # Directly rebuild each intact reduced nodal system as a second DC oracle.
    net = np.delete(injections, slack)
    for row, outage in zip(lodf, valid):
        remaining = b.copy()
        remaining[outage] = 0
        angles = solve(incidence.T @ remaining, net, assume_a="pos")
        np.testing.assert_allclose(base + base[outage]*row, remaining @ angles,
                                   rtol=0, atol=1e-8)
    return base, lodf, base[valid, None]


def version(*args):
    return subprocess.check_output(args, text=True).splitlines()[0]


def main():
    if sys.byteorder != "little" or not __debug__:
        raise RuntimeError("run on a little-endian host with assertions enabled")
    oracle = unit_check()
    base, lodf, lost = network()
    inputs = TARGET / "flows.bin"
    np.r_[base, np.column_stack((lost, lodf)).ravel()].tofile(inputs)
    out = np.empty_like(lodf)
    runs = {"numpy": []}
    for run in range(16):
        start = time.perf_counter_ns()
        for _ in range(2000):
            np.multiply(lost, lodf, out=out)
            np.add(base, out, out=out)
        elapsed = time.perf_counter_ns()-start
        if run >= 5:
            runs["numpy"].append(elapsed)
    assert np.isfinite(out).all()
    digest = hashlib.sha256(out.tobytes()).hexdigest()
    hashes = {"numpy": digest}
    for lang, exe in [("c", "target/reference"), ("rust", "target/release/flow-bench")]:
        path = TARGET / (lang + ".bin")
        times = subprocess.check_output([exe, str(len(base)), inputs, path], text=True)
        runs[lang] = list(map(int, times.splitlines()))
        hashes[lang] = hashlib.sha256(path.read_bytes()).hexdigest()
        assert hashes[lang] == digest and len(runs[lang]) == 11
    medians = {k: statistics.median(v)/2000 for k, v in runs.items()}
    report = dict(host=platform.platform(), cpu=version("sysctl", "-n", "machdep.cpu.brand_string")
                  if sys.platform == "darwin" else platform.machine(),
                  rust=version("rustc", "-V"), clang=version("clang", "--version"),
                  python=platform.python_version(), numpy=np.__version__, scipy=scipy.__version__,
                  case=MATPOWER, lines=len(base), non_islanding_outages=len(lost),
                  kernel="post_flows", warmups=5, batch_size=2000, batch_ns=runs,
                  median_ns_per_sweep=medians, sha256_le_f64=hashes,
                  speedup={k: medians[k]/medians["rust"] for k in ("numpy", "c")},
                  scipy_uc_oracle=oracle)
    Path("benchmarks/results.json").write_text(json.dumps(report, indent=2)+"\n")
    print(medians, report["speedup"], oracle)


if __name__ == "__main__":
    main()
