import type { IconDefinition } from "@fortawesome/fontawesome-svg-core";
import {
  faBookOpen,
  faCodeBranch,
  faFileLines,
  faListCheck,
  faMap,
  faRobot,
  faTerminal,
  faTextSize,
} from "@fortawesome/pro-regular-svg-icons";

export const menuIcons = {
  agents: faRobot,
  reads: faTextSize,
  edits: faCodeBranch,
  status: faListCheck,
  guide: faBookOpen,
  cli: faTerminal,
  roadmap: faMap,
  spec: faFileLines,
} satisfies Record<string, IconDefinition>;

export type MenuLink = { id: keyof typeof menuIcons; href: string; title: string; body: string };
export type MenuGroup = { id: "explore" | "resources"; label: string; links: MenuLink[] };
