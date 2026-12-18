# Blank line — log lines that are empty

## When it applies

An item that reads a log and decides which lines are entries.

## Cases

- **Only a blank line** — the log has no entry.
- **A blank line beside an entry** — the entry is kept and the blank line is not an entry.

## Example lines

- WHEN the log is one blank line THEN the tidy pass reports no entries
- WHEN the log is a blank line and then an entry THEN the tidy pass keeps the entry
