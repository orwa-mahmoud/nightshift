import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Modal, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The tour's stops, in order; each has a name and a few lines in the common words. */
const STOPS = ["projects", "project", "assistant", "health", "settings"] as const;

/**
 * A short walk through the app, offered on the first visit and never again on its own: closing it,
 * at any stop, records that it was seen. Settings opens it again. A core that does not send the
 * setting shows no tour, so an older core never repeats it on every visit.
 */
export const Tour = () => {
  const { t } = useTranslation(NAMESPACES.common);
  const seen = useSettings().data?.settings.tourSeen;
  const update = useUpdateSettings();
  const [at, setAt] = useState(0);
  const opened = seen === false;
  const stop = STOPS[at] ?? STOPS[0];
  const last = at === STOPS.length - 1;

  const close = (): void => {
    setAt(0);
    update.mutate({ tourSeen: true });
  };

  useAction(
    () => ({
      descriptor: {
        key: "tour.open",
        kind: ACTION_KINDS.write,
        description: "Open the short tour of the app again, from its first stop. The person closes it when they have seen enough.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        setAt(0);
        await update.mutateAsync({ tourSeen: false });
      },
    }),
    [],
  );

  return (
    <Modal opened={opened} onClose={close} title={t("tour.title")} size="md" closeButtonProps={{ "aria-label": t("tour.close") }}>
      <Stack gap="md" data-testid="tour" data-stop={stop}>
        <Text fw={600}>{t(`tour.stops.${stop}.name`)}</Text>
        <Text size="sm">{t(`tour.stops.${stop}.body`)}</Text>
        <Group justify="space-between" wrap="wrap">
          <Text size="xs" c="dimmed">
            {t("tour.step", { at: at + 1, of: STOPS.length })}
          </Text>
          <Group gap="xs">
            {!last && (
              <Button variant="subtle" onClick={close}>
                {t("tour.skip")}
              </Button>
            )}
            {at > 0 && (
              <Button variant="default" onClick={() => { setAt(at - 1); }}>
                {t("tour.back")}
              </Button>
            )}
            <Button onClick={() => { if (last) close(); else setAt(at + 1); }}>{last ? t("tour.done") : t("tour.next")}</Button>
          </Group>
        </Group>
      </Stack>
    </Modal>
  );
};
