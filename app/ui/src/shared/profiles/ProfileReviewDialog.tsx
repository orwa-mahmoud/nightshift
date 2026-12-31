import { type Catalog, PROFILE_REVIEW_KINDS, type ProfileReview, type ProfileReviewTarget } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { ListRow } from "../ui/listed";
import { Button, Checkbox, Stack, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useCatalogs } from "@shared/catalogs/api";
import { useFactWords } from "@shared/catalogs/words";
import { useFormat } from "@shared/format";
import { useProjectNames } from "@shared/project-names";
import { useRuleWords } from "@shared/settings/rule-words";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { StateView } from "@shared/ui/StateView";
import { IconArrowRight } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFactSaid } from "./ProfileParts";
import classes from "./profile-review.module.css";
import { targetKey, useApplyProfile } from "./review";

const KINDS = Object.values(PROFILE_REVIEW_KINDS);

/** The name of a part of a profile, or of a setting changed by hand. */
const useChangeName = () => {
  const facts = useFactWords();
  const rules = useRuleWords();
  return (name: string): string => rules.words(name, undefined)?.name ?? facts.name(name);
};

/** One plan or shift: its box, each value it holds now beside the one it would take, and what stays as the person set it. */
const Target = ({ target, project, catalogs, checked, onChange }: Readonly<{ target: ProfileReviewTarget; project: string | null; catalogs: readonly Catalog[]; checked: boolean; onChange: (on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const nameOf = useChangeName();
  const said = useFactSaid(catalogs, (key) => key);
  const value = (name: string, held: string) => (held === "" ? <span className={classes.none}>{t("profileReview.asProject")}</span> : said(name, held));
  return (
    <ListRow testId="review-target" gap={8} data-kind={target.kind}>
      <Checkbox label={<bdi>{target.title}</bdi>} description={project} checked={checked} onChange={(event) => { onChange(event.currentTarget.checked); }} />
      <dl className={classes.changes}>
        {target.changes.map(({ name, now, after }) => (
          <div key={name} className={classes.change}>
            <dt>{nameOf(name)}</dt>
            <dd>
              <span className={classes.now}>{value(name, now)}</span>
              <IconArrowRight size={14} className={classes.arrow} role="img" aria-label={t("profileReview.becomes")} />
              <span className={classes.after}>{value(name, after)}</span>
            </dd>
          </div>
        ))}
      </dl>
      {target.kept.length > 0 && (
        <Text size="xs" c="dimmed">
          {t("profileReview.kept", { names: format.names(target.kept.map(nameOf)) })}
        </Text>
      )}
    </ListRow>
  );
};

interface Props {
  /** The project the profile is read in; null for one of the person's own, which any project may use. */
  readonly projectId: string | null;
  readonly profile: { readonly key: string; readonly title: string };
  readonly review: ProfileReview;
  readonly opened: boolean;
  readonly onClose: () => void;
}

/** What a changed profile would change in each plan and shift that holds its older copy. The person ticks where to apply it, and nothing is ticked at first. */
export const ProfileReviewDialog = ({ projectId, profile, review, opened, onClose }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const catalogs = useCatalogs(projectId, opened).data?.catalogs ?? [];
  const projects = useProjectNames();
  const apply = useApplyProfile(projectId, profile.key);
  const wordsOf = useFailureText();
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const { targets } = review;
  const chosen = targets.filter((target) => ticked.has(targetKey(target)));
  const tick = (key: string, on: boolean) => { setTicked(new Set(on ? [...ticked, key] : [...ticked].filter((each) => each !== key))); };
  const close = () => {
    setTicked(new Set());
    apply.reset();
    onClose();
  };
  const send = () => { apply.mutate(chosen.map(({ projectId: project, kind, id }) => ({ projectId: project, kind, id })), { onSuccess: close }); };
  return (
    <Dialog opened={opened} onClose={close} size="lg" title={t("profileReview.title", { profile: profile.title })}>
      <Stack gap="md" data-testid="profile-review">
        <Text size="sm" c="dimmed">{t("profileReview.intro")}</Text>
        {KINDS.map((kind) => {
          const held = targets.filter((target) => target.kind === kind);
          return held.length === 0 ? null : (
            <section key={kind} aria-label={t(`profileReview.kinds.${kind}.name`)}>
              <Text fw={600} size="sm">{t(`profileReview.kinds.${kind}.name`)}</Text>
              <Text size="xs" c="dimmed" mb="xs">{t(`profileReview.kinds.${kind}.note`)}</Text>
              <Stack gap="xs">
                {held.map((target) => {
                  const key = targetKey(target);
                  return <Target key={key} target={target} project={projectId === null ? (projects.get(target.projectId) ?? null) : null} catalogs={catalogs} checked={ticked.has(key)} onChange={(on) => { tick(key, on); }} />;
                })}
              </Stack>
            </section>
          );
        })}
        {apply.error !== null && <StateView state={{ kind: "failed", message: wordsOf(apply.error) }} />}
        <DialogFooter>
          <Button variant="default" onClick={close}>{tCommon("actions.cancel")}</Button>
          <Button loading={apply.isPending} disabled={chosen.length === 0} onClick={send}>
            {chosen.length === 0 ? t("profileReview.apply") : t("profileReview.applyTo", { count: chosen.length })}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
