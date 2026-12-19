import { Modal, type ModalProps } from "@mantine/core";
import { DIALOG_LEVEL, useDialogEscape } from "../hooks/use-dialog-escape";

/** The app's dialog: Mantine's modal, where Escape closes only the dialog in front. */
export const Dialog = ({ opened, onClose, zIndex = DIALOG_LEVEL, ...modal }: Readonly<Omit<ModalProps, "zIndex" | "closeOnEscape"> & { zIndex?: number }>) => {
  const escape = useDialogEscape(opened, onClose, zIndex);
  return <Modal {...modal} {...escape} opened={opened} onClose={onClose} zIndex={zIndex} />;
};
