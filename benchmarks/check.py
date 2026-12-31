"""Exercise public cases, cross-check profiles and time the shared N-1 screen."""
import csv
import gzip
import hashlib
from datetime import datetime, timedelta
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
         integer.fun-hull.fun, max(-actual, 0)], atol=1e-10, rtol=0)
    return dict(integer=integer.fun, hull=hull.fun, uplift=integer.fun-hull.fun,
                integer_abs_error=abs(result["cost"]-integer.fun),
                hull_abs_error=abs(result["hull_cost"]-hull.fun))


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
                                   rtol=0, atol=1e-10)
    # Check Rust's topology conversion with taps, parallel lines and a nonzero slack.
    lines = [dict(from_bus=int(r[0])-1, to=int(r[1])-1, reactance=r[3],
                  tap=r[8] or 1, normal=200, emergency=250) for r in branches]
    for line in lines:
        line["from"] = line.pop("from_bus")
    grid = TARGET / "grid.json"
    grid.write_text(json.dumps(dict(buses=len(buses), slack=int(slack),
                                    lines=lines, outages=valid.tolist())))
    factors = json.loads(subprocess.check_output(["target/release/scuc-cli", "factors", grid]))
    err = dict(ptdf=float(abs(np.delete(factors["ptdf"], slack, axis=1)-ptdf).max()),
               lodf=float(abs(factors["lodf"]-lodf).max()))
    assert max(err.values()) < 1e-10, err
    # Redistribute scaled load, net conventional generation and renewables
    # separately. Split in-service generator buses into two reproducible groups.
    def sensitivity(weights):
        return ptdf @ np.delete(weights, slack)
    load = sensitivity(buses[:, 2]/buses[:, 2].sum())
    conventional = np.zeros(len(buses))
    np.add.at(conventional, gen[:, 0].astype(int)-1, gen[:, 1]*gen[:, 7])
    thermal = sensitivity(conventional/conventional.sum())
    active = np.unique(gen[gen[:,7]==1,0].astype(int)-1)
    def split(group):
        return sensitivity(np.isin(np.arange(len(buses)), group)/len(group))
    wind, solar = split(active[::2]), split(active[1::2])
    selected = np.argsort(-abs(base[valid]))[:16]
    return (base, thermal-load, wind-thermal, solar-thermal, buses[:, 2].sum(), lodf[selected],
            valid[selected], err, len(valid))


