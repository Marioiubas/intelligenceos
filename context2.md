# Noetform — Master Startup, Engineering and Brand Context

**Context version:** 2.0 | **Date:** 2026-12-14 | **Owner:** Marios Xenos (`Marioiubas`)

**Audience:** Engineering agents (Claude Code, Codex and other coding agents), technical collaborators and product designers working across the Noetform portfolio.

**Purpose:** Give a new session the product thesis, repository boundaries, reviewed technical baseline, research objectives, integration contracts, priorities and operating constraints necessary to make coherent decisions across eight repositories. This is a living orientation document, not a substitute for source code, current test evidence, a security approval, or a binding delivery schedule.

> Status rule: The capability descriptions below reflect repository snapshots and deployed-page inspections discussed through 2026-12-14. Re-audit the relevant branch, source, tests and interfaces before implementation. Distinguish implemented, executed, experimentally demonstrated, proposed, review-gated and production-ready. Never infer one from another.

> **Version 2.0 decision record:** The owner selected **Noetform** as the commercial/company brand on 2026-12-14. IntelligenceOS remains the internal control-plane repository and engineering codename. Preserve the existing repository names, protocols and deployment addresses until explicitly authorized to migrate them. Chronos is the eighth repository. The public feature names are the agreed brand architecture, not a declaration that all eight capabilities are production-ready. Trademark clearance and domain selection remain pending.

## 1. Company thesis

**Infrastructure for companies to own their AI.**

Noetform helps organizations run and improve intelligence on hardware and infrastructure they control, personalize pretrained open-weight models to business tasks, independently evaluate whether the results meet their needs, and control where sensitive information and agent authority go.

The central idea is not to train a frontier model from scratch. It is to make smaller, specialized, owned intelligence economically and operationally viable. A business should be able to use a suitable local model, an approved confidential provider or an external API according to the task, demonstrated quality and data policy — not because a vendor owns the default route.

The system should answer five questions before serving a workload:

1. Is this model or intervention good enough for this specific task, based on fresh and independently defined evidence?
2. Is the destination permitted for the data, identity and purpose?
3. What is the lowest total cost among eligible execution choices?
4. Can the available infrastructure actually run it with the required resource and isolation guarantees?
5. Can the decision, artifacts, authorization and outcome be inspected and reproduced?

If no candidate qualifies, fail closed or explicitly request human review. Do not silently downgrade quality, isolation, data policy or evidence requirements.

### Value proposition

- **Own compute:** schedule existing workstations, servers and approved rented capacity before buying more infrastructure.
- **Own adaptation:** use prompting, retrieval, constrained decoding, steering, representation tuning, targeted weight edits or fine-tuning according to evidence and cost.
- **Own evaluation:** define acceptance criteria outside the system being evaluated; record pass, fail or inconclusive evidence.
- **Own authority:** constrain execution, filesystem access, credentials, network egress and tool calls independently of agent intent.
- **Own data:** enforce permitted processing and retention; plan cryptographic migration and reviewed privacy mechanisms.
- **Own the lifecycle:** make all of the above accessible through one workspace, API and operator experience.

Suggested public positioning: **Your AI, on your hardware, with evidence.** The latest inspected homepage uses “with evidence” (earlier copy used “with proof”); avoid interpreting statistical or test evidence as mathematical proof of general correctness.

## 2. Product and repository map

