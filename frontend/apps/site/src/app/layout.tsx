import type { Metadata } from "next";
import type { ReactNode } from "react";
import { Geist, Geist_Mono } from "next/font/google";
import { SiteFooter } from "@/components/site-footer";
import { SiteHeader } from "@/components/site-header";
import "./globals.css";

const grotesk = Geist({ variable: "--font-grotesk", subsets: ["latin"], display: "swap" });
const plexMono = Geist_Mono({ variable: "--font-plex-mono", subsets: ["latin"], display: "swap" });

export const metadata: Metadata = {
  title: { default: "Noetform: own your intelligence", template: "%s · Noetform" },
  description: "Noetform is infrastructure for businesses to own, adapt and operate their AI. Run open models on hardware you control, measure whether they are good enough for each task, and enforce where your data goes.",
};

// Follow the visitor's system theme before first paint, so dark mode does not flash.
// Opt into entrance motion before first paint; undo it if the motion code never starts.
const themeScript = `try{var d=document.documentElement;if(matchMedia('(prefers-color-scheme: dark)').matches)d.dataset.theme='dark';if(!matchMedia('(prefers-reduced-motion: reduce)').matches){d.classList.add('motion-ok');setTimeout(function(){if(!window.__motionReady)d.classList.remove('motion-ok')},3000)}}catch(e){}`;

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={`${grotesk.variable} ${plexMono.variable}`} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeScript }} />
      </head>
      <body className="flex min-h-dvh flex-col">
        <a href="#main" className="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-control focus:bg-ink focus:px-3 focus:py-2 focus:text-paper">
          Skip to content
        </a>
        <SiteHeader />
        <main id="main" className="flex-1">
          {children}
        </main>
        <SiteFooter />
      </body>
    </html>
  );
}
