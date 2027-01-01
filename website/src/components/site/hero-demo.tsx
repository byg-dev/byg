import { faCircleCheck, faCircleXmark } from "@fortawesome/pro-solid-svg-icons";

import samples from "@/content/samples.json";
import { BygSource } from "./code";
import { Icon } from "./icon";
import { AnimatedMark } from "./logo";

const { error, hold, affected } = samples;
const diagnostic = JSON.parse(error.json)[0] as { id: string; line: number; column: number; message: string };

// The body of `hold`, without its signature and return, so it fits a phone.
const lines = hold
  .split("\n")
  .slice(1, -1)
  .map((line) => line.trim());
const broken = error.context.map((line) => line.trim()).find((line) => !lines.includes(line)) ?? "";
const fixedIndex = lines.findIndex((line) => line.split(" = ")[0] === broken.split(" = ")[0]);

/** Splits the changed line where the mistake and the fix differ. */
function sharedStart(a: string, b: string): number {
  let index = 0;
  while (index < a.length && a[index] === b[index]) index += 1;
  return index;
}
const split = sharedStart(broken, lines[fixedIndex] ?? "");

/**
 * A mistake, the compiler's answer, the fix and the passing tests. It plays once
 * and rests on the fixed code, which is also what reduced motion shows.
 */
export function HeroDemo({ label }: { label: string }) {
  return (
    <div className="flex min-w-0 flex-col justify-between gap-10 bg-brand p-4 sm:p-10 lg:min-h-[36rem]">
      <AnimatedMark className="hidden h-28 w-auto self-start text-white sm:block lg:h-36" />
      <figure aria-label={label} className="min-w-0 rounded-2xl bg-card text-card-foreground">
        <figcaption className="border-b px-4 py-3 font-mono text-xs text-muted-foreground sm:px-5" translate="no">
          tickets.byg
        </figcaption>
        <pre className="whitespace-pre-wrap px-4 py-4 font-mono text-xs leading-7 text-muted-foreground sm:px-5 sm:text-sm sm:leading-8">
          {lines.map((line, index) =>
            index === fixedIndex ? (
              <span key={line} className="block text-foreground">
                <BygSource code={line.slice(0, split)} />
                <span className="inline-grid *:[grid-area:1/1]">
                  <span aria-hidden className="animate-demo-wrong text-destructive opacity-0">
                    {broken.slice(split)}
                  </span>
                  <span className="animate-demo-right">{line.slice(split)}</span>
                </span>
              </span>
            ) : (
              <span key={line} className="block">
                <BygSource code={line} />
              </span>
            ),
          )}
        </pre>
        <div className="grid border-t px-4 py-3 font-mono text-xs leading-6 *:[grid-area:1/1] sm:px-5" translate="no">
          <p aria-hidden className="flex animate-demo-error gap-2.5 opacity-0">
            <Icon icon={faCircleXmark} className="mt-1 size-4 shrink-0 text-destructive" />
            <span>
              {diagnostic.id} at {diagnostic.line}:{diagnostic.column} {diagnostic.message}
            </span>
          </p>
          <ul>
            {affected.tests.map((test, index) => (
              <li
                key={test}
                className="flex animate-demo-pass items-center gap-2.5"
                style={{ animationDelay: `${4000 + index * 250}ms` }}
              >
                <Icon icon={faCircleCheck} className="size-4 shrink-0 text-brand-text" />
                {test}
              </li>
            ))}
          </ul>
        </div>
      </figure>
    </div>
  );
}
