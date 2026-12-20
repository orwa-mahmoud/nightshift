/** The kinds of check a receipt and a shift group their checks by, in the order they are shown. */
export const CHECK_CATEGORIES = {
  formatLint: "formatLint",
  types: "types",
  tests: "tests",
  build: "build",
  coverage: "coverage",
  deadCode: "deadCode",
  security: "security",
  other: "other",
} as const;

export type CheckCategory = (typeof CHECK_CATEGORIES)[keyof typeof CHECK_CATEGORIES];

/**
 * The words in a command that place it in a category, most specific first: `test:coverage` is
 * coverage before it is a test, and `tsc` is types before it is a build.
 */
const CATEGORY_WORDS: readonly (readonly [CheckCategory, RegExp])[] = [
  [CHECK_CATEGORIES.coverage, /\b(coverage|kcov|lcov|c8|nyc|tarpaulin|llvm-cov)\b/i],
  [CHECK_CATEGORIES.security, /\b(audit|trivy|semgrep|gitleaks|sarif|security|deny|snyk|bandit|osv-scanner)\b/i],
  [CHECK_CATEGORIES.deadCode, /\b(knip|ts-prune|vulture|dead[- ]?code|unused|depcheck|machete)\b/i],
  [CHECK_CATEGORIES.types, /\b(tsc|typecheck|type-check|types|mypy|pyright|flow)\b/i],
  [CHECK_CATEGORIES.formatLint, /\b(lint|eslint|prettier|fmt|format|clippy|shellcheck|ruff|stylelint|biome|rubocop|golangci-lint|diff --check)\b/i],
  [CHECK_CATEGORIES.tests, /\b(test|tests|vitest|jest|pytest|bats|playwright|cypress|rspec|e2e)\b/i],
  [CHECK_CATEGORIES.build, /\b(build|compile|bundle|pack|package|check)\b/i],
];

/** The category a check's command falls in; `other` for one no category's words name. */
export const categoryOf = (command: string): CheckCategory => CATEGORY_WORDS.find(([, words]) => words.test(command))?.[0] ?? CHECK_CATEGORIES.other;

/** Checks by category, in the categories' order, each category that has any. */
export const byCategory = <T>(checks: readonly T[], commandOf: (check: T) => string): readonly (readonly [CheckCategory, readonly T[]])[] =>
  Object.values(CHECK_CATEGORIES)
    .map((category) => [category, checks.filter((check) => categoryOf(commandOf(check)) === category)] as const)
    .filter(([, own]) => own.length > 0);
