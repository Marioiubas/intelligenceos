# Intelligence OS: vision

> **One place to answer: "what do we actually know is true about our code, our models and our compute, and where is the proof?"**

## Status of this document

This is a working vision written while starting the build. The ChatGPT conversation that first described Intelligence OS could not be read when this was written: the share link answered `503 Details could not be loaded` to three different fetchers. So this document is **inferred from the four sibling projects** (CodeProof, ComputeMesh, NeuralSurgeon, and AegisQ, which was not accessible either) and the way they are built. Sections marked **(inferred)** should be checked against the original conversation and corrected. Section 8 lists the open questions.

---

## 1. The portfolio, and what is missing

Each sibling project answers one question with evidence, not vibes:

| Project | Question it answers | Evidence it emits | Interface |
|---|---|---|---|
| **CodeProof** (Rust) | "Did the agent really implement and test what it claims?" | `.codeproof/report.json`: `pass` / `fail` / `inconclusive`, per-requirement evidence levels, SHA-256 proof hash, optional Ed25519 signature | CLI, exit codes 0/1/3, SARIF, MCP (9 tools) |
| **NeuralSurgeon** (Python) | "Why did my training run break, where and when did it start?" | run directory with `findings.json`: detector, severity, onset step, location, evidence, fixes | CLI (`check` exits non-zero), HTTP API, MCP (11 tools) |
| **ComputeMesh** (Rust) | "Did my batch of work run, on which machine, and what failed?" | job outcome: exit 0 all succeeded, exit 2 a task failed or the job was cancelled | CLI, TLS wire protocol, artifact store |
| **AegisQ** | Not accessible from this session. The name suggests security or post-quantum protection (a sibling private repo is called `quantumencrypt`). | Unknown | Unknown |

They share a strong house style:

- **Local-first, single binary or package, no services.** State is a file (SQLite, Parquet, JSON).
- **Honest scope.** Every README says what the tool does *not* prove. Missing evidence is `inconclusive`, never `pass`.
- **Machine-readable outcomes.** Exit codes, JSON artifacts, MCP servers for coding agents.
- **Claims backed by tests or benchmarks** (bug zoo, CodeProof bench, measured scheduler).

**What is missing is the layer above them.** Today an engineer or an agent has to run three tools, read three formats and keep in their head which result is current. Nobody can ask "is this project in a releasable state?" and get one answer with its evidence chain. And no tool remembers what was true yesterday.

## 2. What Intelligence OS is (inferred)

An **operating system for AI-built software**: the control plane that sits over the verification, diagnosis and compute tools and gives humans and agents one consistent view of the truth.

Like an OS it has a small kernel and drivers:

- **Kernel: the evidence ledger.** An append-only, hash-chained SQLite ledger. Every verdict from every tool becomes one normalized record (`source`, `subject`, `kind`, `status`, `title`, `detail`, `payload_sha256`). Records cannot be updated or deleted, and `intelos verify` detects any tampering with the chain.
- **Drivers: adapters.** Each sibling product has an adapter that reads its native artifact without changing it: CodeProof reports, NeuralSurgeon run directories, ComputeMesh job outcomes. A documented **evidence envelope** (JSON) lets anything else, including AegisQ, write to the ledger.
- **Scheduler of trust: posture and gates.** `intelos status` reduces the latest evidence for every subject to the same 3-state verdict CodeProof uses (`pass` / `fail` / `inconclusive`), including **staleness**: a CodeProof report for a commit that is no longer `HEAD` is inconclusive, and so is evidence older than a `max_age`. `intelos gate` turns a policy into an exit code for CI.
- **System calls for agents: one MCP server.** A coding agent asks Intelligence OS, not three tools: "what is the posture?", "what failed and since when?", "record this result". Read-only by default, the same as the siblings.

**Pitch:** *The flight recorder for everything your AI agents and training runs claim, and the gate that refuses to ship on claims without proof.*

## 3. Who it is for (inferred)

1. **Teams shipping code written largely by agents.** They need a release gate that combines "the code claims are verified" (CodeProof) with "the jobs actually ran" (ComputeMesh).
2. **ML teams.** They need "the training run is healthy" (NeuralSurgeon) attached to "the code that produced it is verified" (CodeProof), and an audit trail of both.
3. **The agents themselves.** One MCP endpoint that tells an agent what is true right now, so it stops re-running tools or hallucinating status.

