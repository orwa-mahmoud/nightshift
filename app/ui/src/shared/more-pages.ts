import type { NavEntry } from "./nav";
import { IconMasksTheater, IconSignature, IconUserShield } from "@tabler/icons-react";

/** Where each of the pages a person seldom needs is; they are reached from Settings, not from the dock. */
export const MORE_PAGE_PATHS = { characters: "/characters", delegations: "/delegations", attestation: "/attestation" } as const;

/** The pages Settings leads to, in order. */
export const MORE_PAGES = [
  { id: "characters", path: MORE_PAGE_PATHS.characters, icon: IconMasksTheater, labelKey: "characters" },
  { id: "delegations", path: MORE_PAGE_PATHS.delegations, icon: IconUserShield, labelKey: "delegations" },
  { id: "attestation", path: MORE_PAGE_PATHS.attestation, icon: IconSignature, labelKey: "attestation" },
] as const satisfies readonly NavEntry[];
