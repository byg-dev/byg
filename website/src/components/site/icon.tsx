import type { IconDefinition } from "@fortawesome/fontawesome-svg-core";

import { cn } from "@/lib/utils";

/**
 * A Font Awesome icon as a plain SVG. Renders on the server with no icon
 * runtime or stylesheet, and is decorative: put the label on the control.
 */
export function Icon({ icon, className }: { icon: IconDefinition; className?: string }) {
  const [width, height, , , path] = icon.icon;
  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      className={cn("size-4 shrink-0", className)}
      fill="currentColor"
      aria-hidden
    >
      <path d={Array.isArray(path) ? path.join(" ") : path} />
    </svg>
  );
}