## 4. Business model (inferred)

The sibling tools are open source (MIT / Apache-2.0), distributed as CLIs and MCP servers. That fits a classic **open-core funnel**:

| Layer | Model |
|---|---|
| CodeProof, NeuralSurgeon, ComputeMesh, the Intelligence OS CLI and local ledger | Free and open source. They act as the distribution wedge: each one solves a painful problem alone. |
| **Intelligence OS Team** (hosted or self-hosted) | Paid. A shared ledger across machines and CI, signed attestations per release, a dashboard, policy-as-code gates, retention and audit export, SSO. |
| **Intelligence OS Enterprise** | Paid. Compliance evidence packs (the ledger *is* an audit trail of what was verified and when), on-prem, post-quantum signing (where AegisQ could fit), support. |

What makes it defensible is the **ledger as system of record**: once a team's release history and agent claims live there, it is the source of truth for audits and incident reviews. The single tools are easy to copy; the history accumulated in one team's ledger is not.

## 5. Architecture

```
  CodeProof ──report.json──┐
  NeuralSurgeon ─run dir───┤      ┌──────────────── intelos ─────────────────┐
  ComputeMesh ──exit/job───┼─────►│ adapters ─► evidence ledger (SQLite,     │
  AegisQ / anything ─envelope─┘   │             append-only, hash-chained)   │
                                  │                 │                        │
                                  │      posture (latest per subject,        │
                                  │      staleness, 3-state verdict)         │
                                  │        │            │            │       │
                                  │   CLI status    gate (CI      MCP server │
                                  │   / report      exit 0/1/3)   (agents)   │
                                  └──────────────────────────────────────────┘
```

Design rules, inherited from the siblings:

1. **Never fake a pass.** No evidence, stale evidence or unparseable evidence is `inconclusive`.
2. **Adapters read artifacts; they do not reimplement tools.** Cryptographic verification of a CodeProof report is delegated to `codeproof check-proof`.
3. **Append-only and tamper-evident.** The ledger is the audit trail. Corrections are new records, not edits.
4. **Local-first.** One binary, one SQLite file under `.intelos/`. Team sync is a later, optional layer.
5. **Every claim in the README is backed by a test.**

## 6. Roadmap

| Phase | Scope | Exit criteria |
|---|---|---|
| **0: Kernel** (this build) | Ledger with hash chain, CodeProof, NeuralSurgeon and ComputeMesh adapters, the envelope, posture with staleness, `gate`, MCP server | End-to-end on real `codeproof` and `cmesh` binaries; `verify` detects tampering |
| **1: Orchestration** | `intelos run` workflows: "verify this repo on the mesh", "check this training script on a GPU worker", with results ingested automatically. A native ComputeMesh protocol client instead of wrapping the CLI. | One command verifies a PR on remote workers and gates it |
| **2: Attestation** | Ed25519 signing of ledger checkpoints, in-toto/DSSE export per release, AegisQ integration for post-quantum signatures | `intelos attest v1.2.0` produces a verifiable bundle |
| **3: Team** | Ledger sync (push/pull of hash-chained segments), read-only web dashboard, policy-as-code | Two machines plus CI share one posture |
| **4: Intelligence** | Cross-tool correlation (a code change that NeuralSurgeon links to a new training failure), trend and regression alerts | Finds a real cross-tool regression |

## 7. Non-goals for phase 0

- No hosted service, no accounts.
- No reimplementation of sibling tool logic.
- No claims about AegisQ until its repository is available.

## 8. Open questions for the founder

1. **What did the original conversation define Intelligence OS as?** If it is a consumer or "personal AI OS" product rather than the control plane over the dev-tool portfolio, the kernel here (the ledger, MCP, adapters) may still be reusable, but the roadmap changes.
2. **What is AegisQ?** Where is its repository, and is it the post-quantum or security layer?
3. **Pricing and first customer:** solo developers using agents, ML teams, or regulated enterprises?
4. **Should the ledger be committed to the repository** (evidence travels with the code) or kept per machine?
5. **Licensing.** Is the Intelligence OS CLI open source like its siblings (the funnel in section 4), or is it the proprietary layer? The crate is `publish = false` with no license until this is decided.
