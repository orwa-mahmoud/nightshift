import { COUNCIL_CONTEXTS, type CouncilContext } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { oneOf } from "./requests";

/** The line that leaves the choice to the council; a context is never called this. */
const AS_COUNCIL = "council";

/** What one participant reads of the others' answers before its own turn: as the council's setting says, or its own choice. */
export const ContextField = ({ value, council, onChange, style, "aria-label": ariaLabel }: Readonly<{
  /** Its own choice; null follows the council. */
  value: CouncilContext | null;
  /** What the council's setting says; undefined while it is not known. */
  council: CouncilContext | undefined;
  onChange: (context: CouncilContext | null) => void;
  style?: CSSProperties;
  "aria-label": string;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const contexts = Object.values(COUNCIL_CONTEXTS);
  return (
    <Select
      label={t("council.seat.context")}
      description={t("council.seat.contextHint")}
      aria-label={ariaLabel}
      data={[
        { value: AS_COUNCIL, label: council === undefined ? t("council.seat.asCouncil") : t("council.seat.asCouncilNow", { what: t(`council.settings.contexts.${council}`) }) },
        ...contexts.map((context) => ({ value: context, label: t(`council.settings.contexts.${context}`) })),
      ]}
      value={value ?? AS_COUNCIL}
      onChange={(next) => { onChange(oneOf(contexts, next)); }}
      allowDeselect={false}
      {...(style === undefined ? {} : { style })}
    />
  );
};
