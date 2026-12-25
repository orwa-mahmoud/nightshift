import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { OWN_TOOL_NAMES, toolName } from "./tool-call";

const isOwnName = (name: string): name is keyof typeof OWN_TOOL_NAMES => Object.hasOwn(OWN_TOOL_NAMES, name);

/** Words a tool's name: as its agent calls it, or in the person's language where the agent gives it no name. */
export const useToolName = (): ((name: string) => string) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (name) => (isOwnName(name) ? t(`tools.own.${OWN_TOOL_NAMES[name]}`) : (toolName(name) ?? t("tools.unnamed")));
};
