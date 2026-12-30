import { ERROR_CODES } from "@contracts/api";
import { type PersonSigning, SIGNED_ACTS } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Checkbox, Code, Stack, Text } from "@mantine/core";
import { ApiError, errorCodeOf } from "@shared/api/client";
import { useTranslation } from "react-i18next";

/** What a key is: the secret part stays, the public part travels. */
export const KeyWords = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  return <Text size="xs" c="dimmed">{t("signing.key")}</Text>;
};

/** Why signing was not turned on or changed: what to do, and the reason the app gave. */
export const SigningProblem = ({ error }: Readonly<{ error: Error | null }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  if (error === null) return null;
  const code = errorCodeOf(error);
  return (
    <Stack gap={2} role="alert">
      <Text size="sm" c="red">{code === ERROR_CODES.invalidSettings ? t("signing.refused") : tCommon(`errors.${code}`)}</Text>
      {error instanceof ApiError && error.detail !== undefined && <Text size="xs" c="dimmed" dir="auto">{error.detail}</Text>}
    </Stack>
  );
};

interface Props {
  readonly signing: PersonSigning;
  readonly busy: boolean;
  readonly onChange: (change: Partial<PersonSigning>) => void;
}

/** What carries the person's signature while signing is on, and the short code a teammate compares their key by. */
export const SigningChoices = ({ signing, busy, onChange }: Props) => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <Stack gap="xs" data-testid="signing-choices">
      {SIGNED_ACTS.map((act) => (
        <Checkbox key={act} size="sm" label={t(`signing.acts.${act}`)} checked={signing[act]} disabled={busy} onChange={(event) => { onChange({ [act]: event.currentTarget.checked }); }} />
      ))}
      {signing.keyMade === true && <Text size="sm" role="status">{t("signing.made")}</Text>}
      {signing.fingerprint !== null && (
        <Stack gap={2}>
          <Text size="xs" fw={600}>{t("signing.code")}</Text>
          <Code dir="ltr" style={{ alignSelf: "flex-start", overflowWrap: "anywhere" }}>{signing.fingerprint}</Code>
          <Text size="xs" c="dimmed">{t("signing.compare")}</Text>
        </Stack>
      )}
      <KeyWords />
    </Stack>
  );
};
