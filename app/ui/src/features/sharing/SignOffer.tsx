import { NAMESPACES } from "@core/constants";
import { Inset } from "@shared/ui/Inset";
import { Button, Group, Stack, Text } from "@mantine/core";
import { KeyWords, SigningProblem } from "@shared/attestation/SigningChoices";
import { useUpdatePerson } from "@shared/settings/use-settings";
import { IconSignature } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { changeSharing } from "./api";

/** Asked once, after records are first shared through Git: whether the person signs what they do. Either answer closes it, and a no is kept. */
export const SignOffer = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const accept = useUpdatePerson();
  const decline = useMutation({ mutationFn: () => changeSharing(projectId, { set: [], apply: false, declineSigning: true }) });
  if (decline.isSuccess) return null;
  if (accept.isSuccess) return <Text size="sm" role="status">{t("signing.offer.done")}</Text>;
  const busy = accept.isPending || decline.isPending;
  return (
    <Inset data-testid="sign-offer">
      <Stack gap="xs">
        <Group gap="xs" wrap="nowrap">
          <IconSignature size={18} aria-hidden />
          <Text fw={600}>{t("signing.offer.title")}</Text>
        </Group>
        <Text size="sm">{t("signing.offer.body")}</Text>
        <KeyWords />
        <SigningProblem error={accept.error ?? decline.error} />
        <Group gap="xs">
          <Button size="sm" loading={accept.isPending} disabled={busy} onClick={() => { accept.mutate({ signing: { on: true } }); }}>
            {t("signing.offer.yes")}
          </Button>
          <Button size="sm" variant="subtle" disabled={busy} onClick={() => { decline.mutate(); }}>
            {t("signing.offer.no")}
          </Button>
        </Group>
      </Stack>
    </Inset>
  );
};
