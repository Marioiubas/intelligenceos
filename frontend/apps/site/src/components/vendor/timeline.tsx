"use client";
/*
 * Timeline from Aceternity UI (https://ui.aceternity.com/components/timeline).
 * Adapted: no built-in heading, site tokens instead of the purple-blue
 * gradient, smaller sticky titles, and a static line for reduced motion.
 */
import { motion, useReducedMotion, useScroll, useTransform } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";

export type TimelineEntry = { title: string; content: ReactNode };

export function Timeline({ data }: { data: TimelineEntry[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(0);
  const reduce = useReducedMotion();

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setHeight(el.getBoundingClientRect().height));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const { scrollYProgress } = useScroll({ target: containerRef, offset: ["start 30%", "end 60%"] });
  const heightTransform = useTransform(scrollYProgress, [0, 1], [0, height]);
  const opacityTransform = useTransform(scrollYProgress, [0, 0.1], [0, 1]);

  return (
    <div ref={containerRef} className="w-full">
      <div ref={ref} className="relative pb-4">
        {data.map((item) => (
          <div key={item.title} className="flex justify-start pt-8 first:pt-0 md:gap-10 md:pt-16 md:first:pt-0">
            <div className="sticky top-28 z-10 flex max-w-xs flex-col items-center self-start md:w-full md:flex-row lg:max-w-sm">
              <div className="absolute left-3 flex size-10 items-center justify-center rounded-full bg-paper">
                <div className="size-4 rounded-full border border-line-strong bg-sunken" />
              </div>
              <h3 className="hidden text-2xl font-medium tracking-tight text-muted md:block md:pl-20 lg:text-3xl">{item.title}</h3>
            </div>
            <div className="relative w-full pr-2 pl-20 md:pl-4">
              <h3 className="mb-4 block text-xl font-medium text-muted md:hidden">{item.title}</h3>
              {item.content}
            </div>
          </div>
        ))}
        <div
          style={{ height }}
          className="absolute top-0 left-8 w-[2px] overflow-hidden bg-[linear-gradient(to_bottom,transparent_0%,var(--line-strong)_10%,var(--line-strong)_90%,transparent_100%)]"
        >
          <motion.div style={reduce ? { height } : { height: heightTransform, opacity: opacityTransform }} className="absolute inset-x-0 top-0 w-[2px] rounded-full bg-gradient-to-t from-ink to-transparent" />
        </div>
      </div>
    </div>
  );
}
