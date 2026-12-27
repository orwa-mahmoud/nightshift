import { Anchor, Button, Stack, Text, Title } from "@mantine/core";
import { IconInbox, type Icon } from "@tabler/icons-react";
import { Link } from "react-router";
import classes from "./empty-state.module.css";

export interface EmptyWords {
  readonly message: string;
  /** A short headline. A page's own empty state has one; a small list inside a window or a panel does not. */
  readonly title?: string;
  readonly icon?: Icon;
  /** The way on: something to do here, or a page to go to. */
  readonly action?: { readonly label: string } & ({ readonly onClick: () => void } | { readonly to: string });
  /** A second way on, to another page. */
  readonly link?: { readonly label: string; readonly to: string };
}

/** Nothing to show yet: what will be here and how to get it there. With a title it stands on its own surface, as a page's first impression. */
export const EmptyState = ({ title, message, icon: Picture = IconInbox, action, link }: Readonly<EmptyWords>) => {
  const page = title !== undefined;
  const button = { size: page ? "sm" : "xs", variant: page ? "filled" : "light", radius: "xl" } as const;
  return (
    <Stack align="center" gap={page ? "lg" : "sm"} className={page ? classes.page : classes.small}>
      <div className={classes.picture} aria-hidden>
        {page && <span className={classes.back} />}
        {page && <span className={classes.behind} />}
        <span className={classes.tile}>
          <Picture size={page ? 34 : 22} stroke={1.6} />
        </span>
      </div>
      <Stack align="center" gap={6}>
        {page && <Title order={3} ta="center" className={classes.title}>{title}</Title>}
        <Text size={page ? "md" : "sm"} c="dimmed" ta="center" className={classes.message}>{message}</Text>
      </Stack>
      {action !== undefined &&
        ("to" in action ? (
          <Button component={Link} to={action.to} {...button}>{action.label}</Button>
        ) : (
          <Button onClick={action.onClick} {...button}>{action.label}</Button>
        ))}
      {link !== undefined && <Anchor component={Link} to={link.to} size="sm">{link.label}</Anchor>}
    </Stack>
  );
};
