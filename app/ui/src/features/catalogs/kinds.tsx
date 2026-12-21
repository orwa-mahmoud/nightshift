import { IconAlertTriangle, IconBooks, IconCamera, IconClipboardList, IconFileCertificate, IconFlag, IconListDetails, IconReceipt, IconShieldCheck, IconSunrise, IconTag, IconUserCog, type Icon } from "@tabler/icons-react";
import type { CatalogEntry } from "@contracts/catalogs";
import { type CatalogName, isCatalogName } from "./words";

/** The picture each catalog kind wears, in its rail, on its cards and on its entries. */
const KIND_ICONS: Readonly<Record<CatalogName, Icon>> = {
  shifts: IconClipboardList,
  evidence: IconCamera,
  gates: IconShieldCheck,
  "edge-cases": IconAlertTriangle,
  receipts: IconReceipt,
  "plan-items": IconListDetails,
  "plan-contracts": IconFileCertificate,
  "morning-reports": IconSunrise,
  profiles: IconUserCog,
  priorities: IconFlag,
  tags: IconTag,
};

/** The colour each kind wears, so a search across kinds tells them apart at a glance. */
const KIND_COLOURS: Readonly<Record<CatalogName, string>> = {
  shifts: "blue",
  evidence: "teal",
  gates: "grape",
  "edge-cases": "orange",
  receipts: "indigo",
  "plan-items": "green",
  "plan-contracts": "violet",
  "morning-reports": "yellow",
  profiles: "pink",
  priorities: "red",
  tags: "cyan",
};

/** A kind's picture; one the plugin adds later wears the catalogs' own. */
export const kindIcon = (name: string): Icon => (isCatalogName(name) ? KIND_ICONS[name] : IconBooks);

/** A kind's colour; one the plugin adds later wears gray. */
export const kindColour = (name: string): string => (isCatalogName(name) ? KIND_COLOURS[name] : "gray");

/** The fact that gives a label its colour. */
export const COLOUR_FACT = "color";

/** The colour an entry gives itself, as a label does; null for one that names none. */
export const ownColour = (entry: CatalogEntry): string | null => entry.facts.find((fact) => fact.name === COLOUR_FACT)?.value ?? null;

const HOURS = /Typical hours:\s*(\d[\d–\-. ]*\d)/i;

/** The typical hours an entry's "when to use" text names, such as 2–4; null when it names none. */
export const typicalHours = (when: string): string | null => HOURS.exec(when)?.[1]?.trim() ?? null;
