import {
  Activity, Bot, BookOpen, Boxes, Code2, Coins, FileCheck2, FlaskConical, GitBranch, KeyRound, LayoutGrid, MessageSquareText, Network,
  ScrollText, Settings, ShieldHalf, SlidersHorizontal, Gauge,
  type LucideIcon,
} from "lucide-react";
import type { Maturity } from "@/lib/services/capabilities";

export interface NavItem {
  href: string;
  label: string;
  icon: LucideIcon;
  /** The weakest maturity of what the page shows, for the sidebar marker. */
  maturity: Maturity;
  keywords?: string;
}

export const NAV: { group: string; items: NavItem[] }[] = [
  {
    group: "Workspace",
    items: [{ href: "/", label: "Overview", icon: LayoutGrid, maturity: "live", keywords: "home posture status" }],
  },
  {
    group: "Intelligence",
    items: [
      { href: "/models", label: "Models", icon: Boxes, maturity: "live", keywords: "registry deploy register weights" },
      { href: "/playground", label: "Playground", icon: MessageSquareText, maturity: "live", keywords: "chat test route gateway" },
      { href: "/agents", label: "Agents", icon: Bot, maturity: "design-only", keywords: "agent builder tools" },
      { href: "/knowledge", label: "Knowledge", icon: BookOpen, maturity: "design-only", keywords: "retrieval documents rag" },
      { href: "/workflows", label: "Workflows", icon: GitBranch, maturity: "design-only", keywords: "automation flow" },
    ],
  },
  {
    group: "Engines",
    items: [
      { href: "/training", label: "Training", icon: Activity, maturity: "live", keywords: "neuralsurgeon fine-tune runs adapters lora" },
      { href: "/evaluations", label: "Evaluations", icon: FileCheck2, maturity: "live", keywords: "codeproof verification evidence tests" },
      { href: "/infrastructure", label: "Infrastructure", icon: Network, maturity: "bridge", keywords: "computemesh workers gpu nodes jobs" },
      { href: "/security", label: "Security", icon: ShieldHalf, maturity: "bridge", keywords: "aegisq cryptography inventory cbom post-quantum" },
    ],
  },
  {
    group: "Governance",
    items: [
      { href: "/ledger", label: "Evidence ledger", icon: ScrollText, maturity: "live", keywords: "audit log hash chain records" },
      { href: "/policy", label: "Policy", icon: SlidersHorizontal, maturity: "live", keywords: "routing data class approve" },
      { href: "/vault", label: "Vault", icon: KeyRound, maturity: "review-gated", keywords: "keys secrets kms" },
    ],
  },
  {
    group: "Organization",
    items: [
      { href: "/economics", label: "Economics", icon: Coins, maturity: "live", keywords: "usage cost spend owned share" },
      { href: "/developer", label: "Developer", icon: Code2, maturity: "design-only", keywords: "api keys sdk" },
      { href: "/settings", label: "Settings", icon: Settings, maturity: "design-only", keywords: "members sso organization" },
    ],
  },
];

export const SECONDARY: NavItem[] = [
  { href: "/capabilities", label: "Mock vs live report", icon: Gauge, maturity: "live", keywords: "capabilities maturity" },
  { href: "/design-system", label: "Design system", icon: FlaskConical, maturity: "live", keywords: "components tokens" },
];

export const ALL_NAV = [...NAV.flatMap((g) => g.items), ...SECONDARY];
