#!/usr/bin/env python3
"""Generate the Alpha 001 synthetic logistics dataset.

Each item is a free-text shipment request; the expected answer is a JSON
object with four fields: origin, destination, weight_kg (number) and
priority ("express" or "standard"). Some requests give the weight in tonnes
(the model must convert) and some say nothing about urgency (then
"standard").

The data is SYNTHETIC: generated from templates with a fixed seed. It says
nothing about real logistics traffic. Train and eval items are generated from
disjoint seeds, and any eval item whose text also appears in train is dropped.

Usage: gen_dataset.py OUT_DIR
Writes train.jsonl (for the personalized candidate), eval.jsonl (the
evaluation every candidate takes), holdout.jsonl (kept for the acceptance
check, which the implementing agent did not use for selection) and
manifest.json with their SHA-256 digests.
"""

import hashlib
import json
import random
import sys
from pathlib import Path

CITIES = [
    "Rotterdam", "Hamburg", "Antwerp", "Lyon", "Milan", "Warsaw", "Prague", "Vienna",
    "Madrid", "Lisbon", "Dublin", "Leeds", "Oslo", "Gdansk", "Bremen", "Turin",
    "Porto", "Seville", "Utrecht", "Ghent", "Brno", "Graz", "Cork", "Bergen",
]
EXPRESS = ["urgent", "rush order", "needs next-day delivery", "express please", "time-critical", "ASAP"]
STANDARD = ["no rush", "economy service is fine", "standard delivery", "whenever convenient"]
GOODS = ["pallets of tiles", "machine parts", "boxed textiles", "spare tyres", "office chairs",
         "frozen fish", "paper rolls", "glass panels", "coffee sacks", "steel coils"]

TEMPLATES = [
    "Please move {w} of {g} from {o} to {d}. {p}",
    "{P}Shipment request: {g}, {w}, pickup {o}, deliver to {d}.",
    "We have {w} of {g} sitting in {o} that has to go to {d}. {p}",
    "Book transport {o} -> {d} for {g} ({w}). {p}",
    "Customer in {d} ordered {g}; ship {w} from our {o} warehouse. {p}",
    "{P}Need a truck: {o} to {d}, load is {g}, total {w}.",
]


def item(rng: random.Random) -> dict:
    o, d = rng.sample(CITIES, 2)
    g = rng.choice(GOODS)
    kg = rng.choice([rng.randrange(50, 1000, 10), rng.randrange(1000, 24000, 100)])
    if kg >= 1000 and kg % 100 == 0 and rng.random() < 0.3:
        w = f"{kg / 1000:g} tonnes"
    else:
        w = f"{kg} kg"
    r = rng.random()
    if r < 0.4:
        prio, cue = "express", rng.choice(EXPRESS)
    elif r < 0.7:
        prio, cue = "standard", rng.choice(STANDARD)
    else:
        prio, cue = "standard", ""
    t = rng.choice(TEMPLATES)
    p = (cue[0].upper() + cue[1:] + ".") if cue else ""
    lead = (cue[0].upper() + cue[1:] + ". ") if cue else ""
    text = t.format(w=w, g=g, o=o, d=d, p=p, P=lead).strip()
    return {
        "input": text,
        "expected": {"origin": o, "destination": d, "weight_kg": kg, "priority": prio},
    }


def write(path: Path, rows: list[dict]) -> str:
    data = "".join(json.dumps(r, sort_keys=True) + "\n" for r in rows).encode()
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def main() -> None:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    train = [item(random.Random(1_000_000 + i)) for i in range(400)]
    seen = {r["input"] for r in train}
    ev = [r for r in (item(random.Random(2_000_000 + i)) for i in range(140)) if r["input"] not in seen][:120]
    seen |= {r["input"] for r in ev}
    hold = [r for r in (item(random.Random(3_000_000 + i)) for i in range(140)) if r["input"] not in seen][:120]
    for i, r in enumerate(ev):
        r["id"] = f"ev-{i:03d}"
    for i, r in enumerate(hold):
        r["id"] = f"ho-{i:03d}"
    for i, r in enumerate(train):
        r["id"] = f"tr-{i:03d}"
    manifest = {
        "name": "logistics-synthetic-v1",
        "synthetic": True,
        "generator": "platform/pilot/gen_dataset.py",
        "files": {
            "train.jsonl": {"rows": len(train), "sha256": write(out / "train.jsonl", train)},
            "eval.jsonl": {"rows": len(ev), "sha256": write(out / "eval.jsonl", ev)},
            "holdout.jsonl": {"rows": len(hold), "sha256": write(out / "holdout.jsonl", hold)},
        },
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n")
    print(json.dumps(manifest, indent=1))


if __name__ == "__main__":
    main()
