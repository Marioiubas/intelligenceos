# Intelligence OS: vision

> **Infrastructure for companies to own their AI.**

Companies should be able to run, improve and operate their own AI on hardware they control, without renting all of their intelligence from a frontier API. They need proof that it works and control over where their data goes.

This document reflects the founding conversation, which proposed the product, pricing hypotheses and the open-core split. It also reflects an audit of the four engine repositories done on 2026-12-08, which established what they can do today. Where the two disagree, the audit wins: see [ROADMAP.md](ROADMAP.md).

## 1. The problem

Small and mid-sized companies use AI in recurring workflows: support, extraction, internal agents and coding. They face four problems:

1. **Cost.** Every request is rented, at frontier prices, even when a small open model would be good enough for the task.
2. **Data.** Restricted data either goes to an external API, or the workflow does not use AI at all.
3. **Dependence.** Prompts, evaluations and fine-tunes are tied to one vendor's model.
4. **Proof.** Nobody can say with evidence whether the cheaper or private model is good enough, or whether the agent did what it claims.

Most cannot afford a GPU cluster to find out. They have a few workstations, a spare server, and some approved cloud.

## 2. The product

Intelligence OS is the control plane that turns the four open engines into one system:

| Engine | Role | Repository |
|---|---|---|
| **ComputeMesh** | Compute: cluster the hardware you already have (workstations, servers, approved cloud) into one pool | public, MIT OR Apache-2.0 |
| **NeuralSurgeon** | Personalization: training diagnostics today, adapting open-weight models to company data next | public, Apache-2.0 |
| **CodeProof** | Verification: evidence that code and agents do what they claim | public, MIT |
| **AegisQ** | Privacy and security: cryptographic inventory and post-quantum readiness | private until independently reviewed |

The platform adds what none of the engines has:
- **Model registry with pinned weights.** Every model has a provider, a location (`owned`, `confidential` or `external`), a license and a sha256 of its weights.
- **Task evaluations with honest statistics.** A model is good enough for a task only if the lower bound of its confidence interval clears the bar on enough samples. A small sample is `inconclusive`, never `pass`.
- **Policy-enforcing inference gateway.** It is OpenAI-compatible. A data class decides where a request may run. A task decides which models have earned the right to serve it. When nothing qualifies, the request is refused rather than silently sent elsewhere.
- **Deployments that need evidence.** An alias such as `orders` points to a model only while that model has a passing, fresh evaluation for the task. Rollback re-checks the evidence too.
- **One tamper-evident ledger.** Every evaluation, deployment, routing decision and engine verdict is a hash-chained record. A request whose routing decision cannot be recorded is not sent. This is the audit trail a regulated customer asks for.
- **Usage economics.** It reports the share of requests that ran on owned hardware, and the cost avoided.

The sales pitch is a measured version of the founding conversation's economics:

> 1,000,000 requests a month at $0.020 is $20,000. If 80% move to an owned model at $0.003, plus $1,000 of fixed infrastructure, the bill is $7,400: a 63% saving, *if quality on those tasks stays acceptable.*

The "if" is the product. Intelligence OS measures it for each task, with confidence intervals, on the customer's own data, and it refuses to route a task to a model that has not earned it.

## 3. First customer

The first customer is a small AI-native software company that:
- already has meaningful inference spend,
- runs a few recurring, well-defined AI workflows,
- has proprietary data it would rather keep in-house.

Banks and regulated enterprises are the long-term market, not the first one.

**The first deliverable** is a manually supported pilot. Pick one workflow, evaluate open models against the current API on the customer's data, deploy the winner on their hardware behind the gateway, and report the savings and the evidence. [examples/order-extraction](../examples/order-extraction) is that pilot in miniature.

## 4. Business model: open core

| Layer | License | Revenue |
|---|---|---|
| The four engines | Open source (AegisQ after review) | None directly. They are the distribution, the credibility and the hiring signal. |
| **Intelligence OS** (this repository) | Proprietary, private | Subscriptions |

Pricing hypotheses from the founding conversation. These are not validated, and nothing is sold yet:

| Plan | Price | For |
|---|---|---|
| Community | €0 | The open-source engines, run locally |
| Pro | €29/mo | Individuals: hosted evidence history, saved policies |
| Team | €199/mo | Shared workspace, protected gates, distributed execution on customer-managed workers, audit history |
| Enterprise | custom | On-premises, SSO, security policy management, cryptographic inventories, support |

**Start with a Team pilot at €100–300/month**, delivered by hand, and learn what customers actually pay for before fixing prices.

**The moat is not the code.** Agents make code easy to copy. The moat is:
- customer relationships,
- per-customer evaluation sets and evidence history,
- independent, reproducible benchmarks,
- trust earned by never faking a pass.

Customer data, fine-tunes and evaluation sets stay under the customer's control. Lock-in is not the strategy.

## 5. Competition

Several YC-backed companies are close:

| Company | Overlap |
|---|---|
| RightNow | Open-model hosting on dedicated GPUs |
| OpenLake | Continuously improving company-owned models |
| Munito AI | Private open-model inference in Europe |
| CTGT | AI behavior control and policy enforcement |
| Tinfoil | Confidential inference and training |

The difference is **use the hardware you have + evidence-gated routing + verification of what agents ship**, all in one ledger. None of these companies start from "prove the cheaper model is good enough for this task, then enforce it".

## 6. Design rules

1. **Never fake a pass.** No evidence, stale evidence, too few samples or an unverifiable report is `inconclusive`.
2. **Fail closed.** A request that no eligible model can serve is refused, not downgraded or sent outside.
3. **Content stays out of the audit trail.** The ledger records decisions, sizes and costs, never prompts or completions.
4. **The engines stay independent.** Intelligence OS reads their artifacts and drives their CLIs. It does not fork their logic.
5. **Local-first.** One binary and one SQLite file. Team features layer on top.
6. **Every claim in the README is backed by a test or a recorded run.**
