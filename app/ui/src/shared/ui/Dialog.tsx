import { Modal, type ModalProps } from "@mantine/core";
import { DIALOG_LEVEL, useDialogEscape } from "../hooks/use-dialog-escape";
import { useReturnFocus } from "../hooks/use-return-focus";

/** The app's dialog: Mantine's modal, where Escape closes only the dialog in front and the focus goes back to what opened it. */
export const Dialog = ({ opened, onClose, zIndex = DIALOG_LEVEL, ...modal }: Readonly<Omit<ModalProps, "zIndex" | "closeOnEscape" | "returnFocus"> & { zIndex?: number }>) => {
  const escape = useDialogEscape(opened, onClose, zIndex);
  useReturnFocus(opened);
  return <Modal {...modal} {...escape} returnFocus={false} opened={opened} onClose={onClose} zIndex={zIndex} />;
};
