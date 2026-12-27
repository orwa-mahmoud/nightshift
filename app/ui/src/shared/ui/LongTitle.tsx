import { Button, Stack, Text, type TextProps } from "@mantine/core";
import { InlineText } from "@shared/markdown/InlineText";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useCut } from "./use-cut";

/** How many lines a title shows before the rest waits behind a click. */
const TITLE_LINES = 2;

/** A long title's first lines, and the button that opens the rest, null while nothing is cut. They come apart, so a title can name a field without the button's words in the name. */
export const useLongTitle = (text: string, fw: TextProps["fw"] = 500): { readonly title: ReactNode; readonly toggle: ReactNode } => {
  const { t } = useTranslation();
  const [watch, isCut] = useCut();
  const [whole, setWhole] = useState(false);
  return {
    title: (
      <Text ref={watch} component="div" size="sm" fw={fw} dir="auto" style={{ overflowWrap: "anywhere" }} {...(whole ? {} : { lineClamp: TITLE_LINES })}>
        <InlineText text={text} />
      </Text>
    ),
    toggle: isCut || whole ? (
      <Button variant="subtle" size="compact-xs" style={{ alignSelf: "flex-start" }} aria-expanded={whole} onClick={() => { setWhole(!whole); }}>
        {t(whole ? "longText.less" : "longText.more")}
      </Button>
    ) : null,
  };
};

/** A record's title, which can be as long as the record itself: its first lines, and the rest one click away. */
export const LongTitle = ({ text, fw }: Readonly<{ text: string; fw?: TextProps["fw"] }>) => {
  const { title, toggle } = useLongTitle(text, fw);
  return (
    <Stack gap={2} miw={0}>
      {title}
      {toggle}
    </Stack>
  );
};
