"use client";
import { EChart, baseOption } from "@/components/charts/echart";
import { PageHeader } from "@/components/shell/page-header";
import { CountUp, Stagger } from "@/components/motion/motion";
import { Empty, Figure, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, LocationGlyph, MaturityBadge, SourceStamp, Unavailable } from "@/components/ui/status";
import { num, pct, usd } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { UsageDay } from "@/lib/services/contract";
import type { Location } from "@/lib/services/schemas";

const LOC_LABEL: Record<Location, string> = { owned: "Your hardware", confidential: "Confidential provider", external: "External API" };

export default function Economics() {
  const usage = useStudio("usage");
  const daily = useStudio("usageDaily");
  const models = useStudio("models");

  return (
    <>
      <PageHeader
        engine="intelos"
        title="Economics"
        description="What the gateway served, where it ran and what it cost. Spend counts only providers that price their requests; your own hardware shows as zero marginal cost, not as free."
        capabilities={["usage", "usage-daily", "economics"]}
      />

      <QueryView query={usage}>
        {(u, meta) => {
          const routed = u.by_decision.routed ?? u.requests;
          const refused = u.by_decision.refused ?? 0;
          return (
            <>
              <Panel actions={<SourceStamp source={meta.source} note={meta.note} />} title="All time">
                <Stagger kind="rise" step={80} className="grid grid-cols-2 gap-6 md:grid-cols-4">
                  <Figure value={<CountUp value={u.requests} format={num} />} label="Requests" sub={`${num(routed)} routed, ${num(refused)} refused`} />
                  <Figure value={u.owned_share == null ? "—" : <CountUp value={u.owned_share} format={pct} delay={80} />} label="Served on your hardware" sub={`${num(u.by_location.owned ?? 0)} of ${num(routed)} routed`} />
                  <Figure value={<CountUp value={u.usd} format={usd} delay={160} />} label="Provider spend" sub={u.usd_unknown_requests ? `${num(u.usd_unknown_requests)} requests had no price` : "All priced requests counted"} />
                  <Figure value={<CountUp value={refused / Math.max(u.requests, 1)} format={pct} delay={240} />} label="Refused by policy" sub="Refused rather than sent where policy forbids" />
                </Stagger>
              </Panel>
              <div className="mt-5 grid gap-5 lg:grid-cols-2">
                <Panel title="By location">
                  <ul className="space-y-3">
                    {(Object.keys(LOC_LABEL) as Location[]).map((l) => {
                      const n = u.by_location[l] ?? 0;
                      return (
                        <li key={l}>
                          <div className="mb-1 flex items-center gap-2 text-sm">
                            <LocationGlyph location={l} />
                            <span className="text-ink-2">{LOC_LABEL[l]}</span>
                            <span className="ml-auto tabular-nums text-muted">{num(n)}</span>
                          </div>
                          <div className="h-1.5 rounded-full bg-sunken">
                            <div className="h-full rounded-full bg-ink-2" style={{ width: `${(n / Math.max(routed, 1)) * 100}%` }} />
                          </div>
                        </li>
                      );
                    })}
                  </ul>
                </Panel>
                <Panel title="By model" flush>
                  <table className="w-full text-sm">
                    <tbody>
                      {Object.entries(u.by_model)
                        .sort((a, b) => b[1] - a[1])
                        .map(([m, n]) => {
                          const loc = models.data?.data?.find((x) => x.name === m)?.location;
                          return (
                            <tr key={m} className="border-t border-line first:border-t-0">
                              <td className="px-4 py-2.5">
                                <span className="inline-flex items-center gap-2">
                                  {loc && <LocationGlyph location={loc} />}
                                  <span className="font-mono text-xs text-ink">{m}</span>
                                </span>
                              </td>
                              <td className="px-4 py-2.5 text-right tabular-nums text-muted">{num(n)}</td>
                              <td className="w-16 px-4 py-2.5 text-right text-xs text-faint">{pct(n / Math.max(routed, 1))}</td>
                            </tr>
                          );
                        })}
                    </tbody>
                  </table>
                </Panel>
              </div>
            </>
          );
        }}
      </QueryView>

      <Panel className="mt-5" title="Requests per day, by location" actions={<SourceStamp source={daily.data?.source} note={daily.data?.note} />}>
        <QueryView query={daily} unavailableTitle="No daily breakdown from this backend">
          {(rows, meta) => (rows.length === 0 ? <Empty title="No gateway traffic recorded yet">The control API reports one entry per UTC day that has gateway traffic; this workspace has none.</Empty> : <DailyChart rows={rows} live={meta.source === "live"} />)}
        </QueryView>
      </Panel>

      <div className="mt-5 grid gap-5 lg:grid-cols-2">
        <Panel title="Cost per correct answer" actions={<MaturityBadge maturity="design-only" />}>
          <Unavailable title="Not computed yet" note="Ranking models by cost per correct answer needs evaluation accuracy joined with provider prices and your hardware's running cost. The evaluation data exists; the cost model for owned hardware does not, so this panel stays empty rather than guessing." />
        </Panel>
        <Caveat>
          Owned hardware has real costs (power, depreciation, people) that the gateway cannot see. Treat &ldquo;served on your hardware&rdquo; as a share of traffic, not as money saved.
        </Caveat>
      </div>
    </>
  );
}

