"""Generate a synthetic, held-out order-extraction dataset.

Deterministic (fixed seed). Every order is invented: no real customers,
companies or products. Each line is {"id", "input", "expected"} as
`intelos eval` reads it, with expected = {"sku", "quantity"}.

    python3 make_dataset.py 200 > orders.jsonl
"""
import json
import random
import sys

N = int(sys.argv[1]) if len(sys.argv) > 1 else 200
rng = random.Random(20261208)

NAMES = ["Anna Visser", "Tom Berger", "Lena Kovac", "Omar Haddad", "Sofia Rossi",
         "Pieter de Wit", "Mei Lin", "Jonas Weber", "Clara Duarte", "Ilse Jansen"]
CITIES = ["Rotterdam", "Antwerp", "Hamburg", "Lyon", "Gdansk", "Porto", "Utrecht"]
ITEMS = ["pallet wrap", "M8 bolts", "safety gloves", "label rolls", "cable ties",
         "shipping boxes", "hand trucks", "tape guns"]
WORDS = {2: "two", 3: "three", 4: "four", 5: "five", 6: "six", 10: "ten", 12: "twelve"}

TEMPLATES = [
    "Hi, please send {q} units of {sku} ({item}) to our {city} warehouse. Thanks, {name}",
    "Order request: SKU {sku}, quantity {q}. Deliver to {city} before Friday. - {name}",
    "Could you ship {qw} boxes of {item}? Article number {sku}. Our PO is {po}. Regards, {name}",
    "{name} here from {city}. We need {sku} x{q} again, same as last month (that was {old} units).",
    "Re: reorder\n\nItem: {item}\nCode: {sku}\nAmount: {q}\nInvoice ref {po}\n\n{name}",
    "please add {q} more {item} to the order, product code {sku}, ship to {city}, call me on 06-{phone}",
]


def sku():
    return "{}{}-{:04d}".format(rng.choice("ABCDEFGHKLMNPRSTVX"), rng.choice("ABCDEFGHKLMNPRSTVX"),
                                rng.randrange(100, 10000))


for i in range(1, N + 1):
    t = rng.choice(TEMPLATES)
    q = rng.choice([2, 3, 4, 5, 6, 10, 12, 15, 20, 24, 40, 48, 100, 250])
    if "{qw}" in t and q not in WORDS:
        q = rng.choice(list(WORDS))
    s = sku()
    text = t.format(q=q, qw=WORDS.get(q, q), sku=s, item=rng.choice(ITEMS), city=rng.choice(CITIES),
                    name=rng.choice(NAMES), po=rng.randrange(40000, 99999), old=q + rng.choice([5, 10, 20]),
                    phone=rng.randrange(10000000, 99999999))
    print(json.dumps({"id": "{:03d}".format(i), "input": text, "expected": {"sku": s, "quantity": q}}))
