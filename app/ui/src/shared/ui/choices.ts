/** One line of a list a person picks from. */
export interface Choice {
  readonly value: string;
  readonly label: string;
}

/**
 * `offered` with every value already saved among them: one that is no longer offered stays picked,
 * under `nameOf` it, until the person picks another.
 */
export const withSaved = (offered: readonly Choice[], saved: readonly (string | null)[], nameOf: (value: string) => string = (value) => value): Choice[] => [
  ...offered,
  ...[...new Set(saved)].flatMap((value) => (value === null || value === "" || offered.some((choice) => choice.value === value) ? [] : [{ value, label: nameOf(value) }])),
];
