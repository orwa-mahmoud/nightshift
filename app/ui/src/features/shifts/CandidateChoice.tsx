import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { type CandidateChoiceResponse, type CompetitionAgent, SHIFT_PATHS } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Inset } from "@shared/ui/Inset";
import { Alert, Button, Group, MultiSelect, Select, Stack, Text, Textarea } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { fillPath } from "@shared/api/paths";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useHeldWords } from "@shared/ui/held-words";
import { useSeatWords } from "./competition-words";

/** The person's own choice among the candidates that were made: one to take, others to bring parts from, and why. */
export const CandidateChoice = ({ projectId, shiftId, itemId, made }: Readonly<{ projectId: string; shiftId: string; itemId: string; made: readonly CompetitionAgent[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const failure = useFailureText();
  const seatWords = useSeatWords(projectId);
  const queryClient = useQueryClient();
  const clearCombined = useClearButton({ label: t("competition.with") });
  const [open, setOpen] = useState(false);
  const chooseButton = useOpenerFocus(open);
  const [take, setTake] = useState<string | null>(null);
  const [combine, setCombine] = useState<string[]>([]);
  const [why, setWhy] = useState("");
  useHeldWords(open && why.trim() !== "");
  const send = useMutation({
    mutationFn: () =>
      sendJson<CandidateChoiceResponse>(fillPath(SHIFT_PATHS.itemCompetition, { projectId, shiftId, itemId }), "POST", {
        take: Number(take),
        ...(combine.length === 0 ? {} : { with: combine.map(Number) }),
        why: why.trim(),
      }),
    onSuccess: () => {
      setOpen(false);
      return queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shift(projectId, shiftId) });
    },
  });
  const options = made.map(({ number, seat }) => ({ value: String(number), label: `${t("competition.candidate", { number })} · ${seat === "" ? t("competition.ownBuilder") : seatWords(seat)}` }));
  const lacks = (): "take" | "why" | null => {
    if (take === null) return "take";
    return why.trim() === "" ? "why" : null;
  };
  const lacking = lacks();
  const cancel = () => {
    send.reset();
    setOpen(false);
  };
  if (!open) {
    return (
      <Group gap="sm">
        <Button ref={chooseButton} size="compact-sm" variant="light" onClick={() => { setOpen(true); }}>
          {t("competition.choose")}
        </Button>
        {send.isSuccess && (
          <Text size="xs" c="teal" role="status">
            {t("competition.chosen")}
          </Text>
        )}
      </Group>
    );
  }
  return (
    <Inset data-testid="competition-choice">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (lacking === null) send.mutate();
        }}
      >
        <Stack gap="sm">
          <Select label={t("competition.take")} data={options} value={take} onChange={(value) => { setTake(value); setCombine(combine.filter((other) => other !== value)); }} allowDeselect={false} required autoFocus />
          {options.length > 1 && <MultiSelect label={t("competition.with")} data={options.filter((option) => option.value !== take)} value={combine} onChange={setCombine} clearable clearButtonProps={clearCombined} />}
          <Textarea label={t("competition.why")} description={t("competition.whyHelp")} value={why} onChange={(event) => { setWhy(event.currentTarget.value); }} autosize minRows={2} required dir="auto" />
          {send.error !== null && (
            <Alert color="red" variant="light" role="alert">
              {t("competition.failed")} {failure(send.error)}
            </Alert>
          )}
          <Group justify="flex-end" gap="xs">
            {lacking !== null && (
              <Text size="xs" c="dimmed">
                {t(`competition.lacks.${lacking}`)}
              </Text>
            )}
            <Button variant="default" size="compact-sm" onClick={cancel}>
              {t("competition.cancel")}
            </Button>
            <Button type="submit" size="compact-sm" disabled={lacking !== null} loading={send.isPending}>
              {t("competition.confirm")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Inset>
  );
};
