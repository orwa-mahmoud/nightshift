import { HTTP_STATUS } from "@contracts/api";
import { sessionHeaders, withPass } from "@shared/api/session";
import { PathText } from "@shared/ui/PathText";
import { Button, Group, Image, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import { IconAlertTriangle, IconFileOff } from "@tabler/icons-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

/** How an image a record names stands: still loading, shown, not on disk, or on disk and not shown. */
const IMAGE_STATES = { loading: "loading", shown: "shown", missing: "missing", failed: "failed" } as const;
type ImageState = (typeof IMAGE_STATES)[keyof typeof IMAGE_STATES];

const RETRY_PARAM = "attempt";
const VERSION_PARAM = "version";

/** Where to load an image from: another address for each new try and each new version, so neither is answered from what the page already holds. */
const addressOf = (src: string, attempt: number, version: number | undefined): string => {
  const query = new URLSearchParams();
  if (attempt > 0) query.set(RETRY_PARAM, String(attempt));
  if (version !== undefined) query.set(VERSION_PARAM, String(version));
  return query.size === 0 ? src : `${src}?${query.toString()}`;
};

/** Why an image did not show: the server has no such file, or it has one that did not arrive or cannot be drawn. */
const reasonOf = async (src: string): Promise<ImageState> => {
  try {
    const response = await fetch(src, { credentials: "same-origin", headers: sessionHeaders() });
    return response.status === HTTP_STATUS.notFound ? IMAGE_STATES.missing : IMAGE_STATES.failed;
  } catch {
    // The request itself failed, so the file may well be there.
    return IMAGE_STATES.failed;
  }
};

interface Props {
  readonly src: string;
  /** What the record calls the image. */
  readonly label: string;
  /** The file the record names, as the record writes it; left out for a picture no record names. */
  readonly fileName?: string;
  /** Whether the file's path stands beside the label; if not, it is said only when there is no picture to see. */
  readonly namesFile?: boolean;
  /** Which side of a before and after it is, said above the picture in place of a caption under it. */
  readonly side?: ReactNode;
  /** An image the record may rightly go without: when its file is not there, nothing is wrong. */
  readonly optional?: boolean;
  /** For a picture that is drawn anew while its shift runs: each other number loads it again, and the last one stays until it is there. */
  readonly version?: number | undefined;
  /** Opens the picture full screen; left out, a click on the picture does nothing. */
  readonly onOpen?: (() => void) | undefined;
  /** The name of the button that opens the picture; used only with `onOpen`. */
  readonly openLabel?: string | undefined;
}

/** What it holds, as a button that opens the picture where there is something to open. */
const Opener = ({ onOpen, label, isWide = false, children }: Readonly<{ onOpen: (() => void) | undefined; label: string; isWide?: boolean; children: ReactNode }>) =>
  onOpen === undefined ? children : (
    <UnstyledButton onClick={onOpen} aria-label={label} data-testid="evidence-open" style={isWide ? { display: "block", width: "100%" } : undefined}>
      {children}
    </UnstyledButton>
  );

/** Why there is no picture to see, and another try. */
const Problem = ({ isMissing, onRetry }: Readonly<{ isMissing: boolean; onRetry: () => void }>) => {
  const { t } = useTranslation();
  return (
    <Group gap="xs" wrap="nowrap" align="flex-start" role="alert">
      {isMissing ? <IconFileOff size={18} color="var(--mantine-color-orange-6)" /> : <IconAlertTriangle size={18} color="var(--mantine-color-red-6)" />}
      <Stack gap={4} align="flex-start">
        <Text size="sm">{t(isMissing ? "record.image.missing" : "record.image.failed")}</Text>
        <Button size="compact-xs" variant="light" onClick={onRetry}>
          {t("actions.retry")}
        </Button>
      </Stack>
    </Group>
  );
};

const Frame = ({ src, label, fileName = "", namesFile = true, side, optional = false, version, onOpen, openLabel }: Readonly<Props>) => {
  const [state, setState] = useState<ImageState>(IMAGE_STATES.loading);
  const [attempt, setAttempt] = useState(0);
  // A picture that was not made yet may be there once its shift has moved on.
  const isMissing = state === IMAGE_STATES.missing;
  const looked = useRef(version);
  useEffect(() => {
    if (!isMissing || looked.current === version) return;
    looked.current = version;
    void reasonOf(src).then((found) => { if (found !== IMAGE_STATES.missing) setState(IMAGE_STATES.loading); });
  }, [isMissing, version, src]);
  const retry = () => {
    setState(IMAGE_STATES.loading);
    setAttempt((count) => count + 1);
  };
  // An optional image that was never made is not a problem, so nothing is said about it.
  if (isMissing && optional) return null;
  const name = label === "" ? fileName : label;
  const broken = isMissing || state === IMAGE_STATES.failed;
  return (
    <Paper withBorder radius="md" p="sm" component="figure" m={0} data-testid="evidence-image" data-state={state}>
      <Stack gap="xs">
        {side}
        {!broken && (
          <Paper radius="sm" p="xs" bg="white" style={{ overflowX: "auto" }}>
            <Opener onOpen={onOpen} label={openLabel ?? name} isWide>
              <Image
                key={attempt}
                src={withPass(addressOf(src, attempt, version))}
                alt={name}
                fit="contain"
                w="auto"
                maw="100%"
                onLoad={() => { setState(IMAGE_STATES.shown); }}
                onError={() => {
                  void reasonOf(src).then(setState);
                }}
              />
            </Opener>
          </Paper>
        )}
        {broken && <Problem isMissing={isMissing} onRetry={retry} />}
        {(side === undefined || broken) && <Group component="figcaption" gap="xs" justify="space-between" wrap="nowrap">
          <Opener onOpen={broken ? onOpen : undefined} label={openLabel ?? name}>
            <Text size="sm" fw={500} truncate>
              {name}
            </Text>
          </Opener>
          {fileName !== "" && (namesFile || broken) && <PathText path={fileName} size="xs" c="dimmed" />}
        </Group>}
      </Stack>
    </Paper>
  );
};

/**
 * An image a record names, in its own frame. The frame, the image's label and its file name stay
 * whatever happens to the image: a file that is not on disk reads as missing, one that did not
 * arrive or cannot be drawn reads as a failed load, and either can be tried again. Another image
 * starts fresh.
 */
export const EvidenceImage = (props: Readonly<Props>) => <Frame key={props.src} {...props} />;
