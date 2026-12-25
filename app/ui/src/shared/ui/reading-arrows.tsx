import { useDirection } from "@mantine/core";
import { IconArrowLeft, IconArrowRight, IconChevronDown, IconChevronLeft, IconChevronRight } from "@tabler/icons-react";

interface Props {
  readonly size: number;
}

/** The arrow of a part that opens in place: down while it is open, else the way its words are read. */
export const OpenArrow = ({ open, size }: Readonly<Props & { open: boolean }>) => {
  const { dir } = useDirection();
  const Closed = dir === "rtl" ? IconChevronLeft : IconChevronRight;
  const Chevron = open ? IconChevronDown : Closed;
  return <Chevron size={size} aria-hidden />;
};

/** An arrow to what comes before, against the way words are read. */
export const BackArrow = ({ size }: Props) => {
  const { dir } = useDirection();
  const Arrow = dir === "rtl" ? IconArrowRight : IconArrowLeft;
  return <Arrow size={size} aria-hidden />;
};

/** An arrow to what comes after, the way words are read. */
export const OnwardArrow = ({ size }: Props) => {
  const { dir } = useDirection();
  const Arrow = dir === "rtl" ? IconArrowLeft : IconArrowRight;
  return <Arrow size={size} aria-hidden />;
};
