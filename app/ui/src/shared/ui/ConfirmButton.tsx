import { Button, type ButtonProps, type ModalProps, Stack, Text } from "@mantine/core";
import { Dialog } from "./Dialog";
import { DialogFooter } from "./DialogFooter";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

interface DialogProps {
  readonly opened: boolean;
  readonly title: string;
  /** What will happen, when there is more to say than that it cannot be undone. */
  readonly body?: ReactNode;
  /** What stays beside the buttons while a long body scrolls. */
  readonly foot?: ReactNode;
  /** The words on the button that does it. */
  readonly action: string;
  /** Whether it can be done yet; false while the body still asks for something. */
  readonly ready?: boolean;
  /** How wide it is, for a body that asks for more than a yes. */
  readonly size?: ModalProps["size"] | undefined;
  /** Closes the question; told when it was answered with a yes. */
  readonly onClose: (isYes?: true) => void;
  readonly onConfirm: () => void;
}

/** Asks once before something that cannot be taken back, or that stops work: the same question, in the same place, everywhere. */
export const ConfirmDialog = ({ opened, title, body, foot, action, ready = true, size, onClose, onConfirm }: Readonly<DialogProps>) => {
  const { t } = useTranslation();
  return (
    <Dialog opened={opened} onClose={() => { onClose(); }} title={title} {...(size === undefined ? {} : { size })}>
      <Stack gap="md" onClick={(event) => { event.stopPropagation(); }}>
        <Text component="div" size="sm">
          {body ?? t("confirm.irreversible")}
        </Text>
        <DialogFooter note={foot}>
          <Button variant="default" onClick={() => { onClose(); }}>
            {t("actions.cancel")}
          </Button>
          <Button
            color="red"
            disabled={!ready}
            onClick={() => {
              // A second press while the dialog fades out does it no second time.
              if (!opened) return;
              onClose(true);
              onConfirm();
            }}
          >
            {action}
          </Button>
        </DialogFooter>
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
