import js from "@eslint/js";
import { defineConfig } from "eslint/config";
import boundaries from "eslint-plugin-boundaries";
import globals from "globals";
import tseslint from "typescript-eslint";

const layers = [
  { type: "contracts", pattern: "contracts" },
  { type: "server-domain", pattern: "server/domain" },
  { type: "server-application", pattern: "server/application" },
  { type: "server-infrastructure", pattern: "server/infrastructure" },
  { type: "server-entrypoints", pattern: "server/entrypoints" },
  { type: "server-bootstrap", pattern: "server/bootstrap" },
  { type: "ui-app", pattern: "ui/src/app" },
  { type: "ui-feature", pattern: "ui/src/features/*", capture: ["feature"] },
  { type: "ui-shared", pattern: "ui/src/shared" },
  { type: "ui-core", pattern: "ui/src/core" },
];

const projects = [
  "tsconfig.server.json",
  "tsconfig.test.json",
  "tsconfig.ui.json",
  "tsconfig.ui-test.json",
  "tsconfig.tools.json",
];

const allow = (from, to) => ({
  from: { element: { type: from } },
  allow: { to: { element: { types: to } } },
});

export default defineConfig(
  { ignores: ["dist/**", "node_modules/**", "fixtures/**"] },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...tseslint.configs.stylisticTypeChecked,
  {
    languageOptions: {
      parserOptions: { project: projects, tsconfigRootDir: import.meta.dirname },
    },
  },
  { files: ["**/*.js"], ...tseslint.configs.disableTypeChecked },
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      globals: { ...globals.node, ...globals.browser },
    },
    plugins: { boundaries },
    settings: {
      "boundaries/elements": layers,
      "import/resolver": {
        typescript: { project: projects },
      },
    },
    rules: {
      "boundaries/dependencies": [
        2,
        {
          default: "disallow",
          policies: [
            allow("contracts", ["contracts"]),
            allow("server-domain", ["server-domain", "contracts"]),
            allow("server-application", ["server-application", "server-domain", "contracts"]),
            allow("server-infrastructure", [
              "server-infrastructure",
              "server-application",
              "server-domain",
              "contracts",
            ]),
            allow("server-entrypoints", [
              "server-entrypoints",
              "server-application",
              "server-domain",
              "contracts",
            ]),
            allow("server-bootstrap", [
              "server-bootstrap",
              "server-entrypoints",
              "server-infrastructure",
              "server-application",
              "server-domain",
              "contracts",
            ]),
            allow("ui-app", ["ui-app", "ui-feature", "ui-shared", "ui-core", "contracts"]),
            {
              from: { element: { type: "ui-feature" } },
              allow: {
                to: {
                  element: { type: "ui-feature", captured: { feature: "{{ from.element.captured.feature }}" } },
                },
              },
            },
            allow("ui-feature", ["ui-shared", "ui-core", "contracts"]),
            allow("ui-shared", ["ui-shared", "ui-core", "contracts"]),
            allow("ui-core", ["ui-core", "contracts"]),
          ],
        },
      ],
      "@typescript-eslint/consistent-type-imports": "error",
    },
  },
);
