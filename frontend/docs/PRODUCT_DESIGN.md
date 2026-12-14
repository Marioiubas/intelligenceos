# Product design

## Who it is for

A company that already pays for AI inference, has a few recurring AI workflows, owns some hardware, and has data it would rather keep in-house. The first buyer is the person who has to answer three questions: *which model is serving this task, why is it allowed to, and where did the data go?*

Studio users, in order of how often they open it:

1. **The platform engineer.** They register models, connect machines, deploy aliases and read why a request was refused.
2. **The reviewer.** A security lead, an auditor or a customer's assessor. They read evidence, verify the ledger and check the policy.
3. **The buyer.** They want spend, the share of traffic on owned hardware, and whether quality held.

## The one idea

**Colour means evidence.** Every page answers "what is the evidence, and what does it say?" Verdicts (pass, fail, inconclusive), severities and focus are the only things with hue. Everything else is graphite on paper. If something on screen is green, a measurement put it there.

Each claim in the Studio links to the ledger record behind it. The `#seq` chip opens that record in a drawer. A page with no evidence says so, and does not fill the gap.

## Honesty rules the interface enforces

These come straight from the repositories' design rules and from the brief. They are the acceptance criteria for every screen.

| Rule | How the interface keeps it |
|---|---|
| Never fake a pass | Pass needs the lower bound of the 95% interval above the bar. Too few samples, stale evidence and unverifiable reports show as inconclusive, in their own colour. |
| Synthetic data is labelled | Demo mode carries a persistent banner, a "demonstration organisation" sidebar card, and "(illustrative)" on design-only examples. |
| Missing capability means unavailable, never simulated success | Live mode never falls back to demo data. An engine that cannot be reached shows the exact reason and the command that would produce the data. |
| Maturity is visible | Every page header carries a maturity badge from one register (`capabilities.ts`): Live, Via bridge, Experimental, Design only, Review-gated. The `/capabilities` page lists all of them. |
| Review-gated security is not a protection | AegisQ gateway, signed ledger and vault pages render behind a `ReviewGated` frame that says "Not operational, and not a protection" and lists the open gates (P0a, P0b, G-CRYPTO) with their real status. |
| A scan is not an audit | The AegisQ inventory says "a starting inventory to verify, not an audit", that a clean scan does not prove absence, that policy packs are UNREVIEWED, and that certificates are recorded, not trust-validated. |
| The Studio writes nothing it cannot prove | Registering a model and changing policy generate the exact TOML or CLI command for an operator to run and approve. Deploy and rollback are the only writes: in live mode, through the control API (`intelos api`) with its token, after a confirmation step. The server applies the same evidence gates as the CLI, records each accepted write in the ledger, and its refusals are shown verbatim. Without the control API, deploy and rollback are generated commands too. |

Words the interface never uses: quantum-safe, compliant, FIPS validated, certified, audited, production-ready, verified ZDR, stayed in region, proof of compliance.

## The vertical slice

The path a pilot walks, and the order the Studio's navigation follows:

1. **Infrastructure.** Connect a computer to the mesh (generated `cmesh` commands), see workers and jobs.
2. **Models.** Register a model (generated `[[models]]` TOML plus the approval step), see each model's weights pin, location and evaluations.
3. **Evaluations.** Interval bars per task against the bar, and CodeProof verification reports with requirement-level verdicts.
4. **Deploy.** The model detail page shows which aliases are deployed and the evidence behind each. Deploy and rollback stay on the CLI.
5. **Playground.** Send a request through the real gateway with a data class, and see the route explanation: which models were eligible, which were refused and why.
6. **Training.** NeuralSurgeon runs and findings, with live charts of the recorded scalars.
7. **Security.** The AegisQ inventory, plus review-gated designs for the parts that are not built.
8. **Ledger.** Every record above, with chain verification.

Economics, policy, developer and settings support the slice. Agents, workflows and knowledge are design-only previews of the roadmap, marked as such.

## The public site

The site has one job: make a technical buyer believe the evidence-first claim fast enough to ask for a pilot. Its one bold element is the hero: an animated illustration of the gateway's rule. Restricted requests only reach your own hardware, and a request no model has earned is refused. It is captioned as an illustration, not traffic. Directly below, a replay of the recorded run of 8 December 2026 shows the real decision as three lanes, drawn with the logo's location patterns: the owned model is selected on its 0.980 [0.950, 0.992] interval, and the external model is refused with the gateway's exact reason. The rest of the site is quiet text, with motion only where it explains something: the engines feeding one control plane, and the pilot steps drawing in order.

Rules for the site:

- Nothing is presented as sold. Pricing is labelled as hypotheses, and pilots are by hand at €100 to €300 a month.
- Every figure is either from the recorded run or labelled as illustrative or as a worked example.
- The security page lists what is not guaranteed, taken from the threat model, next to what is.
- Private repositories are not linked.
