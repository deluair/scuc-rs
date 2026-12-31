"""Independent state-network UC and exact hull for the bundled profile.

Full ramp limits make dispatch independent across online hours conditional on
a binary path. Fractional paths can all use the same conditional dispatch,
so continuous arc flow gives the exact convex hull for each plant.
"""
import math
import numpy as np
from scipy.optimize import LinearConstraint, milp
from scipy.sparse import coo_matrix


def oracle(config, demand, spin, total):
    cost, integer, lo, hi, triples = [], [], [], [], []

    def var(price=0., binary=False):
        cost.append(price)
        integer.append(int(binary))
        return len(cost)-1

    def row(terms, low, high):
        triples.extend((len(lo), j, coef) for j, coef in terms)
        lo.append(low)
        hi.append(high)

    energy, spinning, supplemental = [], [], []
    for plant in config["plants"]:
        u, = plant["modes"]
        cap = u["minimum"] + sum(w for w, _ in u["blocks"])
        assert all(u[k] == cap for k in ("ramp_up", "ramp_down", "start_limit", "stop_limit"))
        assert not (u["start_path"] or u["stop_path"])
        up, down = u["min_up"], u["min_down"]
        cold = max(down, u["starts"][-1][0])
        initial = max(-cold, min(up, u["initial_hours"]))
        incoming = {initial: []}
        energy.append([])
        spinning.append([])
        supplemental.append([])
        for t in range(len(demand)):
            nxt = {}
            online = []
            for state, prev in incoming.items():
                arcs = []
                choices = [(min(up, state+1) if state > 0 else max(-cold, state-1), 0)]
                if state >= up:
                    choices.append((-1, u["stop_cost"]))
                if state <= -down:
                    choices.append((1, next(c for lag, c in reversed(u["starts"]) if -state >= lag)))
                for dest, price in choices:
                    arc = var(price, True)
                    arcs.append((arc, 1))
                    nxt.setdefault(dest, []).append((arc, -1))
                    if dest > 0:
                        online.append((arc, -1))
                row(prev+arcs, int(t == 0), int(t == 0))
            incoming = nxt
            y, p = var(u["fixed"]), var()
            row(online+[(y, 1)], 0, 0)
            terms = [(y, u["minimum"]), (p, -1)]
            for width, price in u["blocks"]:
                b = var(price)
                terms.append((b, 1))
                row([(b, 1), (y, -width)], -np.inf, 0)
            row(terms, 0, 0)
            s, r = var(plant["spin_offer"]), var(plant["supp_offer"])
            row([(s, 1), (y, -u["spin_cap"])], -np.inf, 0)
            row([(r, 1), (y, -u["supp_cap"])], -np.inf, 0)
            row([(p, 1), (s, 1), (r, 1), (y, -cap)], -np.inf, 0)
            energy[-1].append(p)
            spinning[-1].append(s)
            supplemental[-1].append(r)
    assert [p["bus"] for p in config["plants"]] == [0, 1, 1]
    # Both parallel lines have 15 MW normal and 22 MW single-survivor limits.
    for t, load in enumerate(demand):
        row([(p[t], 1) for p in energy], load, load)
        row([(p[t], 1) for p in spinning], spin[t], np.inf)
        row([(p[t], 1) for p in spinning+supplemental], total[t], np.inf)
        d = load*config["shares"][0]
        row([(energy[0][t], 1)], d-22, d+22)
    i, j, x = zip(*triples)
    a = coo_matrix((x, (i, j)), shape=(len(lo), len(cost)))
    constraints = LinearConstraint(a, lo, hi)
    result = {}
    for key, integrality in [("cost", integer), ("hull_cost", None)]:
        s = milp(cost, integrality=integrality, constraints=constraints,
                 options={"mip_rel_gap": 0.})
        assert s.success
        result[key] = math.fsum(s.x * cost)
    return result
