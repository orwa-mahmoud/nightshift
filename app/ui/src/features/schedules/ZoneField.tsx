import { NAMESPACES } from "@core/constants";
import { type OptionsFilter, Select, Stack, Text } from "@mantine/core";
import { withSaved } from "@shared/ui/choices";
import { useClearButton } from "@shared/ui/use-clear-button";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import type { ChangeValues } from "./form-values";
import { isZone, ownZone, zoneName, ZONES } from "./zones";

/** Finds a zone by its city or its region, written with spaces or as the zone's own name is. */
const byPlace: OptionsFilter = ({ options, search, limit }) => {
  const words = zoneName(search.trim().toLowerCase());
  return options.filter((option) => "label" in option && option.label.toLowerCase().includes(words)).slice(0, limit);
};

/** The time zone a schedule's times are read in. Left empty it is the computer's own, which the field names. It lists hundreds of zones, so it is drawn again only when its own zone changes, not at every key typed in the form. */
export const ZoneField = memo(function ZoneField({ zone, onChange }: Readonly<{ zone: string; onChange: ChangeValues }>) {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { t: tCommon } = useTranslation();
  const clearButtonProps = useClearButton({ label: t("form.timezone") });
  return (
    <Stack gap={4}>
      <Select
        label={t("form.timezone")}
        description={t("form.timezoneOwn", { zone: zoneName(ownZone()) })}
        data={withSaved(ZONES, [zone], zoneName)}
        value={zone === "" ? null : zone}
        onChange={(value) => { onChange({ timezone: value ?? "" }); }}
        filter={byPlace}
        nothingFoundMessage={tCommon("states.noMatch")}
        searchable
        clearable
        clearButtonProps={clearButtonProps}
      />
      {zone !== "" && !isZone(zone) && (
        <Text size="xs" c="orange" role="status">
          {t("form.timezoneGone", { zone })}
        </Text>
      )}
    </Stack>
  );
});
