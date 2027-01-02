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
