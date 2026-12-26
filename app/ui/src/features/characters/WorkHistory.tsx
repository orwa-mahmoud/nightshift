import type { CharacterWork } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { Table, Text } from "@mantine/core";
import { spokenId } from "@shared/agents/model-families";
import { useCharacterWork } from "@shared/characters/api";
import { useFormat } from "@shared/format";
import { SortHead } from "@shared/table/SortHead";
import { useRowOrder } from "@shared/table/use-row-order";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { InlineText } from "@shared/markdown/InlineText";
import { plainWords } from "@shared/markdown/parse";

/** What a character did, each piece as it was recorded then: where, on which agent and model, and under which name. */
export const WorkHistory = ({ characterId, agentTitle }: Readonly<{ characterId: string; agentTitle: (host: string) => string }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const format = useFormat();
  const work = useCharacterWork(characterId);
  const seatOf = (row: CharacterWork): string => [agentTitle(row.host), ...(row.model === null || row.model === "" ? [] : [spokenId(row.model)])].join(" · ");
  const { rows, head } = useRowOrder(work.data?.work ?? [], {
    what: (row) => t(`work.${row.kind}`),
    title: (row) => plainWords(row.title),
    seat: seatOf,
    name: (row) => row.nameThen,
    at: (row) => row.at,
  });
  return (
    <QueryState isPending={work.isPending} error={work.error} hasData={work.data !== undefined} onRetry={() => void work.refetch()} failureMessage={t("work.failed")}>
      {rows.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("work.empty")}
        </Text>
      ) : (
        <Table.ScrollContainer minWidth={560}>
          <Table data-testid="character-work">
            <Table.Thead>
              <Table.Tr>
                {(["what", "title", "seat", "name", "at"] as const).map((column) => (
                  <SortHead key={column} head={head(column)}>{t(`work.columns.${column}`)}</SortHead>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {rows.map((row) => (
                <Table.Tr key={`${row.kind}-${row.council ?? ""}-${row.id}-${row.at}`} data-testid="character-work-row">
                  <Table.Td>{t(`work.${row.kind}`)}</Table.Td>
                  <Table.Td style={{ overflowWrap: "anywhere" }}><InlineText text={row.title} /></Table.Td>
                  <Table.Td>{seatOf(row)}</Table.Td>
                  <Table.Td>{row.nameThen}</Table.Td>
                  <Table.Td>{format.dateTime(row.at)}</Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Table.ScrollContainer>
      )}
    </QueryState>
  );
};