def version(*args):
    return subprocess.check_output(args, text=True, stderr=subprocess.STDOUT).splitlines()[0]


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def prepare():
    base, gross, wind, solar, mw, h, outages, err, valid = network()
    raw = np.genfromtxt("data/balance.csv.gz", delimiter=",", skip_header=1,
                        usecols=(2, 3, 4))
    clean = raw[np.isfinite(raw).all(axis=1)]
    obs = clean[clean[:, 0] < 300000]
    scale = mw / obs[:, 0].mean()
    # Pack complete tiles, zero filling at most 15 unused hours.
    t = len(obs)
    f = np.zeros(((t+15)//16*16, len(base)))
    f[:t] = scale*(obs @ np.array([gross, wind, solar]))
    limits = np.maximum(150., 1.75*abs(base))
    file = TARGET / "flows.bin"
    with file.open("wb") as stream:
        limits.tofile(stream)
        np.column_stack((outages, h)).tofile(stream)
        f.reshape(-1, 16, len(base)).transpose(0, 2, 1).tofile(stream)
    assert (len(raw),len(clean),t) == (105216,104994,104991)
    return f, limits, outages, h, dict(
        rows=len(raw), missing=len(raw)-len(clean), extreme=len(clean)-t,
        hours=t, padding=len(f)-t, scale=scale, branches=len(base),
        non_islanding=valid, selected=outages.tolist(), tests=t*h.size,
        inputs_sha256=digest(file), max_factor_error=err)


def bench():
    f, limits, outages, h, info = prepare()
    n, k = len(limits), len(h)
    file = TARGET / "flows.bin"
    runs, hashes, errors = {}, {}, {}
    # NumPy uses contiguous time vectors and reuses two output buffers.
    base = f.T.copy()
    scratch = np.empty(len(f))
    out = np.empty((k, len(f)))
    runs["numpy"] = []
    for run in range(9):
        start = time.perf_counter_ns()
        for peak, row, index in zip(out, h, outages):
            peak.fill(-np.inf)
            lost = base[index]
            for line, factor, limit in zip(base, row, limits):
                np.multiply(lost, factor, out=scratch)
                np.add(scratch, line, out=scratch)
                np.abs(scratch, out=scratch)
                np.subtract(scratch, limit, out=scratch)
                np.maximum(peak, scratch, out=peak)
        elapsed = time.perf_counter_ns()-start
        if run >= 2:
            runs["numpy"].append(elapsed)
    ref = out.reshape(k, -1, 16).transpose(1, 0, 2).copy().ravel()
    assert np.isfinite(ref).all()
    hashes["numpy"] = hashlib.sha256(ref.tobytes()).hexdigest()
    errors["numpy"] = 0.
    for lang, exe in [("c", ["target/reference"]), ("rust", ["target/release/flow-bench"]),
                      ("R", ["Rscript", "--vanilla", "benchmarks/reference.R"])]:
        path = TARGET / (lang + ".bin")
        raw = subprocess.check_output([*exe, str(n), str(k), file, path], text=True)
        runs[lang] = list(map(int, raw.splitlines()))
        hashes[lang] = digest(path)
        values = np.fromfile(path)
        assert values.shape == ref.shape and len(runs[lang]) == 7
        errors[lang] = float(abs(values-ref).max())
        assert errors[lang] <= 1e-10 and hashes[lang] == hashes["numpy"]
        print(lang, runs[lang], flush=True)
    assert 0 < (out[:, :info["hours"]]>1e-6).sum() < k*info["hours"]
    medians = {k: statistics.median(v)/1e6 for k,v in runs.items()}
    return dict(workload=info, kernel="screen_tile", warmups=2, samples_ns=runs,
                median_ms=medians, sha256_le_f64=hashes, max_abs_mw_vs_numpy=errors,
                violations=int((out[:, :info["hours"]]>1e-6).sum()),
                speedup={k: v/medians["rust"] for k,v in medians.items()})


def empirical():
    from oracle import oracle
    fleet = Path("data/fleet.json")
    cfg = json.loads(fleet.read_text())
    summary = {}
    history = {"ERCO": [], "PJM": []}
    with gzip.open("data/balance.csv.gz", "rt") as source:
        for row in csv.DictReader(source):
            history[row["area"]].append(row)
    for area, hours in [("ercot", 24), ("pjm", 168)]:
        path = Path(f"data/{area}_hourly_2025.csv")
        gross, wind, solar, vre = np.loadtxt(path, skiprows=1, delimiter=",",
                                              usecols=(2,3,4,5)).T
        assert len(gross) == 8760
        code, offset = ("ERCO", 7) if area == "ercot" else ("PJM", 6)
        assert len(history[code]) == 52608
        filled = 0
        with path.open() as source:
            for i, (row, original) in enumerate(zip(csv.DictReader(source), history[code][-8760:], strict=True)):
                stamp = datetime.strptime(original["utc_end"], "%m/%d/%Y %I:%M:%S %p")
                assert stamp - timedelta(hours=offset) == datetime.fromisoformat(row["lst_timestamp"])
                assert int(row["hour_idx"]) == i
                fields = ("demand_mw", "wind_mw", "solar_mw")
                filled += any(not original[k] for k in fields)
                for k in fields:
                    if original[k]:
                        assert float(original[k]) == float(row[k])
        np.testing.assert_allclose(wind+solar, vre, atol=1e-10, rtol=0)
        net = gross-vre
        result = json.loads(subprocess.check_output(
            ["target/release/scuc-cli", "profile", fleet, path, "0", str(hours)]))
        p, s, r = [np.array([plant[k] for plant in result["plants"]])
                   for k in ("mw", "spin", "supplemental")]
        d = cfg["scale"]*net[:hours]
        spin = gross[:hours]*cfg["scale"]*cfg["spin_fraction"]
        total = gross[:hours]*cfg["scale"]*cfg["total_fraction"]
        np.testing.assert_allclose(p.sum(axis=0), d, atol=1e-10, rtol=0)
        assert (s.sum(axis=0) >= spin-1e-10).all()
        assert ((s+r).sum(axis=0) >= total-1e-10).all()
        assert np.max(abs(p[0]-d*cfg["shares"][0])) <= 22+1e-10
        for plant, spec in zip(result["plants"], cfg["plants"], strict=True):
            revenue = (np.dot(plant["mw"], np.array(result["energy_price"])[:, spec["bus"]])
                       + np.dot(plant["spin"], result["spin_price"])
                       + np.dot(plant["supplemental"], result["supplemental_price"]))
            assert abs(revenue - plant["cost"] - plant["profit"]) <= 1e-7
            assert plant["make_whole"] == max(0, -plant["profit"])
        for total_key, key in [("make_whole", "make_whole"), ("uplift", "lost_opportunity")]:
            assert abs(sum(p[key] for p in result["plants"]) - result[total_key]) <= 1e-10
        assert 0 <= result["pricing_gap"] <= 1e-6
        assert result["dual_bound"] <= result["hull_cost"] <= result["cost"]+1e-6
        if area == "ercot":
            assert result["cuts"] > 0 and result["uplift"] > 0
        reference = oracle(cfg, d, spin, total)
        errors = {key: abs(result[key]-value) for key,value in reference.items()}
        assert max(errors.values()) <= 1e-10, errors
        summary[area] = dict(rows=len(net), filled_hours=filled, mean_demand=gross.mean(), peak_demand=gross.max(),
                             peak_net=net.max(), min_net=net.min(), mean_net=net.mean(),
                             max_up_ramp=np.diff(net).max(), vre_share=vre.sum()/gross.sum(),
                             first_hours=hours, scipy_path_model=reference, abs_error=errors,
                             scuc={k:v for k,v in result.items() if not isinstance(v,list)})
    return summary


def main():
    if sys.byteorder != "little" or not __debug__:
        raise RuntimeError("run on a little-endian host with assertions enabled")
    for line in Path("data/SHA256SUMS").read_text().splitlines():
        sha, name = line.split()
        assert digest(Path(name)) == sha, name
    oracle = unit_check()
    stats = empirical()
    for name, area in stats.items():
        print(name, "state-network objective errors", area["abs_error"], flush=True)
    report = dict(run_utc=time.strftime("%Y-%m-%dT%H:%M:%SZ",time.gmtime()), host=platform.platform(), cpu=version("sysctl", "-n", "machdep.cpu.brand_string")
                  if sys.platform == "darwin" else platform.machine(),
                  cores=int(version("sysctl", "-n", "hw.physicalcpu")) if sys.platform == "darwin" else None,
                  ram_bytes=int(version("sysctl", "-n", "hw.memsize")) if sys.platform == "darwin" else None,
                  rust=version("rustc","-V"), clang=version("clang","--version"),
                  python=platform.python_version(), numpy=np.__version__, scipy=scipy.__version__,
                  R=version("Rscript","--version"), topology=MATPOWER, generator=PGLIB,
                  flags=dict(rust="release -C target-cpu=native", c="-O3 -mcpu=native -ffp-contract=off -pthread"),
                  workers=dict(rust=4, c=4, numpy=1, R=1),
                  inputs={p.name:digest(p) for p in [*Path("data").glob("*.csv*"),
                          Path("data/fleet.json"),TARGET/"case118.m",TARGET/"2020-01-27.json"]},
                  empirical=stats, scipy_uc_oracle=oracle, **bench())
    (TARGET / "results.json").write_text(json.dumps(report, indent=2)+"\n")
    print(report["median_ms"],report["speedup"])


if __name__ == "__main__":
    main()
