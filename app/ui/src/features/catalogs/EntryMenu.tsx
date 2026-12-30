import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { REMOVES } from "@core/theme";
import { ActionIcon, Menu } from "@mantine/core";
import { hidingKey, hidingStep } from "@shared/catalogs/hiding";
import { type CatalogPlace, scopeOf, scopesFor } from "@shared/catalogs/scopes";
import { IconCopy, IconDots, IconEye, IconEyeOff, IconFolderSymlink, IconTrash } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { type Ask, givesBack } from "./change";

const ICON = 14;

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entry: CatalogEntry;
  /** Its file cannot be read as an entry, so there is nothing to copy or hide. */
  readonly broken: boolean;
  readonly busy: boolean;
  readonly onAsk: (ask: Ask) => void;
  /** Hides it for a scope, or shows it there again. */
  readonly onHide: (scope: CatalogScope) => void;
}

/** What else can be done with an entry: copy it, hide it, and, for one the team or the person holds, move or delete it. */
export const EntryMenu = ({ place, catalog, entry, broken, busy, onAsk, onHide }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const own = scopeOf(entry.source);
  return (
    <Menu position="bottom-end" withinPortal>
      <Menu.Target>
        <ActionIcon variant="default" size={36} aria-label={t("entry.more", { title: entry.title })} loading={busy}>
          <IconDots size={16} />
        </ActionIcon>
      </Menu.Target>
      <Menu.Dropdown>
        {!broken && (
          <Menu.Item leftSection={<IconCopy size={ICON} />} onClick={() => { onAsk({ kind: "copy", entry }); }}>
            {t("entry.copy")}
          </Menu.Item>
        )}
        {own !== null && (
          <Menu.Item leftSection={<IconFolderSymlink size={ICON} />} onClick={() => { onAsk({ kind: "moveEntry", entry, scope: own }); }}>
            {t("entry.move")}
          </Menu.Item>
        )}
        {!broken && scopesFor(place).map((scope) => {
          const hidden = entry.hiddenFor.includes(scope);
          const HideIcon = hidden ? IconEye : IconEyeOff;
          return (
            <Menu.Item key={scope} leftSection={<HideIcon size={ICON} />} onClick={() => { onHide(scope); }} data-testid={`entry-hide-${scope}`}>
              {t(`entry.${hidingStep(hidden, hidingKey(catalog, entry.key, scope), entry.key)}`)}: {t(`scopes.${scope}`)}
            </Menu.Item>
          );
        })}
        {own !== null && (
          <Menu.Item color={REMOVES} leftSection={<IconTrash size={ICON} />} onClick={() => { onAsk({ kind: "deleteEntry", entry }); }}>
            {t(givesBack({ kind: "deleteEntry", entry }) ? "entry.giveBack" : "entry.delete")}
          </Menu.Item>
        )}
      </Menu.Dropdown>
    </Menu>
  );
};
