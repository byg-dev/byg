import type { ComponentProps } from "react";

import { cn } from "@/lib/utils";

/** A white card on the zinc canvas. A border, never a shadow. */
export function Surface({ className, ...props }: ComponentProps<"section">) {
  return (
    <section
      data-slot="surface"
      className={cn("min-w-0 rounded-2xl border bg-card p-6 text-card-foreground sm:p-10", className)}
      {...props}
    />
  );
}

export function SurfaceHeading({
  id,
  title,
  body,
  className,
}: {
  id: string;
  title: string;
  body: string;
  className?: string;
}) {
  return (
    <div className={cn("max-w-xl", className)}>
      <h2 id={id} className="text-2xl font-semibold tracking-tight text-balance sm:text-3xl">
        {title}
      </h2>
      <p className="mt-3 text-base leading-relaxed text-pretty text-muted-foreground">{body}</p>
    </div>
  );
}
