import { PERMISSION_WORDS, PROFILE_BRAINSTORM, PROFILE_CHECKS, PROFILE_EVIDENCE, PROFILE_KEPT, PROFILE_PERMISSIONS, PROFILE_PICKS, PROFILE_REVIEW, PROFILE_SKILLS } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** The catalogs, fact names and fact values the page has words for. One the plugin adds later shows by its own name. */
export const CATALOG_NAMES = ["shifts", "evidence", "gates", "edge-cases", "receipts", "plan-items", "plan-contracts", "morning-reports", "profiles", "priorities", "tags"] as const;
export type CatalogName = (typeof CATALOG_NAMES)[number];
export const isCatalogName = (value: string): value is CatalogName => (CATALOG_NAMES as readonly string[]).includes(value);

const FACT_NAMES = [
  "ending",
  "match",
  "files",
  "min",
  "type",
  "color",
  ...PROFILE_PICKS.map((pick) => pick.fact),
  PROFILE_SKILLS,
  PROFILE_BRAINSTORM,
  PROFILE_EVIDENCE,
  PROFILE_REVIEW,
  PROFILE_CHECKS,
  ...PROFILE_KEPT,
  ...PROFILE_PERMISSIONS,
] as const;
export type FactName = (typeof FACT_NAMES)[number];
const isFactName = (value: string): value is FactName => (FACT_NAMES as readonly string[]).includes(value);

/** The fact that gives a label its colour. */
export const COLOUR_FACT = "color";

/** The facts of an evidence entry's check, which stand together: the files to look for, how many at least, and their kind. */
export const CHECK_FACTS = { files: "files", least: "min", kind: "type" } as const;
export const CHECK_FACT_NAMES: readonly string[] = Object.values(CHECK_FACTS);
export const isCheckFact = (name: string): boolean => CHECK_FACT_NAMES.includes(name);

/** What a profile can say of each permission. */
const PERMISSION_CHOICES = [PERMISSION_WORDS.allow, PERMISSION_WORDS.deny, PERMISSION_WORDS.project] as const;

/** The values a fact can take, for the facts that take one of a few. */
const FACT_CHOICES = {
  ending: ["finite", "open-ended"],
  match: ["stack", "plugin", "fallback"],
  type: ["image", "text", "json", "any"],
  sudo: PERMISSION_CHOICES,
  containers: PERMISSION_CHOICES,
  "global-packages": PERMISSION_CHOICES,
  daemons: PERMISSION_CHOICES,
  "external-services": PERMISSION_CHOICES,
} as const;
type FactChoice = (typeof FACT_CHOICES)[keyof typeof FACT_CHOICES][number];
export const isFactChoice = (value: string): value is FactChoice => Object.values(FACT_CHOICES).some((choices) => (choices as readonly string[]).includes(value));
export const choicesOf = (name: string): readonly FactChoice[] | null => (name in FACT_CHOICES ? FACT_CHOICES[name as keyof typeof FACT_CHOICES] : null);

/** A catalog's name in the person's language; one the plugin adds later shows by its own name. */
export const useCatalogTitle = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return (name: string): string => (isCatalogName(name) ? t(`names.${name}`) : name);
};

/** A fact's name and value in the person's words; one the page has no words for shows as written. */
export const useFactWords = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return {
    name: (name: string): string => (isFactName(name) ? t(`facts.${name}`) : name),
    value: (value: string): string => (isFactChoice(value) ? t(`factValues.${value}`) : value),
  };
};
