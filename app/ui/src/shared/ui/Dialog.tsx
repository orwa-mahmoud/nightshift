import { Modal, type ModalProps } from "@mantine/core";
import { useLayoutEffect, useRef } from "react";
import { DIALOG_LEVEL, useDialogEscape } from "../hooks/use-dialog-escape";
import { useReturnFocus } from "../hooks/use-return-focus";

/** The app's dialog: Mantine's modal, where Escape closes only the dialog in front and the focus goes back to what opened it. While it fades out its title stays, though the page lets go of what it names as it closes. */
export const Dialog = ({ opened, onClose, title, zIndex = DIALOG_LEVEL, ...modal }: Readonly<Omit<ModalProps, "zIndex" | "closeOnEscape" | "returnFocus"> & { zIndex?: number }>) => {
  const escape = useDialogEscape(opened, onClose, zIndex);
  useReturnFocus(opened);
  const shown = useRef(title);
  useLayoutEffect(() => {
    if (opened) shown.current = title;
  }, [opened, title]);
  return <Modal {...modal} {...escape} returnFocus={false} title={opened ? title : shown.current} opened={opened} onClose={onClose} zIndex={zIndex} />;
};
