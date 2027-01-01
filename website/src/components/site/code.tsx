import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

const KEYWORDS = /\b(function|returns|require|ensure|let|return|as)\b/;

/** Byg source. Keywords are heavier, with no rainbow of colors. */
export function BygSource({ code }: { code: string }) {
  return (
    <code translate="no">
      {code.split(KEYWORDS).map((part, index) =>
        index % 2 === 1 ? (
          <span key={index} className="font-semibold text-foreground">
            {part}
          </span>
        ) : (
          part
        ),
      )}
    </code>
  );
}

/** A soft well inside a card. Long lines scroll here, never the page. */
export function CodeWell({
  children,
  action,
  label,
  className,
}: {
  children: ReactNode;
  action?: ReactNode;
  /** Names the scrollable region for keyboard and screen reader users. */
  label: string;
  className?: string;
}) {
  return (
    <div className={cn("flex min-w-0 items-start gap-2 rounded-xl bg-muted", className)}>
      <pre
        tabIndex={0}
        role="region"
        aria-label={label}
        className="min-w-0 flex-1 overflow-x-auto rounded-xl p-4 font-mono text-[13px] leading-6 text-muted-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring sm:p-5"
      >
        {children}
      </pre>
      {action ? <div className="p-2 sm:p-3">{action}</div> : null}
    </div>
  );
}

export function Prompt({ children }: { children: string }) {
  return (
    <span className="block text-foreground">
      <span aria-hidden className="text-muted-foreground select-none">
        ${" "}
      </span>
      {children}
    </span>
  );
}
