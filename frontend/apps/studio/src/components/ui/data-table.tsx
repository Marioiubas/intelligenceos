"use client";
import { Stagger } from "@/components/motion/motion";
/**
 * DataTable on TanStack Table v9: sortable headers, keyboard-reachable rows,
 * optional row click. Columns are defined per page with `columnHelper<T>()`.
 */
import {
  createColumnHelper,
  createSortedRowModel,
  rowSortingFeature,
  sortFn_alphanumeric,
  sortFn_basic,
  sortFn_datetime,
  tableFeatures,
  useTable,
  type ColumnDef,
  type RowData,
} from "@tanstack/react-table";
import { ArrowDown, ArrowUp, ChevronsUpDown } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export const tableFeatureSet = tableFeatures({
  rowSortingFeature,
  sortedRowModel: createSortedRowModel(),
  sortFns: { alphanumeric: sortFn_alphanumeric, basic: sortFn_basic, datetime: sortFn_datetime },
});
type F = typeof tableFeatureSet;

export const columnHelper = <T extends RowData>() => createColumnHelper<F, T>();

export function DataTable<T extends RowData>({
  data,
  columns,
  onRowClick,
  rowLabel,
  empty,
  className,
  dense,
  getRowId,
  activeRowId,
}: {
  data: T[];
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  columns: ColumnDef<F, T, any>[];
  onRowClick?: (row: T) => void;
  rowLabel?: (row: T) => string;
  empty?: ReactNode;
  className?: string;
  dense?: boolean;
  getRowId?: (row: T) => string;
  activeRowId?: string;
}) {
  const table = useTable({ features: tableFeatureSet, columns, data, getRowId: getRowId ? (r: T) => getRowId(r) : undefined });

  return (
    <div className={cn("scrollbar-thin overflow-x-auto", className)}>
      <table className="w-full border-collapse text-sm">
        <thead>
          {table.getHeaderGroups().map((g) => (
            <tr key={g.id} className="border-b border-line">
              {g.headers.map((h) => {
                const sortable = h.column.getCanSort();
                const dir = h.column.getIsSorted();
                const align = (h.column.columnDef.meta as { align?: string } | undefined)?.align;
                return (
                  <th
                    key={h.id}
                    scope="col"
                    aria-sort={dir === "asc" ? "ascending" : dir === "desc" ? "descending" : undefined}
                    className={cn("h-8 px-3 text-left text-xs font-medium whitespace-nowrap text-muted first:pl-4 last:pr-4", align === "right" && "text-right")}
                  >
                    {h.isPlaceholder ? null : sortable ? (
                      <button className={cn("inline-flex items-center gap-1 hover:text-ink", align === "right" && "flex-row-reverse")} onClick={h.column.getToggleSortingHandler()}>
                        <table.FlexRender header={h} />
                        {dir === "asc" ? <ArrowUp size={12} /> : dir === "desc" ? <ArrowDown size={12} /> : <ChevronsUpDown size={12} className="opacity-40" />}
                      </button>
                    ) : (
                      <table.FlexRender header={h} />
                    )}
                  </th>
                );
              })}
            </tr>
          ))}
        </thead>
        {/* Rows play in on first view, and again when a sort reorders them. */}
        <Stagger as="tbody" kind="rise" step={35}>
          {table.getRowModel().rows.map((row) => (
            <tr
              key={row.id}
              tabIndex={onRowClick ? 0 : undefined}
              aria-label={onRowClick && rowLabel ? rowLabel(row.original) : undefined}
              onClick={onRowClick ? () => onRowClick(row.original) : undefined}
              onKeyDown={onRowClick ? (e) => e.key === "Enter" && onRowClick(row.original) : undefined}
              className={cn(
                "border-b border-line last:border-b-0",
                onRowClick && "cursor-pointer hover:bg-sunken/50 focus-visible:bg-sunken/60 focus-visible:outline-none",
                activeRowId === row.id && "bg-selection/50",
              )}
            >
              {row.getAllCells().map((cell) => {
                const align = (cell.column.columnDef.meta as { align?: string } | undefined)?.align;
                return (
                  <td key={cell.id} className={cn("px-3 align-middle first:pl-4 last:pr-4", dense ? "py-1.5" : "py-2.5", align === "right" && "text-right tabular-nums")}>
                    <table.FlexRender cell={cell} />
                  </td>
                );
              })}
            </tr>
          ))}
        </Stagger>
      </table>
      {data.length === 0 && <div className="px-4 py-8 text-sm text-muted">{empty ?? "Nothing to show."}</div>}
    </div>
  );
}
