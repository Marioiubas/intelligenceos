/**
 * Demo adapter. Every value it returns is DEMONSTRATION DATA (source: "demo")
 * and every panel that renders it shows a "Demo data" stamp.
 */
import { latestAgentContracts } from "../agent-contracts";
import type { Engine } from "../capabilities";
import type { BackendInfo, LedgerQuery, MeshJobDetail, Sourced, StudioApi } from "../contract";
import { countedStatus, type GroupPosture, type Posture, type PostureEntry, type Verdict } from "../schemas";
import {
  AGENTS, AQ_POLICY, AQ_PROBES, AQ_REPORT, CP_REPORTS, DEPLOYMENTS, JOBS, KNOWLEDGE, LEDGER, MODELS,
  NS_ADAPTERS, NS_RUNS, POLICY, POLICY_TOML, STALE, USAGE, USAGE_DAILY, WORKERS, WORKFLOWS, jobTasks,
} from "./data";
import { demoChat, demoRoute } from "./router";
import { DEMO_NOW, sleep } from "./util";

const demo = async <T>(engine: Engine, data: T, latency = 120): Promise<Sourced<T>> => {
  await sleep(latency);
  return { data, source: "demo", engine, fetchedAt: new Date(DEMO_NOW).toISOString(), note: "Demonstration data" };
};

const RANK: Record<Verdict, number> = { fail: 3, inconclusive: 2, pass: 1, info: 0 };

export function computePosture(): Posture {
  const latest = new Map<string, PostureEntry>();
  for (const r of LEDGER) {
    if (["policy_approval", "deployment", "inference"].includes(r.kind)) continue;
    const stale = STALE[r.seq] ?? null;
    latest.set(`${r.source}|${r.subject}|${r.kind}`, {
      seq: r.seq, source: r.source, subject: r.subject, kind: r.kind, status: r.status,
      effective: stale ? "inconclusive" : r.status,
      // No contract errors in the demo ledger: counted is effective.
      counted_status: stale ? "inconclusive" : r.status, stale, recorded_at: r.recorded_at, title: r.title,
      // The demo ledger has no simulation evidence: every entry is operational.
      group: "operational",
    });
  }
  const entries = [...latest.values()].sort((a, b) => RANK[countedStatus(b)] - RANK[countedStatus(a)] || b.seq - a.seq);
  const group = (g: PostureEntry["group"]): GroupPosture => {
    const es = entries.filter((e) => e.group === g);
    const n = (v: Verdict) => es.filter((e) => countedStatus(e) === v).length;
    const worst = es.reduce<Verdict>((v, e) => (RANK[countedStatus(e)] > RANK[v] ? countedStatus(e) : v), "pass");
    return { verdict: es.length ? worst : "inconclusive", subjects: es.length, pass: n("pass"), fail: n("fail"), inconclusive: n("inconclusive"), contract_errors: 0 };
  };
  const groups = { operational: group("operational"), simulation: group("simulation") };
  return { verdict: groups.operational.verdict, verdict_scope: "operational", groups, generated_at: new Date(DEMO_NOW).toISOString(), entries };
}

export const mockApi: StudioApi = {
  posture: () => demo("intelos", computePosture()),
  ledger: (q?: LedgerQuery) =>
    demo(
      "intelos",
      [...LEDGER]
        .reverse()
        .filter((r) => (!q?.source || r.source === q.source) && (!q?.subject || r.subject === q.subject) && (!q?.kind || r.kind === q.kind) && (!q?.status || r.status === q.status))
        .slice(0, q?.limit ?? 500),
    ),
  record: async (seq) => {
    const r = LEDGER.find((x) => x.seq === seq);
    if (!r) return { data: null, source: "unavailable", engine: "intelos", note: `No record #${seq}`, fetchedAt: new Date().toISOString() };
    return demo("intelos", r, 40);
  },
  verify: () => demo("intelos", { ok: true, records: LEDGER.length, head: LEDGER.at(-1)!.hash, error: null }, 300),
  models: () => demo("intelos", MODELS),
  deployments: () => demo("intelos", DEPLOYMENTS),
  usage: () => demo("intelos", USAGE),
  usageDaily: () => demo("intelos", USAGE_DAILY),
  policyFile: () => demo("intelos", POLICY_TOML),
  route: async (req) => demo("intelos", demoRoute(req), 60),
  policy: () => demo("intelos", POLICY),
  chat: async (req) => {
    const r = demoChat(req);
    return demo("intelos", r, Math.min(r.latency_ms, 1400));
  },
  backend: () =>
    demo<BackendInfo>("intelos", {
      kind: "demo", apiHost: null, tokenConfigured: false, cliConfigured: false, writesEnabled: false,
      writesReason: "Demonstration data: nothing is deployed or rolled back. Switch to Live with the control API configured to change deployments.",
      version: null, workspace: null, records: null, healthError: null,
    }, 20),
  // Demo mode never pretends a write succeeded.
  deploy: async () => ({ outcome: "disabled", message: "Demonstration data: nothing was deployed. Deploying needs live mode and the control API (intelos api)." }),
  rollback: async () => ({ outcome: "disabled", message: "Demonstration data: nothing was rolled back. Rolling back needs live mode and the control API (intelos api)." }),

  meshStatus: () => demo("computemesh", { workers: WORKERS, jobs: JOBS, jobs_omitted: 0 }),
  meshJob: async (id) => {
    const job = JOBS.find((j) => j.id === id);
    if (!job) return { data: null, source: "unavailable", engine: "computemesh", note: `No job ${id}`, fetchedAt: new Date().toISOString() };
    const tasks = jobTasks(job);
    return demo<MeshJobDetail>("computemesh", { job, tasks, truncated: job.total > tasks.length });
  },

  nsRuns: () => demo("neuralsurgeon", NS_RUNS.map(({ id, name, steps, created, status, counts, parent }) => ({ id, name, steps, created, status, counts, parent }))),
  nsRun: async (id) => {
    const r = NS_RUNS.find((x) => x.id === id);
    if (!r) return { data: null, source: "unavailable", engine: "neuralsurgeon", note: `No run ${id}`, fetchedAt: new Date().toISOString() };
    return demo("neuralsurgeon", r);
  },
  nsAdapters: () => demo("neuralsurgeon", NS_ADAPTERS),

  cpReports: () => demo("codeproof", CP_REPORTS),

  aqReport: () => demo("aegisq", AQ_REPORT),
  aqProbes: () => demo("aegisq", AQ_PROBES),
  aqPolicy: () => demo("aegisq", AQ_POLICY),

  agentContracts: () => demo("intelos", latestAgentContracts(LEDGER, computePosture())),
  agents: () => demo("intelos", AGENTS),
  knowledge: () => demo("intelos", KNOWLEDGE),
  workflows: () => demo("intelos", WORKFLOWS),
};
