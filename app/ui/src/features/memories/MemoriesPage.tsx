import type { ColumnInput } from "@adapttable/mantine";
import type { SavedMemory } from "@contracts/told";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { useSettingsTrail } from "@shared/more-pages";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, wordsCell } from "@shared/table/cells";
import { useListColumns } from "@shared/table/list-columns";
import { useMemories } from "@shared/told/api";
import { type OpenedText, TextDialog } from "@shared/told/TextDialog";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconBrain } from "@tabler/icons-react";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

const DESCRIPTION_WIDTH = 260;

/** What a memory is of, in words: its agent and its project. */
const useMemoryWords = () => {
  const { t } = useTranslation(NAMESPACES.told);
  const hostName = useHostName();
  const inWords = usePathInWords();
  return useMemo(
    () => ({
      agent: ({ host }: SavedMemory) => hostName(host),
      project: ({ project }: SavedMemory) => (project === null ? t("memories.everyProject") : inWords(project)),
    }),
    [t, hostName, inWords],
  );
};
type Words = ReturnType<typeof useMemoryWords>;

const MemoryName = ({ memory }: Readonly<{ memory: SavedMemory }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  return (
    <Group gap={6}>
      <Text size="sm" fw={600} dir="auto" style={{ overflowWrap: "anywhere" }}>
        {memory.name}
      </Text>
      {memory.index && (
        <Badge size="xs" variant="light" tt="none">
          {t("memories.index")}
        </Badge>
      )}
    </Group>
  );
};

const MemoryCard = ({ memory, words }: Readonly<{ memory: SavedMemory; words: Words }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  return (
    <Stack gap={6} data-testid="memory">
      <MemoryName memory={memory} />
      {memory.description !== "" && <Text size="sm" lineClamp={2} dir="auto">{memory.description}</Text>}
      <Text size="xs" c="dimmed">
        {[words.agent(memory), words.project(memory), t("takes", { tokens: format.compact(memory.tokens) })].join(" · ")}
      </Text>
    </Stack>
  );
};

const nameCell = (memory: SavedMemory) => <MemoryName memory={memory} />;

/** Every memory the agents of this computer saved, of each project, to read, change and delete. */
export const MemoriesPage = () => {
  const { t } = useTranslation(NAMESPACES.told);
  const trail = useSettingsTrail("memories");
  const memories = useMemories();
  const format = useFormat();
  const words = useMemoryWords();
  const shared = useListColumns();
  const [text, setText] = useState<OpenedText | null>(null);
  const rows = memories.data?.memories;
  const columns = useMemo((): ColumnInput<SavedMemory>[] => {
    /** One choice for each value the rows have, for a filter. */
    const choices = (read: (memory: SavedMemory) => string) => [...new Set((rows ?? []).map(read))].sort((left, right) => left.localeCompare(right)).map((value) => ({ value, label: value }));
    return [
      { key: "name", header: shared.name, sortable: true, sortValue: (memory) => memory.name, accessor: nameCell },
      { key: "about", header: t("memories.about"), sortValue: (memory) => memory.description, accessor: wordsCell((memory) => memory.description, DESCRIPTION_WIDTH) },
      { key: "project", header: t("memories.project"), sortable: true, sortValue: words.project, accessor: wordsCell(words.project), filter: { type: "select", external: true, options: choices(words.project), getValue: words.project } },
      { key: "agent", header: t("memories.agent"), sortable: true, sortValue: words.agent, accessor: lineCell(words.agent), filter: { type: "select", external: true, options: choices(words.agent), getValue: words.agent } },
      { key: "tokens", header: t("memories.tokens"), sortable: true, sortValue: (memory) => memory.tokens, accessor: lineCell((memory) => format.compact(memory.tokens)) },
      shared.updated({ at: (memory) => memory.writtenAt }),
    ];
  }, [t, shared, words, format, rows]);
  const card = useCallback((memory: SavedMemory) => <MemoryCard memory={memory} words={words} />, [words]);
  return (
    <Stack gap="lg">
      <PageHeading name={t("memories.title")} trail={trail} info={t("memories.intro")} />
      <QueryState isPending={memories.isPending} error={memories.error} hasData={rows !== undefined} onRetry={() => void memories.refetch()}>
        {(memories.data?.problems ?? []).map((problem) => (
          <StateView key={problem} state={{ kind: "failed", message: t("memories.unreadable", { problem }) }} />
        ))}
        {rows !== undefined &&
          (rows.length === 0 ? (
            <StateView state={{ kind: "empty", icon: IconBrain, title: t("memories.emptyTitle"), message: t("memories.empty") }} />
          ) : (
            <CatalogTable<SavedMemory>
              tableId="memories"
              label={t("memories.title")}
              rows={rows}
              rowKey={(memory) => memory.path}
              columns={columns}
              card={card}
              paged
              highestFirst={["tokens"]}
              onRowClick={(memory) => { setText({ name: memory.name, path: memory.path, words: "", lock: memory.lock }); }}
            />
          ))}
      </QueryState>
      <TextDialog text={text} onClose={() => { setText(null); }} />
    </Stack>
  );
};
