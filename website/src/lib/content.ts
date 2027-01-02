// The order of items on the page. The text is in messages/*.json.
export const STAGES = ["today", "early", "planned"] as const;
export type Stage = (typeof STAGES)[number];

/** What works, checked against the repository's README and roadmap. */
export const STATUS_ITEMS = [
  { id: "native", stage: "today" },
  { id: "types", stage: "today" },
  { id: "contracts", stage: "today" },
  { id: "json", stage: "today" },
  { id: "affected", stage: "today" },
  { id: "self", stage: "early" },
  { id: "apis", stage: "early" },
  { id: "postgres", stage: "early" },
  { id: "reserve", stage: "planned" },
  { id: "packages", stage: "planned" },
  { id: "deploy", stage: "planned" },
] as const satisfies readonly { id: string; stage: Stage }[];

export const FAQ_ITEMS = ["name", "agents", "production", "open"] as const;

/** The proposed reservation syntax from the repository's README. It doesn't run yet. */
export const RESERVATION = [
  { keyword: "reserve", rest: "Ticket" },
  { keyword: "exclusively", rest: "" },
  { keyword: "for", rest: "Buyer" },
  { keyword: "expires after", rest: "10 minutes" },
  { keyword: "otherwise", rest: "NotAvailable" },
] as const;

export const RESERVATION_SOURCE = RESERVATION.map(
  ({ keyword, rest }, index) => `${index === 0 ? "" : "    "}${keyword}${rest ? ` ${rest}` : ""}`,
).join("\n");

export const VISION_ITEMS = ["read", "platform", "honest"] as const;

export const LANGUAGES = ["Byg", "Rust", "Go", "TypeScript", "Python"] as const;
type Answer = "yes" | "partly" | "no";

/**
 * Each language with its official tools only, in the order of LANGUAGES.
 * Checked 2027-01-02 with Rust 1.101, Go 1.27, TypeScript 7.1 and Python 3.15:
 * - memory: https://go.dev/doc/faq#garbage_collection, https://docs.python.org/3/library/gc.html
 * - contracts: still unstable in Rust (rust-lang/rust#128044), PEP 316 is deferred
 * - cases: https://doc.rust-lang.org/book/ch06-02-match.html, https://go.dev/ref/spec#Switch_statements,
 *   https://www.typescriptlang.org/docs/handbook/2/narrowing.html#exhaustiveness-checking
 * - json: https://doc.rust-lang.org/rustc/json.html; `go build -json` wraps plain error text
 * - affected: Go caches results per package and doesn't name the affected tests
 */
export const COMPARE_ITEMS = [
  { id: "native", answers: ["yes", "yes", "yes", "no", "no"] },
  { id: "memory", answers: ["yes", "yes", "no", "no", "no"] },
  { id: "contracts", answers: ["yes", "no", "no", "no", "no"] },
  { id: "cases", answers: ["yes", "yes", "no", "partly", "no"] },
  { id: "json", answers: ["yes", "yes", "partly", "no", "no"] },
  { id: "affected", answers: ["yes", "no", "no", "no", "no"] },
  { id: "production", answers: ["no", "yes", "yes", "yes", "yes"] },
] as const satisfies readonly { id: string; answers: readonly [Answer, Answer, Answer, Answer, Answer] }[];
