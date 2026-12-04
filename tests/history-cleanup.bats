#!/usr/bin/env bats
# History cleanup records a deletion on the subject's Removed line, repoints plain-text mentions
# as well as links, and writes a missing history entry before it reads the folder.

SKILL="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/history-cleanup/SKILL.md"
ARCHIVE="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/archive/SKILL.md"
KEEP="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/nightshift/references/history/keep-drop.md"
MAP="$BATS_TEST_DIRNAME/../plugins/nightshift/skills/nightshift/references/shift/state-map.md"
COMMANDS="$BATS_TEST_DIRNAME/../docs/commands.md"

@test "a subject records what was removed on the line under its Covers line" {
  awk '
    $0 == "### <subject>" { subject = 1; next }
    subject && !seen_covers { if ($0 ~ /^Covers:/) { seen_covers = 1; next } else { exit 1 } }
    subject && seen_covers && !seen_removed { if ($0 ~ /^Removed:/) { found = 1; exit 0 } else { exit 1 } }
    END { exit !found }
  ' "$SKILL"
  grep -qF 'Removed: <date> <deleted path> → <where its facts now live>; … — or none' "$SKILL"
  grep -qF 'a `Removed:` line directly under it' "$SKILL"
  grep -qF 'No reference may remain that would send a reader to open the deleted path.' "$SKILL"
  ! grep -qF 'no link may still point at one' "$SKILL" || false
}

@test "cleanup searches for the path as plain text, not only as a link" {
  grep -qF 'a markdown link and the path written as plain text' "$SKILL"
  grep -qF 'or the path written as plain text' "$SKILL"
  grep -qF 'not as a bare file name other records share' "$SKILL"
  grep -qF 'It may appear' "$SKILL"
  grep -qF 'only on a `Removed:` line, a `Covers:` line, or those identifying lines of a per-shift entry.' "$SKILL"
}

@test "a filed folder with no history entry is brought up to date before it is read" {
  grep -qF 'Follow the "Bring old records up to date" section of the Archive skill' "$SKILL"
  grep -qF 'and only then read it' "$SKILL"
  grep -qF 'A folder this review is not reading stays untouched' "$SKILL"
  grep -qF 'bring each filed folder that has no history entry up to date before reading it' "$SKILL"
  grep -qF 'History cleanup runs this section first for a filed folder that has no history entry.' "$ARCHIVE"
}

@test "the keep rules, the state map and the command reference keep the removal record" {
  grep -qF 'the `Removed:` line under each subject'"'"'s `Covers:` line' "$KEEP"
  grep -qF 'the date on a `Removed:` line stays' "$KEEP"
  grep -qF 'It cannot drop a' "$SKILL"
  grep -qF '`Removed:` line: that line is the record of a deletion' "$SKILL"
  grep -qF 'Each subject'"'"'s `Removed:` line, under its `Covers:` line, records the date, each deleted path and where its facts now live' "$MAP"
  grep -qF 'One entry per filed folder' "$MAP"
  grep -qF 'Each deleted path is recorded with the date and where its facts now live' "$COMMANDS"
  grep -qF 'as a link or as plain text, is repointed' "$COMMANDS"
  grep -qF 'A filed folder with no history entry is given one before that folder is condensed.' "$COMMANDS"
}
