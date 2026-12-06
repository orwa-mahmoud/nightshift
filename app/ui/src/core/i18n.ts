import i18next from "i18next";
import { initReactI18next } from "react-i18next";
import enCommon from "../locales/en/common.json";
import enProjects from "../locales/en/projects.json";
import { NAMESPACES } from "./constants";

export const SOURCE_LANGUAGE = "en";

export const i18n = i18next.createInstance();

void i18n.use(initReactI18next).init({
  lng: SOURCE_LANGUAGE,
  fallbackLng: SOURCE_LANGUAGE,
  defaultNS: NAMESPACES.common,
  ns: [NAMESPACES.common, NAMESPACES.projects],
  resources: { [SOURCE_LANGUAGE]: { [NAMESPACES.common]: enCommon, [NAMESPACES.projects]: enProjects } },
  interpolation: { escapeValue: false },
});