const ownedShare = (r: UsageDay) => r.owned / Math.max(r.routed, 1);

/**
 * Stacked requests per day. Demonstration rows split traffic three ways
 * (owned, confidential, external); the control API's by_day splits it into
 * owned and elsewhere only, so live mode shows exactly that and no more.
 */
function DailyChart({ rows, live }: { rows: UsageDay[]; live: boolean }) {
  const split = rows.every((r) => r.confidential != null && r.external != null);
  const first = rows[0];
  const last = rows[rows.length - 1];
  return (
    <>
      <EChart
        height={260}
        ariaLabel={`Requests per day over ${rows.length} ${rows.length === 1 ? "day" : "days"}, stacked by location${split ? "" : " (your hardware or elsewhere)"}, with refused requests on top. Share on your hardware went from ${pct(ownedShare(first))} to ${pct(ownedShare(last))}.`}
        build={(t) => ({
          ...baseOption(t),
          legend: { top: 0, right: 0, textStyle: { color: t.muted, fontSize: 11 }, itemWidth: 10, itemHeight: 10 },
          grid: { left: 8, right: 12, top: 32, bottom: 4, containLabel: true },
          xAxis: { ...(baseOption(t).xAxis as object), type: "category", data: rows.map((r) => r.day.slice(5)) },
          yAxis: { ...(baseOption(t).yAxis as object), type: "value" },
          series: [
            { name: "Your hardware", type: "bar", stack: "l", data: rows.map((r) => r.owned), itemStyle: { color: t.ink2 }, barWidth: "62%" },
            ...(split
              ? [
                  { name: "Confidential", type: "bar" as const, stack: "l", data: rows.map((r) => r.confidential ?? 0), itemStyle: { color: t.surface, borderColor: t.ink2, borderWidth: 1, decal: { symbol: "rect", dashArrayX: [1, 0], dashArrayY: [2, 3], rotation: -Math.PI / 4, color: t.ink2 } } },
                  { name: "External", type: "bar" as const, stack: "l", data: rows.map((r) => r.external ?? 0), itemStyle: { color: t.surface, borderColor: t.ink2, borderWidth: 1 } },
                ]
              : [{ name: "Elsewhere", type: "bar" as const, stack: "l", data: rows.map((r) => Math.max(r.routed - r.owned, 0)), itemStyle: { color: t.surface, borderColor: t.ink2, borderWidth: 1 } }]),
            ...(live ? [{ name: "Refused", type: "bar" as const, stack: "l", data: rows.map((r) => r.refused), itemStyle: { color: t.surface, borderColor: t.muted, borderWidth: 1, borderType: "dashed" as const } }] : []),
          ],
        })}
      />
      {live && !split && <p className="mt-2 text-xs text-muted">The control API splits each day into your hardware and elsewhere (confidential or external); it does not break &ldquo;elsewhere&rdquo; down further.</p>}
    </>
  );
}
