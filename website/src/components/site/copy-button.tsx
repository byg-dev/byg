"use client";

import { faCheck, faCopy } from "@fortawesome/pro-regular-svg-icons";
import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { Icon } from "./icon";
import { WithTooltip } from "./with-tooltip";

export function CopyButton({
  text,
  event,
  copyLabel,
  copiedLabel,
}: {
  text: string;
  /** Analytics event name, sent only with consent. */
  event: string;
  copyLabel: string;
  copiedLabel: string;
}) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => () => clearTimeout(timer.current), []);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      return;
    }
    setCopied(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(false), 2000);
  }

  return (
    <>
      <WithTooltip label={copied ? copiedLabel : copyLabel}>
        <Button
          variant="outline"
          size="icon"
          onClick={copy}
          aria-label={copyLabel}
          data-event={event}
          className="active:scale-95"
        >
          <Icon icon={copied ? faCheck : faCopy} className={copied ? "text-brand-text" : undefined} />
        </Button>
      </WithTooltip>
      <span className="sr-only" aria-live="polite">
        {copied ? copiedLabel : ""}
      </span>
    </>
  );
}