| Repository | Customer-facing capability | Role | Primary implementation | Boundary |
|---|---|---|---|---|
| [IntelligenceOS](https://github.com/Marioiubas/intelligenceos) | Noetform Studio | Commercial product and control plane | Rust control-plane/CLI; Next.js/TypeScript Studio and site | Workspaces, registry, routing, evidence, orchestration, product UX |
| [ComputeMesh](https://github.com/Marioiubas/computemesh) | Noetform Fabric | Distributed compute orchestration | Rust | Machine placement, jobs, leases, artifacts, runtime supervision |
| [NeuralSurgeon](https://github.com/Marioiubas/NeuralSurgeon) | Noetform Forma | ML diagnostics and adaptation | Python/PyTorch | Training instrumentation, replay, surgery, model personalization |
| [CodeProof](https://github.com/Marioiubas/codeproof) | Noetform Evidence | Independent evaluation and software verification | Rust | Tests, mutation evidence, behavioral contracts, quality gates |
| [AegisQ](https://github.com/Marioiubas/quantumencrypt) | Noetform Trust | Data and cryptographic governance | Rust | Crypto inventory, migration, privacy policy and reviewed security mechanisms |
| [Sandbox](https://github.com/Marioiubas/sandbox) | Noetform Boundary | Secure process and agent execution | Rust | Isolation, brokered credentials, egress, tool authorization |
| [Constellation Phase 0](https://github.com/Marioiubas/constellation-phase0) | Noetform Vector | Heterogeneous accelerator research | Python simulators/validators; C++ Windows probe | Device topology and measured local placement; future AI runtime research |
| [Chronos](https://github.com/Marioiubas/chronos) | Noetform Rehearsal | Infrastructure reliability research | Java 25/JDK-only reference; parallel Rust port | Deterministic simulation, failure schedules, invariants, reproducible counterexamples |

Use these as independent engines with pinned versions and explicit contracts. Do not merge all eight into one repository, introduce circular dependencies, or force every engine into a single release cycle. IntelligenceOS owns the commercial integration, not the individual engines' domain logic.

### Commercial and open-source strategy

Observed visibility: IntelligenceOS, AegisQ and Chronos are private; ComputeMesh, NeuralSurgeon, CodeProof, Sandbox and Constellation Phase 0 have been public in the inspected snapshots. Preserve independent engine utility and existing license obligations. Public availability alone does not establish an open-source license: check actual LICENSE files and contributions, especially Constellation and Chronos, before distributing or incorporating code. Proposed strategy: open engines where appropriate, keep commercial orchestration, proprietary optimization, enterprise workflows and customer-specific assets private. AegisQ remains private pending its review/release process. Chronos currently reserves all rights; select an appropriate license and confirm ownership before distributing or incorporating it into independently distributed open-source components. Do not revoke existing rights or change visibility/licenses without owner approval. Do not publish customer data, private artifacts, credentials, or proprietary internals.

YC is a target, not an affiliation or a funding outcome. Focus on a specific customer problem and a working demonstration rather than the number of repositories.

## 3. Architecture and ownership

```mermaid
flowchart TD
  U[Studio / API / CLI] --> IOS[Noetform Studio / IntelligenceOS control plane]
  IOS --> CP[CodeProof: independent evaluation]
  IOS --> NS[NeuralSurgeon: diagnose and adapt]
  IOS --> CM[ComputeMesh: schedule and execute]
  IOS --> AQ[AegisQ: data and crypto policy]
  AQ --> SB[Sandbox: process authority and egress]
  CM --> SB
  NS --> CM
  CP --> CM
  CM -. experimental local placement .-> CO[Constellation AI track]
  CP -. evidence .-> IOS
  NS -. lineage and results .-> IOS
  SB -. execution evidence .-> IOS
  AQ -. policy and crypto evidence .-> IOS
  CH[Chronos / Rehearsal: offline simulation] -. failure scenarios .-> CM
  CH -. counterexamples .-> CP
  CH -. calibrated models .-> CO
```

This is a target responsibility diagram, not a diagram of verified current calls. In deployment, all relevant policies must apply before execution or external disclosure. Do not treat Sandbox as merely a downstream optional advisory check.

- **Product/control plane:** IntelligenceOS owns tenant/workspace identity, lifecycle, user-facing APIs, routes, model/deployment registry and orchestration. Use a modular control plane before introducing unnecessary microservices.
- **Evaluation plane:** CodeProof and independently controlled evaluation datasets/contracts decide what evidence meets a release requirement. A candidate-producing agent cannot rewrite its own acceptance criteria or approve itself.
- **Compute plane:** ComputeMesh chooses eligible machines, reserves resources, manages jobs and collects artifacts. Constellation may eventually help choose a local hardware execution plan; it is not a replacement for the cluster scheduler.
- **Execution/security plane:** Sandbox constrains process capabilities and credentials; AegisQ owns data-processing and cryptographic policy. Their denials compose restrictively. Neither overrides the other. The gateway is not by itself a network boundary.
- **Reliability research plane:** Chronos generates deterministic modeled failure scenarios, traces and counterexamples for ComputeMesh, CodeProof and other engines. It is an offline research/verification tool, not a mandatory production dependency or a production consensus service.
- **Evidence plane:** Preserve source records and artifact digests, correlate events and verify evidence in IntelligenceOS. Do not confuse an unsigned hash chain with a signed, independently witnessed audit ledger. Evidence of a decision is not evidence that every event was captured or that the decision was correct.

## 4. Noetform Studio — IntelligenceOS commercial control plane

**Repo:** `Marioiubas/intelligenceos` (private; default branch observed as `claude/sharp-ritchie-udj99b`).

**Deployments:**
- Public site: <https://intelligenceos-site.vercel.app>
- Protected Studio: <https://intelligenceos-studio.vercel.app>

### Observed baseline

The deployed site describes a local-first CLI/binary and ledger, pinned model weights, a task-evaluating OpenAI-compatible gateway, confidence-interval-based release/routing rules, policy approval, deployment aliases, evidence ingestion and audit/usage metadata. It describes refusal when no eligible model exists. Verify actual code and runtime before relying on any guarantee.

Studio 0.1 was inspected through authorized Vercel HTML fetching on 2026-12-13/14. Its maturity register reported 12 live, 7 bridge, 2 experimental, 8 design-only and 3 review-gated capabilities (32 total); this is its own register, not independently executed capability verification. It exposes demo/live modes, Overview, Models, Playground, Agents, Knowledge, Workflows, Training, Evaluations, Infrastructure, Security, Evidence Ledger, Policy, Vault, Economics, Developer and Settings. Some live routes require configured backend endpoints; bridge and design-only pages may not be functional. Never turn fixtures into a purported live success.

Current deployed security disclosures: caller-declared data class rather than automatic content detection; owned-location label is configuration; bypass possible outside the gateway; no rate limiting/per-client quota at the inspected snapshot; no independent approval of AegisQ privacy/vault/signed-ledger designs. The recorded Qwen demonstration is synthetic and historical, not a live benchmark. Vercel protection is not application-level tenant authentication or authorization.

### Target product

Model registry and playground; knowledge/retrieval engine with access controls; restricted Agent Studio and durable workflow engine; Training/Personalization Studio; Recovery Lab; Evaluation Center; Infrastructure Manager; Security Center; evidence and policy views; model deployment and rollback; routing economics; developer SDK and API; self-hostable deployment. Add live integration progressively rather than more mock screens.

Recommended stack: keep existing Rust CLI/control plane and TypeScript/Next.js frontend; Python ML adapters as needed; typed versioned APIs, established identity/OIDC, PostgreSQL and S3-compatible storage only when needed for team state; local-first remains supported. Use pgvector or another mature retrieval solution when justified. Instrument metadata with OpenTelemetry without logging private prompts. Prefer a modular monolith and narrow adapters over an unneeded distributed control plane.

Latest public-homepage HTML inspection (2026-12-14): the site now links to a Studio demonstration using demonstration data with no sign-up; the link target and interactions were not tested in that inspection. The recorded 8 December synthetic order-routing replay advertises a `json_fields` score of 0.980, lower 95% interval endpoint 0.950, threshold 0.80 and 200 samples, Qwen2.5-0.5B on four vCPUs/no GPU. This is a separate metric and experiment from the 52.5% exact-match NeuroSurgery result; never combine or compare them as if they were the same score.

**Immediate priorities:** working pilot contact/application (previous site had a placeholder), real model benchmark, actual engine integration, tenant/authentication design, public isolated synthetic demo, evidence ingestion and deployment/rollback. Do not expose protected Studio or private API endpoints by changing deployment protection without explicit permission.

## 5. Noetform Fabric — ComputeMesh: distributed orchestration

**Repo:** `Marioiubas/computemesh`. Rust; MIT OR Apache-2.0 in the inspected README. Main snapshot `4108eea9b005a4f7e371ad1a6b31079a436375e6` (v1.2.1 changelog); integration and service branches exist, not assumed merged.

### Reviewed capabilities and limitations

- TLS 1.3 coordinator/worker links with fingerprint pinning; separate worker/admin tokens and per-worker revocation.
- Durable SQLite coordinator state, leases, retries, cancellation and at-least-once execution. Side effects must be idempotent or fenced; stale attempts cannot publish accepted results.
- Hardware-aware whole-GPU allocation, NVIDIA/Apple discovery, CPU/memory reservations, device tags and environment assignment.
- Content-addressed whole-file artifact distribution, task workspaces, collection, dependency jobs and portable batch commands.
- Native worker launches with worker-user rights; workspace directories, `CUDA_VISIBLE_DEVICES` and reservation accounting are not isolation or operating-system resource enforcement.
- No assumed transparent cross-machine RAM/VRAM pool, strong tenant isolation, HA or distributed tensor runtime. Read current service branches before changing APIs.

### Target work

Stable management API, worker capability manifests, Python/TypeScript SDK, real telemetry, persistent inference supervision, readiness and recovery, model-aware placement, enforceable CPU/memory/device limits, Sandbox-backed execution, and integration with Constellation calibration. Add runtime adapters for llama.cpp first, then vLLM/MLX or other engines where needed. Start with independent jobs and replicas, not sharding one model across arbitrary computers. Later: chunked CAS, placement-aware transfer, gang scheduling, distributed training/runtime adapters and HA if justified. Use existing collective libraries; distinguish network placement from tensor execution. Measure physical multi-host workloads, not only same-host simulations.

## 6. Noetform Forma — NeuralSurgeon: training diagnostics and model personalization

**Repo:** `Marioiubas/NeuralSurgeon`. Python/PyTorch, Hugging Face/PEFT. Reviewed campaign commit `db1ca1676388f7730ae7a090ef9473fe39b624e78145f437719128da528261cc`.

### Implemented and experimental baseline

Instrumentation for training metrics, gradients, activation and weight statistics; detectors; recording profiles; live intervention commands; checkpoint replay and counterfactual experiments; diagnostic UI/CLI/MCP; pinned model loading; dataset versioning; LoRA training; adapter registry, lineage and export; memory prechecks/watchdog. Live surgery and personalization remain experimental where documented. Do not equate altering training dynamics with editing learned knowledge.

### NeuroSurgery Campaign I — actual reported results

Sources: [protocol](https://github.com/Marioiubas/NeuralSurgeon/blob/db1ca1676388f7730ae7a090ef9473fe39b624e78145f437719128da528261cc/docs/research/NEUROSURGERY_PROTOCOL.md), [results](https://github.com/Marioiubas/NeuralSurgeon/blob/db1ca1676388f7730ae7a090ef9473fe39b624e78145f437719128da528261cc/docs/research/NEUROSURGERY_RESULTS.md), [weight intervention research](https://github.com/Marioiubas/NeuralSurgeon/blob/db1ca1676388f7730ae7a090ef9473fe39b624e78145f437719128da528261cc/docs/research/WEIGHT_INTERVENTION_RESEARCH.md).

Synthetic order extraction: 400 train, 60 validation, 80 test rows; distinct held-out test templates/vocabulary. One seed, Linux 4 CPU cores, FP32, 120 steps, deliberately planted 50x learning-rate fault at step 30. Intervention applied at step 31 through MCP. Reported exact-match test accuracy:

| Model | Base | Healthy | Faulty | Agent restores LR | Fixed-rule update scale |
|---|---:|---:|---:|---:|---:|
| SmolLM2-135M-Instruct | 0% | 21.25% | 1.25% | 21.25% | 16.25% |
| Qwen2.5-0.5B-Instruct | 0% | 43.75% | 0% | 52.5% | 76.25% |

Qwen agent arm restored valid JSON from 0% to 100%; this is not 100% task correctness. The fixed rule retained a higher effective LR, so the comparison does not establish agent superiority. Original detector missed SmolLM2's fault; `lr_jump` was added after the first run, so the later test was not blind. Healthy Qwen had a false loss-spike warning. CPU replay matched 10 recorded loss steps exactly, with max difference 0.0, not universal bitwise state equivalence. Counterfactual branches restored 20% test exact match vs 0% control on 40 rows. Clipping worsened the selected LR fault; a separate genuine gradient fault remains untested. Freezing half the adapters partly recovered performance; freeze-all failed. Activation steering failed on the tested layer/model/task and damaged unrelated fields. No reliable factual weight edit demonstrated.

MPS campaign training was refused under memory pressure; only baseline evaluation ran on that Mac. Do not claim real-model MPS/CUDA surgery success from this campaign. The reports listed 13 defects/limitations (7 reported fixed, 6 open); notably scheduler overrides, detector false alarms, evidence persistence overstatement, MPS estimate calibration, MCP arguments and snapshot storage. A failed branch serialized nonstandard JSON `NaN`; use null with explicit status. Re-audit fixes before claiming regression success. LoRA snapshots stored frozen base weights (~519 MB each for the 135M model); implement immutable-base references plus all mutable state, including buffers, optimizer/scheduler/scaler/RNG/data cursor as applicable. Preserve replay fidelity.

### Research track A: Recovery Lab

- Blinded randomized fault suite with healthy controls, multiple fault types, at least 3–5 seeds and untouched test data.
- Compare deterministic fixes, agent-assisted fixes, rollback/retrain, early stopping and counterfactual selection under matched conditions. Measure precision/recall, unnecessary interventions, recovery quality/time, compute and storage.
- Agent observes through read-only MCP, proposes evidence-backed changes; authorized operations obey both Sandbox and NeuralSurgeon policies. A trusted controller checks numerical limits and step boundaries. No arbitrary host access, base-weight overwrite or automatic promotion.
- Distribute independent replay arms using ComputeMesh and evaluate independently with CodeProof. Validate actual schemas; existing `intelligenceos.json`, `computemesh_jobs.json`, `codeproof_contract.json` exports are project-specific, not verified interoperability.

### Research track B: low-cost personalization

Hypothesis: some business behavior can be adapted with less lifecycle compute than LoRA/QLoRA by leveraging representations already learned in pretrained models. No proven universal cost advantage yet.

Separate behavioral adaptation, factual knowledge adaptation and genuinely new capabilities. Benchmark no-change, optimized prompting/few-shot, retrieval, constrained decoding, static activation steering (ActAdd/CAA), learned representation interventions (ReFT/LoReFT), compatible targeted weight editing (ROME/MEMIT), LoRA/QLoRA and justified hybrid combinations. RAG is usually preferable for changing inventory/prices, documents and access-controlled facts. Do not use model behavior as an authorization control or store raw private/customer personal records or secrets in reusable weights.

Use matched contrastive examples, separate extraction/calibration/test sets, multiple layers and token-position policies, strengths and directions; test same-norm random/shuffled-label controls and examples already correct. Use a competent baseline. Activation patching and causal localization can guide candidate search; correlation is not causal proof. Targeted edits require paraphrase/generalization, specificity, unrelated-capability retention, sequential edits, contradictions, reversibility and forgetting checks. Preserve base weights, record separate intervention deltas/artifacts, isolate concurrent requests/tenants, never promote without external evaluation.

Optimize measured end-to-end cost subject to minimum task quality, maximum collateral degradation, data policy and resource requirements. Include search cost, validation, adaptation, latency, throughput, storage, energy if measured and inference lifetime. A tiny steering vector is not evidence of lower total cost. Start with existing PyTorch methods; add native acceleration only for measured bottlenecks.

## 7. Noetform Evidence — CodeProof: independent verification and evaluation

**Repo:** `Marioiubas/codeproof`. Rust/MIT in inspected snapshots. Prior source reviews established static evidence analysis, test/coverage mapping, mutation testing, evidence reports, contracts, signed report mechanisms and MCP/CI integrations; Studio's register described CodeProof 0.13.0 and experimental agent evaluation. Verify exact release and current schemas before use.

Goal: make it difficult for generated code, agents or models to satisfy superficial checks while failing the real task. Software tests, mutation evidence and statistical model evaluations provide bounded evidence, not proof of arbitrary correctness.

Priorities: low false-positive analysis on real repositories, stable evidence API, protected evaluation policies and datasets, explicit pass/fail/inconclusive, model/agent regression and adversarial evaluations, calibration/contamination checks, sample-size and freshness requirements, reproducible provenance, isolated evaluation execution. Integrate with ComputeMesh for parallelism, Sandbox for isolation, NeuralSurgeon for candidate validation and IntelligenceOS for routing/release gates. A failed, stale, unverifiable or unsupported evaluation cannot become a pass because of a missing report or an empty denominator. Keep candidate and evaluation authority separate.

## 8. Noetform Trust — AegisQ: cryptography and privacy governance

**Repo:** `Marioiubas/quantumencrypt` (private). Rust/MIT OR Apache-2.0 in inspected release candidate. `dev/2.x` snapshot `37622d3b3e5297cb105c9d455e25cf382556771c3805ec70268ff8b5f9f24e56` contains P0a remediation packet. Default/release branches may differ.

### Current vs planned

Existing read-only crypto discovery, CBOM/SARIF, policy/risk and migration reporting, approved-target TLS/SSH probing and provider benchmark/KAT tooling. Probes record observations, not trusted service authentication; do not reuse record-only certificate verification for a gateway. Scanner output is a starting inventory, not an audit. No “quantum safe” blanket claim. Standard algorithms and FIPS module validation are distinct.

P0a documents address 23 prior design review findings (TLS, pseudonymization, signed ledger and vault). See [handoff](https://github.com/Marioiubas/quantumencrypt/blob/dev/2.x/docs/review/P0A_HANDOFF.md). These are remediated design proposals, not cryptographic code or independent approval. Privacy gateway, reversible pseudonymization, signed checkpoints and key vault remain gated until applicable human reviews and implementation validation. The owner-only `docs/reviews/LEDGER.toml` entry observed for algorithm classification was self-reviewed by the owner; it does not satisfy the repository's independent-review requirement or approve the signed ledger. Do not write, alter or fabricate independent reviews, signatures or signoffs as an agent. Exact reviewed paths/content hashes and independent qualified reviewers are required. Respect G-SEC/G-CRYPTO and P0a/P0b gates.

### Direction and sequencing

Build ungated AI inventory (AIBOM) and unified policy format/inheritance/tests where allowed. Then, subject to approvals: authenticated TLS with actual approved negotiated group and peer verification before data; external secret manager/federation; data-class and destination enforcement; redaction/DLP; durable audit intent before egress and outcome afterward; independent checkpoint signer/anchors; scoped pseudonymization; reviewed envelope/key lifecycle; confidential execution/attestation later. No automatic restricted-data declassification through pseudonyms. Hybrid TLS protects transport, not plaintext at the provider. Distinguish local hash chain from signed ledger, freshness and completeness. Never invent cryptographic primitives; use established libraries and qualified review.

AegisQ defines data/crypto policy. Sandbox owns process confinement and task credential injection; use explicit interfaces and restrictive composition, not duplicate vaults or conflicting authorities.

## 9. Noetform Boundary — Sandbox: capability-based execution and credential broker

**Repo:** `Marioiubas/sandbox`. Apache-2.0 Rust workspace under `code/`; top-level Obsidian vault is design record. Inspected baseline `26619519cc419c26b9913dd93c2094c1368eec5d`; main advanced to `3aa980296dbe76c7ce46046a0076dca2ed7a69f1` during review, not fully audited. [Threat model](https://github.com/Marioiubas/sandbox/blob/26619519cc419c26b9913dd93c2094c1368eec5d/code/docs/threat-model.md).

### Existing foundation

`broker run -- <command>`; macOS Seatbelt and Linux bubblewrap/Landlock/seccomp; brokered network/DNS, egress rules, selective TLS termination, per-session credential sentinels, Cedar authorization, approved repository policy narrowing, least-privilege suggestions (not auto-applied), MCP pinning/authorization, scoped identity/credentials and hash-chained external audit. Key crates: launcher, netguard, tls, l7, creds, policy, grant, audit, learn, mcpguard, brokerd, broker-cli. Conformance and fuzzing records exist; verify recent CI and platform-specific results before integration.

The process tier shares the host kernel. It cannot prevent misuse within valid grants or eliminate all exfiltration channels. Allowed destinations can carry sensitive data; tool pinning is not proof of tool safety. Some local server/test workflows and account-login modes are incompatible; audit denial coverage is incomplete. Do not claim hostile multi-tenant or GPU isolation. Do not relax sandbox invariants to make a demo work.

### Integration priority: high

1. Define execution capability and lifecycle contracts; ComputeMesh supports explicit Native (trusted), Broker, future Container/MicroVM profiles. Missing required isolation must wait/fail closed. Start with one tested host, then macOS/Linux; Windows only when a validated backend exists.
2. Worker owns job/attempt identity, limits, cancellation and artifact fencing. Broker owns confinement and grants; enforce OS CPU/memory/PID/device limits separately from scheduling. Protect host credentials, tokens, eval datasets, policy files and artifacts; no raw secrets in job manifests.
3. NeuralSurgeon research agent runs confined with bounded MCP calls to a trusted controller. CodeProof tests/evals use appropriate isolation. Use stronger reviewed isolation for truly untrusted workloads.
4. AegisQ policy restricts data/egress; broker grants cannot loosen it. Avoid duplicating credential stores, and retain correlation IDs for separate audit sources. Existing rustls/ring does not automatically implement AegisQ's proposed PQ hybrid TLS.
5. IntelligenceOS Studio exposes session scope, approvals, denials, resource usage and evidence without private content or credential values.

## 10. Noetform Vector — Constellation: heterogeneous hardware research

**Repo:** `Marioiubas/constellation-phase0`, snapshot `e17169ab0a8a6e45fe112a34790ee0aa2394302f`. Original purpose: validate heterogeneous multi-GPU D3D12 render-pass splitting on Windows 11, without SLI/NVLink. Python admission/split-frame simulators, strict manifest validator, C++/CMake topology probe, benchmark acceptance scripts. The source is frozen; first Windows bench build and G1 acceptance remain outstanding in reviewed docs. G2 is not passed. Do not overwrite or bypass the frozen program or conflate simulations with real device performance. [Program](https://github.com/Marioiubas/constellation-phase0/blob/e17169ab0a8a6e45fe112a34790ee0aa2394302f/docs/phase0/00-program-overview.md), [gates](https://github.com/Marioiubas/constellation-phase0/blob/e17169ab0a8a6e45fe112a34790ee0aa2394302f/docs/phase0/07-go-no-go.md).

### New AI feasibility track (proposed, not implemented)

Create separate experimental code/branch or an explicitly approved runtime repository. Rust-first runtime for ownership, scheduling, topology, memory planning, telemetry and lifecycle. Use narrow C ABI where needed, CUDA C++/vendor libraries for NVIDIA, HIP for AMD, Metal for Apple, optional Vulkan/Level Zero/D3D12 when justified. Keep Python/PyTorch bindings. Do not rewrite the frozen C++ probe before validating it, and do not implement every backend simultaneously. CUDA alone is NVIDIA-specific; no transparent cross-vendor GPU or VRAM pooling claim.

Start with physical hardware discovery, stable device identity, transfer/sync calibration (PCIe/NUMA/peer access), memory admission and versioned capability manifests for ComputeMesh. Benchmark single-device reference and established llama.cpp/PyTorch/runtime placement before custom kernels. Distinguish multiple model replicas from model-layer partitioning, pipeline execution and tensor parallelism. Aggregate device memory is not one physical allocation; include quantization metadata, activation buffers, KV cache, runtime overhead and topology. Offload only when measured critical-path compute benefit exceeds transfer, sync, redundancy and overhead, or when it enables a feasible otherwise-unavailable configuration. Report correctness, throughput, TTFT, p95/p99, sustained behavior and costs; decline bad placements.

Potential NeuralSurgeon work: device-local activation reductions, batched contrastive passes, low-rank ops, fused intervention kernels and checkpoint movement, only after profiling shows real benefit. Maintain CPU reference/numerical tests. ComputeMesh remains machine-level scheduler; Constellation is experimental local acceleration/placement. Do not make the startup's pilot depend on a custom GPU runtime.

## 11. Noetform Rehearsal — Chronos: infrastructure reliability and simulation

**Repo:** `Marioiubas/chronos` (private; original material all rights reserved pending owner-selected license). Main inspected at `256022f464abd42b0bae9b9a2c5cc1b78e8d01ee` (Java v0.1 foundation). The substantially newer `claude/blissful-gates-63nq3i` development branch was inspected at `9457a61ef68c2d7e96c0995fa7764a0c68dbd0dc` on 2026-12-14. It contains the Java v1.29 laboratory and the parallel Rust R1/R2 port. Do not mistake the stale main README or development README's v1.9 introductory text for the latest implementation status. Re-audit the active branch before work.

Sources: [development status](https://github.com/Marioiubas/chronos/blob/9457a61ef68c2d7e96c0995fa7764a0c68dbd0dc/docs/01-project/status.md), [ADR-0041 Rust port](https://github.com/Marioiubas/chronos/blob/9457a61ef68c2d7e96c0995fa7764a0c68dbd0dc/docs/05-decisions/0041-rust-port.md), [Java v1.29 successful CI](https://github.com/Marioiubas/chronos/actions/runs/44051907522).

### Existing foundation and maturity

- Java 25/JDK-only educational reference: single-threaded deterministic discrete-event scheduler ordered by logical tick and insertion sequence, seeded SplitMix64 streams, virtual network with jitter/loss/partitions, timers and node clocks, crash/recovery and modeled disk/power faults.
- Java consensus laboratory: Raft elections, replication, majority commitment, PreVote, CheckQuorum, client sessions/deduplication, ReadIndex/lease read experiments, leadership transfer, snapshots, membership changes and joint-consensus experiments. Swing/AWT lab, trace/control recording, replayable run files, experiment plans, invariant monitors, charts and reproducible reports. These are models, not deployed infrastructure.
- Java v1.29 records report 788 tests, 150 regenerated CSV datasets and 98,730 simulation runs. These are reported verification results, not independently rerun in this review. A prior CI run succeeded. Logical ticks are not physical seconds; finite seeded runs are evidence under a model, not proof of general correctness.
- Rust port lives under `rust/`, currently one std-only Cargo package. R1 deterministic core/scheduler/randomness and R2 network/flood demos reported completed, with golden-fixture byte parity and 96 seeded flood variants compared with Java. Raft and broader experiment/report/lab parity are not complete. The last two port CI runs were marked failed ([R1](https://github.com/Marioiubas/chronos/actions/runs/49334151546), [R2](https://github.com/Marioiubas/chronos/actions/runs/49336828570)); job logs were unavailable to the reviewer, so the cause is unknown. Do not claim a green Rust port.

### Port and integration decisions

Preserve the Java implementation, academic documentation, defense materials, committed datasets and golden fixtures. Continue the owner-approved parallel Rust port under ADR-0041; complete parity milestone by milestone, resolve CI, keep Java authoritative until an explicit transition. Do not change the standard-library-only requirement or split the workspace prematurely. Reconsider serialization/testing dependencies and commercial crate boundaries only through an approved ADR after parity. Keep deterministic core free of wall-clock time, unordered iteration affecting output and nondeterministic scheduling. Rust parity is evidence for exercised fixtures, not a proof of implementation equivalence. Use established consensus implementations for a future production replicated coordinator; do not promote the simulated Raft code to production.

| Integration | Proposed role |
|---|---|
| Chronos + ComputeMesh | Model actual registration, placement, lease expiry/fencing, retries, cancellation, stale artifact publication, coordinator restart/failover, clock drift, worker churn and durable acknowledgments. Check invariants against the real protocol. |
| Chronos + CodeProof | Export versioned failure schedules, traces and invariant violations; minimize counterexamples, preserve seeds/revisions and create regression contracts; differential test against real processes. |
| Chronos + Constellation | Simulate placement/transfer/synchronization/memory and device-fallback costs from calibrated physical measurements. Do not substitute simulation for bench acceptance. |
| Chronos + Sandbox/AegisQ | Model policy freshness, revocation bounds, duplicate external actions, audit failure and key rotation under partitions; do not replace conformance tests or independent security/crypto review. |
| Chronos + NeuralSurgeon | Model distributed training-worker stragglers, interrupted replay arms, checkpoint failure and delayed telemetry; NeuralSurgeon remains authoritative for actual model behavior. |
| Chronos + Studio | Future Reliability Studio (Rehearsal): scenario editor, cluster topology, event timeline, failure injection, invariant evidence and replay. Clearly label simulated vs observed data. |

Prioritize the ComputeMesh lease/coordinator model and CodeProof evidence integration. Define versioned scenario, trace and invariant contracts. Add seeded fault-schedule generation, bounded state exploration, counterexample minimization and physical differential tests. Safety and liveness are separate: state timing/majority assumptions; no universal availability claim under arbitrary partitions. Keep actual at-least-once execution semantics; do not promise exactly-once side effects from lease fencing. Parallelize independent simulations with ComputeMesh, with idempotent outputs. Use the existing Java reference for immediate research if useful; do not make Rust completion or a Reliability Studio a pilot launch prerequisite.

## 12. Cross-repository contracts

The following contracts are proposed logical types. Audit and reconcile them with existing `intelos`, `cmesh`, CodeProof, NeuralSurgeon and broker formats before implementing. Do not invent a competing schema for every adapter. Put canonical interface definitions and compatibility fixtures under an owner-approved shared integration directory in IntelligenceOS; publish a versioned subset/SDK only when authorized.

| Contract | Minimum information |
|---|---|
| `ModelSpec` | Model ID, source, pinned revision and weight digest, license, tokenizer/config digest, runtime requirements, adapter/intervention IDs |
| `DatasetSpec` | Dataset ID and digest, split role, class, authorization, schema, version and retention; no raw sensitive data in metadata |
| `NodeSpec` | Worker identity, platform, capabilities, device topology and memory budgets, isolation profile, calibration timestamp |
| `WorkloadSpec` | Workspace, workload/attempt IDs, executable and arguments, model/data refs, resource and isolation requirements, time/budget, policy digest, allowed outputs and cancellation semantics |
| `ExecutionGrant` | Principal, purpose, scope, permitted actions/destinations, expiry, policy version, credential refs (never values), approval requirements |
| `ArtifactRef` | Digest algorithm and digest, size, media/schema type, producer/attempt, access class, location ref, lineage and retention |
| `InterventionSpec` | Base digest, adapter/delta/vector identity, operation, layer/position/rank/strength, calibration provenance, compatibility, side effects, reversibility |
| `EvidenceReport` | Evaluator identity/version, subject digest, task and policy digest, dataset split/digest, sample size, metrics/intervals, explicit verdict, freshness, evidence refs, integrity/authenticity metadata |
| `PolicySpec` | Owner, version, data classes, identities/purposes, allowed routes/tools, resource and quality constraints, expiry/revocation, approval and denial semantics |
| `DeploymentSpec` | Alias, exact candidate/runtime version, evaluated task, approved evidence refs, policy, health state, activation/rollback records |
| `SimulationScenario` | Model/version, topology, logical-time units, seed/PRNG, initial state, fault/event schedule, bounds, invariants, calibration provenance |
| `SimulationEvidence` | Scenario/trace digests, code/model revisions, checked invariants, counterexample and replay reference, explored bounds, failure/simulation status; never present as live telemetry |
| `AuditEvent` | Event ID, source engine, correlation/attempt IDs, time, actor, action, policy/evidence refs, outcome and reason, source-chain metadata; content minimized |

### Contract invariants

- Version all schemas and use strict parsing (no NaN/Infinity, duplicate keys, accidental coercion or unbounded fields). Failed and skipped metrics are null plus a status, not zero-success defaults.
- Pin model, adapter, dataset, runtime and evaluation artifacts by digest/revision. A change that invalidates evidence requires reevaluation. Report unknown and stale capabilities explicitly.
- Bind grants and results to workspace, principal, workload and attempt. Retry idempotently; fence stale attempts; enforce deadlines/cancellation; prevent cross-tenant artifact reuse unless explicitly permitted. Distinguish reservations from enforcement.
- The control plane must not trust an agent's self-reported privilege, evidence, data class or isolation status without an applicable enforcement/verification boundary. Record source and assurance level. Policy changes and deployment promotions require independently authorized decisions.
- Source logs remain separate; normalize only necessary metadata into the product ledger. No claim of global signed or complete audit until designed, reviewed and tested. Keep credentials out of schemas and logs.

### Integration ordering

| Producer → consumer | Integration goal |
|---|---|
| ComputeMesh → IntelligenceOS | Live worker/job/inference capabilities, submission and cancellation, artifact collection |
| NeuralSurgeon → ComputeMesh | Independent training, steering search and replay branches |
| NeuralSurgeon → CodeProof | Pinned candidates, held-out evaluation contracts and evidence |
| CodeProof → IntelligenceOS | Verified, task-specific deployment and routing evidence |
| Sandbox → ComputeMesh | Capability-aware, policy-constrained execution adapter |
| Sandbox → NeuralSurgeon / CodeProof | Confined research agent and evaluator sessions with protected data and artifacts |
| AegisQ → Sandbox / IntelligenceOS | Restrictive data/egress policy and approved cryptographic requirements |
| Constellation → ComputeMesh | Experimental measured topology and local placement capabilities |
| Constellation → NeuralSurgeon | Optional profiled native kernels and transfer optimization |
| Chronos → ComputeMesh / CodeProof | Reproducible modeled failures, invariants, counterexamples and regression fixtures; validate against real implementation |
| Chronos ↔ Constellation | Calibrated topology and execution-cost models; separate simulated from observed results |
| Chronos → IntelligenceOS | Offline simulation reports, replay evidence and future Rehearsal views |
| All engines → IntelligenceOS | Versioned status, provenance, metrics, errors and evidence |

Use a CLI adapter or local API first where it already exists and is secure enough. Do not make private services publicly reachable solely for frontend connectivity. Add a versioned managed API only when required. For each integration, specify producer and consumer versions, trust boundary, authenticated transport, failure semantics, fixture, smoke test and end-to-end acceptance test.

## 13. First commercial vertical slice

Focus on a narrow, recurring business task such as order extraction or support classification. Start with synthetic or authorized data; do not assume any existing agency customer has consented to a pilot.

1. Operator registers an owned worker and pinned open model, views actual readiness and resource capabilities.
2. Define task, output schema, representative data splits, quality threshold, acceptable latency/cost, data destinations and isolation requirements. Freeze independent final test data.
3. Evaluate the current API/model baseline (external API only with authorized data), local base model, prompt/retrieval approaches and an adapted candidate. Add steering/ReFT/weight edits only when supported and evaluated.
4. ComputeMesh runs independent candidate jobs. NeuralSurgeon records adaptation, diagnostics, lineage and intervention evidence. Sandbox restricts applicable workload/agent access; enforce data policy independently.
5. CodeProof-compatible independent evaluator scores accepted outputs, uncertainty and regressions. Reject stale, below-threshold and inconclusive candidates; enforce protected criteria.
6. IntelligenceOS registers an eligible deployment and routes the task through the permitted model/destination. Show the explanation and demonstrable refusal of an ineligible route. Keep sensitive content out of decision metadata.
7. Operator can inspect performance, cost per accepted task, failure/approval/recovery history and rollback. Human review before sensitive business writes or model promotion.

**Initial success:** one repeatable, genuinely integrated demonstration with real models and honest live status, not eight unfinished feature sets or synthetic dashboard statistics. Test on a clean environment and at least two physical workers when claiming multi-host execution. If all candidate methods fail the customer's bar, the outcome is inconclusive/fail, not a fictional deployment.

## 14. Prioritized roadmap

These are proposed milestone dependencies, not dates or guaranteed completion promises. Independent security review and customer discovery should run in parallel with permitted implementation.

| Priority | Work | Primary owner(s) |
|---|---|---|
| P0 | Repository/branch inventory; verify actual APIs, CI, licenses, capabilities; canonical contracts and fixtures | IntelligenceOS + all |
| P0 | Working pilot application/contact, focused messaging, customer interviews | IntelligenceOS / owner |
| P0 | Live compute status and inference service management; bounded native vs broker execution | ComputeMesh + Sandbox |
| P0 | Application identity, protected policy/eval data, deny-default routing and honest evidence status | IntelligenceOS + CodeProof |
| P0 | NeuralSurgeon defect remediation, adapter-aware snapshots, strict reports, CPU/MPS/CUDA validation within hardware budget | NeuralSurgeon |
| P0 | AIBOM and other explicitly ungated work; independent AegisQ review handoff | AegisQ |
| P0 | Fix Chronos port CI and preserve Java/Rust parity (research track, not a pilot blocker) | Chronos |
| P0 | Noetform brand migration plan, capability-first copy, trademark/domain clearance, verified pilot CTA | IntelligenceOS / owner |
| P1 | Actual end-to-end adaptation/evaluation/deploy/rollback path and safe public synthetic demo | IntelligenceOS + ComputeMesh + NeuralSurgeon + CodeProof |
| P1 | Broker conformance integration, agent permissions, isolation capabilities, resource enforcement and audit correlation | Sandbox + ComputeMesh + IntelligenceOS |
| P1 | Blinded training fault campaign; low-cost personalization benchmark; frozen final evaluation | NeuralSurgeon + CodeProof + ComputeMesh |
| P1 | Retrieval/knowledge access controls, restricted agents and human approvals, usage/cost per accepted task | IntelligenceOS |
| P1 | Reviewed privacy gateway milestones only after required approvals | AegisQ + Sandbox |
| P1 | Chronos scenario/evidence schema, ComputeMesh lease model and CodeProof counterexample integration | Chronos + ComputeMesh + CodeProof |
| P2 | Bounded fault exploration, calibrated simulations, Reliability Studio prototype | Chronos + relevant engines |
| P2 | Experimental local topology calibration and measured placement with one supported backend | Constellation + ComputeMesh |
| P2 | Recovery Lab and Personalization Studio, multi-seed candidate search and cost-quality frontier | NeuralSurgeon + IntelligenceOS |
| P2 | Additional device backends, distributed training/runtime adapters, reviewed vault/signed audit/confidential execution | Relevant engines; gates apply |
| P3 | Custom GPU kernels, heterogeneous tensor runtime, advanced weight/concept editing, marketplaces/HA as demand warrants | Research tracks |

Suggested next-cycle engineering split (revised planning hypothesis, not an owner-mandated allocation): IntelligenceOS/Studio 25%, NeuralSurgeon/Forma 25%, ComputeMesh/Fabric 15%, Sandbox/Boundary 15%, CodeProof/Evidence 8%, AegisQ/Trust 5%, Chronos/Rehearsal 4%, Constellation/Vector 3%. This is a planning hypothesis excluding sales and independent review, not a constraint. Do not spend most of the cycle on a custom hardware runtime or speculative weight-editing methods at the expense of the first real pilot.

## 15. Research, economics and commercial evidence

Measure **cost per accepted task**, not just price per token or the number of trainable parameters. For a method m and a workload volume N, compare:

```text
lifecycle_cost(m, N) = adaptation + candidate_search + evaluation
                     + deployment + storage + operations
                     + N * inference_cost + human_correction_cost
cost_per_accepted_task = lifecycle_cost / accepted_tasks
```

Compare only eligible methods with the same task, policy, quality and latency requirements. Include retries, failed outputs, correction effort, accelerator-hours, idle capacity, energy where measured, setup costs and maintenance. Report assumptions and uncertainty. Use matched evaluation budgets and pinned model revisions. For model/task selection, apply hard eligibility constraints first, then optimize cost/latency/quality among eligible candidates. A confidence interval over a small synthetic dataset does not establish safety on real traffic.

Research quality requirements: preregister outcomes and budgets; independent final test split; paired samples and between-seed uncertainty; report all failed/skipped/inconclusive arms; compare random and healthy controls; do not tune on final test results; preserve raw logs and digests, hardware/software environment, reproducible scripts and license/consent provenance. Separate measured speedups from estimates/simulations; no universal claims from one seed or one machine. Never disable memory/security gates for benchmarks.

Commercial target: teams with recurring bounded AI tasks, meaningful existing API spend or data-residency needs, and access to owned hardware. Start with manually supported paid design-partner pilots; pricing on the deployed site is explicitly hypothetical (€100–300/month pilot, €29 Pro, €199 Team, custom Enterprise, free community engines). Validate willingness to pay, retention, quality and savings. No established traction, revenue, funding, certification or cost reduction is implied by these hypotheses. Public materials should explain what works now, what is experimental and why customers benefit; avoid generic “all AI” claims.

## 16. Agent operating instructions

Use this document at the start of cross-repository tasks. Repo-local `CLAUDE.md`, `AGENTS.md`, threat models, review gates, pinned protocols and explicit owner instructions govern local implementation; identify conflicts instead of silently overriding them.

1. **Orient:** identify repo, exact branch and commit, local working-tree changes, existing architecture, relevant interfaces, tests and open issues. Read repo-local instructions. Confirm whether the request is a proposed design, implementation, experiment or verified release.
2. **Scope:** state the smallest useful vertical slice, affected contracts, owners, acceptance criteria, risk and non-goals. Do not rewrite functioning code solely for language consistency. Reuse mature libraries and existing interfaces before new infrastructure.
3. **Coordinate:** maintain independent versioned engines. Propose shared contract changes and compatibility fixtures before modifying multiple repos. Preserve compatibility or document migrations; never make dependent agents invent the interface separately.
4. **Protect:** operate with minimum authority. No secret disclosure, unapproved data transfer, destructive Git operations, license/visibility changes, paid resources, outreach, external deployment or production promotion without authorization. Keep approved security boundaries and human review gates intact. No agent-generated human signoff. No new long-lived credentials merely to automate a demo.
5. **Execute:** prefer testable incremental commits and feature flags for experimental work. Run unit/integration/regression tests and platform checks actually available. Fix confirmed defects; distinguish known failures from new regressions. If execution is blocked, report the exact blocker rather than mark the task complete.
6. **Evaluate:** independent acceptance criteria, exact artifact versions, honest metrics and failure states. For model research, retain raw results, seed/split provenance, controls and reproducible commands. For hardware/security, record actual environment and what was not tested. No fabricated results.
7. **Handoff:** summarize code/docs changed, tests run and outcomes, remaining defects, gate status, interfaces affected, recommended next step, and exact commit/artifact references. Keep status synchronized across docs, UI maturity registry and public claims, while preserving historical records.

### Recommended initial instruction to any coding agent

> Read `context2.md` as the portfolio-wide product and engineering context. Audit the current repository and relevant integration partners before making changes. Identify what exists, what is only proposed, what is experimentally validated, and which actions are review-gated. Preserve local constraints, choose the smallest measurable next milestone, and implement or report it with reproducible tests and explicit limitations. Do not treat this context file as authorization to spend, publish, deploy, alter review records, or access data beyond the current task.

## 17. Noetform brand, product vocabulary and migration

### Owner-approved brand decision

| Element | Decision |
|---|---|
| Commercial/company name | **Noetform** (selected by owner; legal clearance pending) |
| Tagline | **Own your intelligence.** |
| Mission / editorial headline | **Intelligence should belong to you.** |
| Product description | Infrastructure for businesses to own, adapt and operate their AI. |
| Commercial application | Noetform Studio |
| Research identity | Noetform Research |
| Launch film | Intelligence, reclaimed. |
| Brand attributes | Independent, scientific, minimal, professional, attractive, confident |
| Logo | Preserve the actual four-part geometric SVG mark from the existing site; replace the wordmark only. |
| Visual direction | Preserve the existing website's tone, typography, paper/ink palette, technical diagrams and restrained motion. |

Noetform evokes noetic intelligence and giving it form. It is the chosen creative identity, not a legally registered or cleared mark. Prior preliminary naming discussion flagged potential similar NOET/Noetfield usage; do not assert availability or absence of trademark conflict. Owner should verify exact and confusingly similar names, relevant goods/services (initially software/technology classes 9 and 42), jurisdictions including EU/US, company registers and domains with appropriate professional assistance. Do not purchase domains, file registrations or make irreversible brand migrations without separate authorization.

### Customer-facing capabilities (not eight separate products)

| Name | Underlying engineering origin | Customer outcome | Public copy / maturity guard |
|---|---|---|---|
| **Studio** | IntelligenceOS | One intelligence workspace and control plane | Manage models, agents, workflows and evidence; expose actual capability state. |
| **Fabric** | ComputeMesh | Owned compute infrastructure | Make more of what you own. Schedule eligible jobs and model workloads; no automatic pooling claim. |
| **Forma** | NeuralSurgeon | Model adaptation and diagnostics | Adapt intelligence to your world. Show demonstrated training surgery; steering/weight editing efficiency remains research. |
| **Evidence** | CodeProof + Studio evaluation | Quality and release evidence | A pass has to be earned. Task-specific thresholds, uncertainty, pass/fail/inconclusive; not mathematical proof. |
| **Trust** | AegisQ | Privacy and cryptographic governance | Control data and cryptographic risks; distinguish current inventory and policy from pending mechanisms. |
| **Boundary** | Sandbox | Controlled execution | Constrain agent authority, credentials, network and tool access; state tested isolation limits. |
| **Vector** | Constellation | Hardware acceleration research | Explore efficient heterogeneous accelerator placement; Phase 0/AI-track research, no validated general speedup. |
| **Rehearsal** | Chronos | Infrastructure reliability research | Explore failures before deployment; simulations are not production proof or real failover. |

Use the prefix Noetform in formal headings (Noetform Fabric, etc.) and short names within Studio. The mapping is not a permanent technical dependency graph: Fabric may incorporate Vector techniques when validated, and Evidence may integrate Rehearsal. Do not rename repositories, packages, binary names, schemas, environment variables, API paths or historical research records merely to match the brand. Public-facing site, product copy and films should explain features/outcomes rather than recite the underlying repo names. Developer docs can retain engine attribution, license details and source links. Vector and Rehearsal belong under Research until validated and integrated; do not sell them as finished platform features.

### Visual identity and tone

Owner specifically likes the current logo, tone and site design. Preserve the actual mark, not a speculative recreation from an image generator. Live homepage HTML inspected on 2026-12-14 contained a 20×20 SVG: solid rounded square in top-left, diagonal-hatched outlined square top-right, outlined square bottom-left, and two horizontal strokes bottom-right. Reuse the original SVG/source component, with unique pattern IDs when instanced, and preserve proportions, strokes and currentColor behavior. The wordmark becomes Noetform. Extract exact font files/allowed usage, typography metrics, color tokens and spacing from the actual source/CSS; do not invent official hex values from approximate concept mockups. Maintain the light paper/ink editorial aesthetic, optional dark mode where already supported, dotted technical grids, precise diagram geometry, clear typography, ample negative space and purposeful motion. Avoid generic gradients, excessive glow, AI robots, brain graphics, cyberpunk motifs, fake telemetry and ornamental HUDs. Maintain accessibility and reduced-motion behavior.

Copy: calm, concise and evidence-led. Keep “Your AI, on your hardware, with evidence” and “A pass has to be earned” where appropriate. Use “Own. Adapt. Verify.” as an optional short brand sequence. Explain uncertainty and refusal instead of concealing limitations. No false promises of savings, complete privacy, perfect isolation or general intelligence improvements. Prefer one product story over an engine-name catalog.

### Rebrand implementation checklist (proposed, not executed)

1. Inventory source brand strings, logo assets, metadata, open graph, favicon, docs, onboarding, screenshots and public links; identify actual app and site branches and parallel agent edits.
2. Centralize commercial wordmark, short feature names, labels and brand copy in shared configuration/tokens. Keep internal identifiers and compatibility contracts stable.
3. Update public site and Studio navigation/copy with maturity-aware capability language. Preserve layout, typography, motion, existing mark and theme; do not replace a working design system. Keep private engine disclosure honest and retain OSS attributions.
4. Check actual responsive pages, accessibility, search/share metadata, public demo and pilot CTA in a controlled preview. Preserve Vercel protection and app-level security; never include temporary protected-access links in public material.
5. Obtain approval for production deployment, domain registration and redirects. Keep existing deployment URLs in engineering context until verified migration. Update this document and agent instructions after release; do not claim a rebrand is deployed merely because this file was updated.

## 18. Noetform launch-film and creative production brief

### Goal and narrative

Produce a model-release-style technology announcement, inspired by the intellectual restraint of Anthropic announcements, the confident product demonstrations of OpenAI announcements, and premium industrial/software motion design. Do not clone their brand assets, copy scripts or imply affiliation. This is a capability-led announcement for a research-driven infrastructure company, not a conventional SaaS commercial. The product is the protagonist. Intended audience: founders, CTOs, AI engineers, investors and design partners. Primary CTA: verified early-access/design-partner pilot contact, not fictitious general availability.

**Title:** Intelligence, reclaimed. **Master length:** approximately 60–75 seconds (75-second proposed storyboard). **Emotional progression:** dependence → ownership → adaptation → evidence → control. Use the existing four-part logo as a visual motif, with exact geometric transitions resolving to the approved Noetform wordmark. Editorial paper/ink design first; supplement with restrained realistic hardware footage and scientific visualizations. No need to advertise the repositories by name or include every research track in the hero film.

| Time | Chapter | Visual and factual direction |
|---|---|---|
| 00–08s | Own your intelligence | Sparse typography, computational geometry; ask who owns the intelligence businesses depend on. |
| 08–19s | Compute without unnecessary dependence | Real workstations and network diagrams; Fabric's actual capability of scheduling owned machines, no unverified shared memory or multi-GPU gain. |
| 19–34s | Intelligence that adapts | Forma: real model anatomy and training intervention; distinguish measured experiments from steering/weight-editing research. |
| 34–47s | Evidence before deployment | Real Qwen test results and task-specific confidence thresholds; clear pass/fail/inconclusive labels, no conflation of metrics. |
| 47–58s | Control by design | Boundary and Trust: scoped permissions/data routes; show actual controls and explicitly marked proposed/review-gated research. |
| 58–68s | One unified experience | Capture genuine Studio workflow on synthetic/authorized data; label demo/mock/bridge status; never fabricate a working integration. |
| 68–75s | Introducing Noetform | Resolve exact mark and wordmark. “Own your intelligence.” Show verified CTA or approved early-access language. |

### Proposed voiceover (editable draft, timing to be locked in animatic)

> What if intelligence belonged to the people who use it?
>
> Not just access to a model. But the infrastructure to run it. The ability to understand it. The freedom to make it your own.
>
> We are building a different foundation for AI. One that starts with the hardware you already have. That adapts models to the way your business works. That measures capabilities before trusting them. And puts control in your hands.
>
> From computation to understanding. From experimentation to deployment. One platform, built around a simple idea.
>
> Intelligence should belong to you. Introducing Noetform. Own your intelligence.

Use a natural, calm voice or a silent kinetic-typography alternative. Original or appropriately licensed soundtrack: restrained ambient texture, subtle rhythmic pulse, deliberate reveal; no generic epic trailer voice or excessive whooshes. Establish timing before paid video generation. Captions and on-screen evidence labels must be legible at normal viewing speed.

### Production approach for Astra / Codex and Higgsfield

Use the user's coding agent (Astra 6.3 in Codex as requested, or the available selected model) as creative director, motion designer and production engineer. Use Higgsfield for selected cinematic shots, not for rendering exact product interfaces, chart labels or the logo. Discover available models, reference-media roles, duration and credit limits from the actual connected tools; do not assume particular model availability or entitlement. No paid generation without an approved estimate/budget. No media generation is authorized by this context document alone.

- **Remotion / React / TypeScript:** main deterministic edit timeline, typography, SVG logo animation, real data charts, compositing and transitions; brand tokens configurable.
- **Blender / Three.js:** controlled hardware, mathematical and abstract 3D geometry where useful; use actual brand assets and accurate technical visualizations.
- **Higgsfield:** concept frames and image-to-video cinematic b-roll, consistent lighting/materials, shot-level prompts with lens/composition/movement/duration; reference frames first, only spend on approved assets.
- **Playwright / authorized local browser:** record actual Studio interface; synthetic data, private access kept private, no exposed keys or private customer material.
- **FFmpeg:** encoding, audio mixing, caption exports, aspect-ratio versions, output verification.

Separate production workspace (proposed): `noetform-launch/` with `context2.md`, `AGENTS.md`, `CREATIVE_DIRECTION.md`, `SCRIPT.md`, `STORYBOARD.md`, `SHOTLIST.json`, `CLAIMS_REGISTER.md`, `assets/{brand,product-captures,higgsfield,blender,typography,audio}/`, `research/{references,benchmark-data}/`, `src/{compositions,scenes,transitions,components}/`, `previews/` and `exports/`. Keep private engineering data separate from media assets and public export manifests.

### Acceptance and deliverables

Preproduction: read context and fresh source/results; create three coherent visual directions, select strongest within owner brand decision; establish exact brand tokens and claims register; write shotlist, animatic and preliminary sound plan; estimate paid assets and seek approval. Render the whole low-resolution animatic before expensive clips. Use actual measured data for diagrams: the Qwen single-seed synthetic order-extraction campaign recovered 0% to 52.5% exact match (80 held-out test rows) with agent-assisted LR intervention; fixed intervention scored 76.25%, healthy 43.75%. State the exact context and avoid any generalized improvement or cost claim. The separate 8 Dec replay `json_fields` score is not exact match. Show steering and weight editing as research unless new independent results support stronger claims. No claims of universal VRAM pooling, completed cryptographic review, strong multi-tenant isolation or production consensus from a simulation. Recheck all current evidence before publication.

Deliver proposed 16:9 master (4K only where source quality permits), 1080p distribution cut, 30s social announcement, 15s teaser, native 9:16 layout, silent website autoplay cut, captioned version and subtitle file, poster/thumbnail, editable source, asset license/provenance manifest and rendering/claims QA report. Review the rendered film for continuity, legibility, pacing, exact logo, color, audio, generated artifacts and truthfulness. Do not publish, spend, contact or deploy without authorization. Suggested follow-up assets: Inside Forma (90s real neural surgery demo), Own your compute (45s Fabric), Introducing Studio (2–3min product walkthrough), founder mission (60s) and research shorts for Vector/Rehearsal when evidence warrants. Film is not yet produced.

## 19. Document maintenance

Keep a copy of `context2.md` at the IntelligenceOS root or in the parent workspace containing all repository checkouts. Retain the original `context.md` as v1.0 history; point agents to this version. Other repos may link to or receive a versioned copy; avoid uncontrolled duplication. Update it when repository ownership, actual interface versions, experimental results, security gates or commercial decisions change. Record the date, exact reviewed source/commit and known limitations. Maintain separate short repository-local instructions rather than expanding this document into a full API reference. In commercial writing use Noetform, and in source/integration work use actual repository and protocol identifiers. Read sections 17–18 for creative and product work. Parallel agents must coordinate changes to public claims, schemas, review gates and brand configuration.

Version 2.0 preserves the original context.md technical baseline and adds the subsequent Noetform naming decision, Chronos development-branch review, eight-engine integration map, brand migration and film production brief. This context was synthesized from the startup planning discussions, source/commit and report inspections, and deployed HTML inspections through 2026-12-14. It is not a fresh full audit of all eight heads, a verified benchmark run, a security certification or approval to build gated functionality. Proposed architecture, prioritization and product choices are recommendations to validate with the owner and customers.
