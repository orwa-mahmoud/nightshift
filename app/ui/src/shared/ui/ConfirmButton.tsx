import { Button, type ButtonProps, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "./Dialog";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

interface DialogProps {
  readonly opened: boolean;
  readonly title: string;
  /** What will happen, when there is more to say than that it cannot be undone. */
  readonly body?: ReactNode;
  /** The words on the button that does it. */
  readonly action: string;
  readonly onClose: () => void;
  readonly onConfirm: () => void;
}

/** Asks once before something that cannot be taken back, or that stops work: the same question, in the same place, everywhere. */
export const ConfirmDialog = ({ opened, title, body, action, onClose, onConfirm }: Readonly<DialogProps>) => {
  const { t } = useTranslation();
  return (
    <Dialog opened={opened} onClose={onClose} title={title}>
      <Stack gap="md" onClick={(event) => { event.stopPropagation(); }}>
        <Text component="div" size="sm">
          {body ?? t("confirm.irreversible")}
        </Text>
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={onClose}>
            {t("actions.cancel")}
          </Button>
          <Button
            color="red"
            onClick={() => {
              onClose();
              onConfirm();
            }}
          >
            {action}
          </Button>
        </Group>
      </Stack>
    </Dialog>
  );
};

/** A red button that asks before it acts. */
export const ConfirmButton = ({ label, title, body, onConfirm, ...button }: Readonly<Omit<ButtonProps, "children"> & { label: string; title?: string; body?: ReactNode; onConfirm: () => void; "aria-label"?: string }>) => {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Button
        color="red"
        {...button}
        onClick={(event) => {
          event.stopPropagation();
          setAsking(true);
        }}
      >
        {label}
      </Button>
      <ConfirmDialog opened={asking} title={title ?? t("confirm.title", { action: button["aria-label"] ?? label })} body={body} action={label} onClose={() => { setAsking(false); }} onConfirm={onConfirm} />
    </>
  );
};
