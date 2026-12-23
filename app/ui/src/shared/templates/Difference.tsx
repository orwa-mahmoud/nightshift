import type { ComparedLine } from "@contracts/templates";
import { LINE_SIDES } from "@contracts/templates";
import { Badge, Box, Group, Stack, VisuallyHidden } from "@mantine/core";
import { withKeys } from "@shared/ui/keys";
import { useTranslation } from "react-i18next";
import classes from "./difference.module.css";

/** The mark before a line, so the two sides differ by more than their colour. */
const MARKS = { [LINE_SIDES.both]: "", [LINE_SIDES.own]: "+", [LINE_SIDES.builtIn]: "−" } as const;

/** A person's copy set beside the built-in file, line by line: what both say, and what only one of them does. */
export const Difference = ({ lines }: Readonly<{ lines: readonly ComparedLine[] }>) => {
  const { t } = useTranslation();
  return (
    <Stack gap="xs" data-testid="template-difference">
      <Group gap="xs">
        <Badge size="sm" variant="light" color="teal" tt="none">
          {`${MARKS.own} ${t("difference.own")}`}
        </Badge>
        <Badge size="sm" variant="light" color="blue" tt="none">
          {`${MARKS[LINE_SIDES.builtIn]} ${t("difference.built-in")}`}
        </Badge>
      </Group>
      <Box className={classes.lines ?? ""} role="group" aria-label={t("difference.label")} tabIndex={0}>
        {withKeys(lines, (line) => `${line.side} ${line.text}`).map(({ key, item: { side, text } }) => (
          <div key={key} className={classes.line} data-side={side}>
            <span className={classes.mark} aria-hidden>
              {MARKS[side]}
            </span>
            {side !== LINE_SIDES.both && <VisuallyHidden>{t(`difference.${side}`)}:</VisuallyHidden>}
            <span className={classes.text} dir="auto">
              {text}
            </span>
          </div>
        ))}
      </Box>
    </Stack>
  );
};
