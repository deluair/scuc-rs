"""Rebuild the six-year EIA book from cached or freshly downloaded balance files."""
import csv
import gzip
import hashlib
from pathlib import Path
import urllib.request

root = "https://www.eia.gov/electricity/gridmonitor/sixMonthFiles/"
cache = Path("target")
cache.mkdir(exist_ok=True)
sources = []
rows = []
for year in range(2020, 2026):
    for half in ("Jan_Jun", "Jul_Dec"):
        name = f"EIA930_BALANCE_{year}_{half}.csv"
        file = cache / name
        if not file.exists():
            urllib.request.urlretrieve(root + name, file)
        sources.append(hashlib.sha256(file.read_bytes()).hexdigest() + "  " + name)
        with file.open(encoding="utf-8-sig") as f:
            names = next(csv.reader(f))
            indices = [names.index("Demand (MW)")] + [
                next(i for i, n in enumerate(names) if n.startswith("Net Generation (MW) from " + fuel))
                for fuel in ("Wind", "Solar")]
            for line in f:
                if line.startswith(("ERCO,", "PJM,")):
                    r = next(csv.reader([line]))
                    rows.append([r[0], r[4], *(r[i] for i in indices)])
assert len(rows) == len({tuple(r[:2]) for r in rows}) == 105216
Path("data/upstream.sha256").write_text("\n".join(sources)+"\n")
with open("data/balance.csv.gz", "wb") as out:
    with gzip.GzipFile(filename="", fileobj=out, mode="wb", mtime=0) as g:
        g.write(b"area,utc_end,demand_mw,wind_mw,solar_mw\n")
        for row in rows:
            g.write((",".join(row)+"\n").encode())
