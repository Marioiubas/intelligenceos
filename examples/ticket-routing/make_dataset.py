"""Synthetic support tickets routed to one company's own queues.

The routing conventions are house rules that a general model cannot know from
the queue names alone, which is exactly what personalization is for:

  BILLING-L1   invoices, VAT, card updates, refunds under EUR 200
  FIN-ESC      refunds of EUR 200 or more, chargebacks, payment disputes
  LOGI-CLAIMS  delivered damaged, wrong item, missing parts
  LOGI-TRACK   where is my order, delivery date, tracking number
  PLAT-API     API keys, webhooks, rate limits, integration errors
  ACCT-SEC     login, 2FA, password resets, suspicious access
  SALES-UP     more seats, upgrades, enterprise quotes
  CHURN-SAVE   cancellation, closing the account, not renewing

python make_dataset.py   # writes train.jsonl (800) and test.jsonl (200)

The two files come from different seeds and share no message text; intelos
train checks that again before it records a training run.
"""

import json
import random

NAMES = ["Anna", "Bram", "Chen", "Dalia", "Emre", "Femke", "Goran", "Hana", "Ivo", "Jun",
         "Kaja", "Lars", "Mira", "Noor", "Omar", "Pia", "Quinn", "Rosa", "Sami", "Tess"]
COMPANIES = ["Brightline BV", "Koster Tools", "Nordvik AS", "Pellegrini Srl", "Quanta Labs",
             "Rheinfeld GmbH", "Solano Foods", "Tidewater Ltd", "Uvalde Inc", "Vireo Health"]
PRODUCTS = ["the standing desk", "the label printer", "order", "the router kit", "the chairs",
            "the monitor arms", "the starter bundle", "the replacement filters"]
GREET = ["Hi,", "Hello team,", "Good morning,", "Hey,", "Dear support,", ""]
SIGN = ["Thanks, {n}", "Regards, {n} ({c})", "- {n}", "Best, {n} @ {c}", "{n}", "Cheers"]


def money(r, lo, hi):
    v = r.randint(lo, hi)
    return r.choice([f"EUR {v}", f"€{v}", f"{v} euros", f"{v},00 EUR"]), v


