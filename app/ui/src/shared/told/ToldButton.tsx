import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Tooltip, UnstyledButton } from "@mantine/core";
import slab from "@shared/ui/slab.module.css";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ToldOf } from "./api";
import { Brain } from "./Brain";
import { ToldDialog } from "./ToldDialog";
import classes from "./told-button.module.css";

/** How large the brain is on the raised button, and beside a conversation's other icons. */
const SIZES = { raised: 24, beside: 20 } as const;

/** Opens what fills an agent's context: an icon beside a conversation's other ones, else a raised button with its words. */
export const ToldButton = ({ of, compact = false }: Readonly<{ of: ToldOf; compact?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const [opened, setOpened] = useState(false);
  const open = () => { setOpened(true); };
  return (
    <>
      {compact ? (
        <Tooltip label={t("open")}>
          <ActionIcon variant="subtle" color="gray" aria-label={t("open")} onClick={open}>
            <Brain size={SIZES.beside} quiet />
          </ActionIcon>
        </Tooltip>
      ) : (
        <UnstyledButton className={classNames(slab.slab, classes.button)} onClick={open}>
          <Brain size={SIZES.raised} />
          <span className={classes.word}>{t("open")}</span>
        </UnstyledButton>
      )}
      <ToldDialog of={of} opened={opened} onClose={() => { setOpened(false); }} />
    </>
  );
};
