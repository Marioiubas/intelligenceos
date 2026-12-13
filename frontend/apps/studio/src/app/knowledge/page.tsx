"use client";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SourceStamp } from "@/components/ui/status";
import { num, relFor, short } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { KnowledgeSource } from "@/lib/services/schemas";

const h = columnHelper<KnowledgeSource>();
const columns = (demo: boolean) => [
  h.accessor("name", { header: "Source", cell: (c) => <div><span className="font-medium text-ink">{c.getValue()}</span><div className="text-xs text-muted">{c.row.original.kind}</div></div> }),
  h.accessor("data_class", { header: "Data class", cell: (c) => <span className="text-sm text-ink-2">{c.getValue()}</span> }),
  h.accessor("items", { header: "Items", meta: { align: "right" }, cell: (c) => num(c.getValue()) }),
  h.accessor("digest", { header: "Snapshot digest", cell: (c) => <Mono className="text-xs text-muted">{short(c.getValue(), 12)}</Mono> }),
  h.accessor("synced_at", { header: "Synced", cell: (c) => <span className="text-xs text-muted">{relFor(c.getValue(), demo)}</span> }),
  h.accessor((k) => k.used_by.join(", "), { id: "used", header: "Used by", cell: (c) => <span className="text-xs text-muted">{c.getValue() || "Nothing yet"}</span> }),
];

export default function Knowledge() {
  const q = useStudio("knowledge");
  return (
    <>
      <PageHeader
        engine="intelos"
        title="Knowledge"
        description="Documents, tickets and databases that agents may read. Each source has a data class, so a restricted source can only reach models on your own hardware, and a digest, so an answer can be traced to the exact snapshot it came from."
        capabilities={["knowledge"]}
      >
        <Caveat className="mt-4">Design only. No retrieval component exists in any of the engines yet. The sources listed are demonstration data.</Caveat>
      </PageHeader>
      <Panel flush title="Sources" actions={<SourceStamp source={q.data?.source} note={q.data?.note} />}>
        <QueryView query={q} unavailableTitle="The Knowledge Engine is not built yet">
          {(rows, meta) => <DataTable data={rows} columns={columns(meta.source === "demo")} getRowId={(k) => k.id} />}
        </QueryView>
      </Panel>
    </>
  );
}