def ticket(r):
    """Returns (body, queue). Some cues deliberately mislead."""
    kind = r.choice(["refund", "refund", "chargeback", "invoice", "card", "damaged", "wrong",
                     "track", "date", "api", "webhook", "rate", "login", "2fa", "seats",
                     "quote", "cancel", "close"])
    order = f"#{r.randint(10000, 99999)}"
    prod = r.choice(PRODUCTS)
    if kind == "refund":
        # The house rule: the amount decides the queue, not the wording.
        if r.random() < 0.5:
            amt, v = money(r, 15, 199)
        else:
            amt, v = money(r, 200, 2400)
        body = r.choice([
            f"We were charged twice for {order}. Could you refund the {amt}?",
            f"Please refund {amt} for {prod}, we returned it last week ({order}).",
            f"I would like my money back for {order}: {amt} in total.",
            f"Refund request: {amt}, order {order}. The item never worked properly.",
        ])
        return body, ("BILLING-L1" if v < 200 else "FIN-ESC")
    if kind == "chargeback":
        amt, _ = money(r, 40, 900)
        return r.choice([
            f"Our bank reversed the payment of {amt} for {order}. What happens now?",
            f"We have opened a dispute with our card issuer about {order} ({amt}).",
            f"Heads up: a chargeback of {amt} is coming for {order}, the charge was not authorised.",
        ]), "FIN-ESC"
    if kind == "invoice":
        return r.choice([
            f"Can you resend the invoice for {order}? Our accountant needs the VAT number on it.",
            f"The invoice for {order} has the wrong company name, it should be {r.choice(COMPANIES)}.",
            f"Where can I download last month's invoices?",
        ]), "BILLING-L1"
    if kind == "card":
        return r.choice([
            "Our company card expired, how do I update the payment method?",
            f"The payment for {order} failed. Can we pay by bank transfer instead?",
        ]), "BILLING-L1"
    if kind == "damaged":
        return r.choice([
            f"{prod.capitalize()} arrived with a cracked panel ({order}). Photos attached.",
            f"The box for {order} was crushed and two parts are bent.",
            f"Half the screws are missing from {prod}, order {order}.",
        ]), "LOGI-CLAIMS"
    if kind == "wrong":
        return r.choice([
            f"We ordered black but received white for {order}.",
            f"Wrong item delivered: {order} contains someone else's package.",
        ]), "LOGI-CLAIMS"
    if kind == "track":
        return r.choice([
            f"Where is {order}? It was supposed to arrive on Monday.",
            f"The tracking link for {order} has not updated in 5 days.",
            f"Can you send me the tracking number for {order}?",
        ]), "LOGI-TRACK"
    if kind == "date":
        return r.choice([
            f"When will {prod} ship? We need it before the {r.randint(2, 28)}th.",
            f"Is there an estimated delivery date for {order}?",
        ]), "LOGI-TRACK"
    if kind == "api":
        return r.choice([
            "Our API key stopped working this morning, every call returns 401.",
            "How do I rotate the API key without downtime?",
            "The /orders endpoint returns 500 for some requests since yesterday.",
        ]), "PLAT-API"
    if kind == "webhook":
        return r.choice([
            "Webhooks for order.created are not reaching our endpoint any more.",
            "We get each webhook three times. Is the retry policy documented?",
        ]), "PLAT-API"
    if kind == "rate":
        return r.choice([
            "We keep hitting 429 Too Many Requests during the nightly sync.",
            "What is the rate limit on the bulk import API?",
        ]), "PLAT-API"
    if kind == "login":
        return r.choice([
            "I can't log in, the password reset email never arrives.",
            "Someone logged in to our account from another country last night.",
            "My account is locked after too many attempts.",
        ]), "ACCT-SEC"
    if kind == "2fa":
        return r.choice([
            "I lost my phone and can't get the 2FA code.",
            "How do we enforce two-factor authentication for the whole team?",
        ]), "ACCT-SEC"
    if kind == "seats":
        n = r.randint(3, 60)
        return r.choice([
            f"We need {n} more seats for the new team starting next month.",
            f"Can we add {n} users to our plan? What would it cost?",
        ]), "SALES-UP"
    if kind == "quote":
        return r.choice([
            "Could you send a quote for the enterprise plan with SSO?",
            "We are comparing vendors. What does the annual plan cost for 200 users?",
        ]), "SALES-UP"
    if kind == "cancel":
        return r.choice([
            "Please cancel our subscription at the end of the month.",
            "We will not renew, the tool is too expensive for us now.",
            "How do I stop the automatic renewal?",
        ]), "CHURN-SAVE"
    return r.choice([
        "We are closing the company, please delete our account.",
        "Close our account and send the final invoice.",
    ]), "CHURN-SAVE"


def make(seed, n, exclude=frozenset()):
    r = random.Random(seed)
    out, seen = [], set(exclude)
    while len(out) < n:
        body, queue = ticket(r)
        name, co = r.choice(NAMES), r.choice(COMPANIES)
        text = " ".join(x for x in [r.choice(GREET), body, r.choice(SIGN).format(n=name, c=co)] if x)
        if text in seen:
            continue
        seen.add(text)
        out.append({"input": text, "expected": queue})
    return out


if __name__ == "__main__":
    test = make(20261208, 200)
    train = make(7, 800, exclude=frozenset(t["input"] for t in test))
    for name, rows, prefix in [("test.jsonl", test, "t"), ("train.jsonl", train, "tr")]:
        with open(name, "w") as f:
            for i, row in enumerate(rows, 1):
                f.write(json.dumps({"id": f"{prefix}{i:04d}", **row}) + "\n")
    from collections import Counter
    print("test", Counter(t["expected"] for t in test))
    print("train", Counter(t["expected"] for t in train))
