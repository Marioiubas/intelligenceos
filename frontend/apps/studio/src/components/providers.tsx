"use client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ThemeProvider } from "next-themes";
import { useState, type ReactNode } from "react";
import { DataSourceProvider } from "@/lib/data-source";
import { EvidenceProvider } from "./evidence/evidence-inspector";

export function Providers({ children }: { children: ReactNode }) {
  const [client] = useState(() => new QueryClient({ defaultOptions: { queries: { retry: 1, refetchOnWindowFocus: false } } }));
  return (
    <ThemeProvider attribute="data-theme" defaultTheme="system" enableSystem disableTransitionOnChange>
      <QueryClientProvider client={client}>
        <DataSourceProvider>
          <EvidenceProvider>{children}</EvidenceProvider>
        </DataSourceProvider>
      </QueryClientProvider>
    </ThemeProvider>
  );
}
