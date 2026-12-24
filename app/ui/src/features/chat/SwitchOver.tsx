import type { ChangeSessionRequest } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";

/** A switch held back because what it carries is more than its destination holds. */
export interface HeldSwitch {
  readonly update: ChangeSessionRequest;
  readonly carried: number;
  readonly window: number;
}

interface SwitchOverProps {
  readonly held: HeldSwitch | null;
  /** Compacts the conversation first; null where its agent has no way to. */
  readonly onCompact: (() => void) | null;
  readonly onCancel: () => void;
  readonly onGoOn: (update: ChangeSessionRequest) => void;
}

/** Asks what to do with a switch that carries more than its destination holds. */
export const SwitchOver = ({ held, onCompact, onCancel, onGoOn }: Readonly<SwitchOverProps>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  return (
    <Dialog opened={held !== null} onClose={onCancel} title={t("context.switch.overTitle")} centered data-testid="switch-over">
      {held !== null && (
        <Stack gap="md">
          <Text size="sm">{t("context.switch.over", { carried: format.number(held.carried), window: format.number(held.window) })}</Text>
          <Group justify="flex-end" gap="xs">
            <Button variant="default" onClick={onCancel}>
              {t("context.switch.cancel")}
            </Button>
            {onCompact !== null && (
              <Button variant="light" onClick={onCompact}>
                {t("context.switch.compactFirst")}
              </Button>
            )}
            <Button color="orange" onClick={() => { onGoOn(held.update); }}>
              {t("context.switch.anyway")}
            </Button>
          </Group>
        </Stack>
      )}
    </Dialog>
  );
};
