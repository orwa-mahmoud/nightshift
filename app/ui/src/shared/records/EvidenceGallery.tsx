import { NAMESPACES } from "@core/constants";
import { withPass } from "@shared/api/session";
import { GUIDE_TARGET_ATTRIBUTE } from "@shared/delegation/guidance";
import { IconPlayerPlayFilled } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./evidence-gallery.module.css";
import { EvidenceSide } from "./EvidenceSide";
import { EVIDENCE_VIEWS, type EvidenceEntry, filesOf, nameOf } from "./evidence-entries";
import { receiptImageUrl } from "./paths";

interface Props {
  readonly projectId: string;
  readonly shiftId: string;
  readonly entries: readonly EvidenceEntry[];
  readonly onOpen: (entry: EvidenceEntry) => void;
  /** What a link that names the file at this path points at, when one can. */
  readonly targetOf: (path: string) => string | undefined;
}

/** Evidence as previews with their names. A before and after share one, beside each other; each opens in the viewer. */
export const EvidenceGallery = ({ projectId, shiftId, entries, onOpen, targetOf }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (entries.length === 0) return null;
  const sides = [t("receipt.evidence.before"), t("receipt.evidence.after")];
  return (
    <div className={classes.gallery}>
      {entries.map((entry) => {
        const isPair = entry.kind === EVIDENCE_VIEWS.pair;
        const [before = "", after = ""] = sides;
        const name = nameOf(entry, before, after);
        return (
          <button key={entry.key} type="button" className={classes.tile} data-pair={isPair} data-testid="evidence-tile" aria-label={t("receipt.evidence.open", { name })} onClick={() => { onOpen(entry); }}>
            <span className={classes.pieces}>{filesOf(entry).map((file, place) => {
              const src = withPass(receiptImageUrl(projectId, shiftId, file.path));
              return (
                <span key={file.path} className={classes.piece} {...{ [GUIDE_TARGET_ATTRIBUTE]: targetOf(file.path) }}>
                  {isPair && <EvidenceSide after={place > 0}>{sides[place]}</EvidenceSide>}
                  <span className={classes.picture}>
                    {entry.kind === EVIDENCE_VIEWS.clip ? <video src={src} muted preload="metadata" /> : <img src={src} alt="" loading="lazy" />}
                    {entry.kind === EVIDENCE_VIEWS.clip && <IconPlayerPlayFilled className={classes.play} size={32} />}
                  </span>
                </span>
              );
            })}</span>
            <bdi className={classes.name}>{name}</bdi>
          </button>
        );
      })}
    </div>
  );
};
