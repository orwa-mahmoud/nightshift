import type common from "../locales/en/common.json";
import type projects from "../locales/en/projects.json";
import type settings from "../locales/en/settings.json";

/** Keys are typed from the English files: a key that does not exist fails the typecheck. */
declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "common";
    resources: {
      common: typeof common;
      projects: typeof projects;
      settings: typeof settings;
    };
  }
}
