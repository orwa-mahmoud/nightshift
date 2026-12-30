# 2. Keep the column heading.

<!-- usage -->
| Tokens | Amount |
| --- | ---: |
| input | 800 |
| cache write | 100 |
| cache read | 2.0k |
| output | 300 |
| reasoning | 40 |

<!-- tokens 800 100 2000 300 40 -->
cursor composer-2.5 · 1 session. In the editor, the input figure includes the cache figures, and reasoning and subagent tokens are not reported. On the command line, cache reads and cache writes are separate from the input figure, and reasoning is inside output.

| Time | |
| --- | --- |
| working | 45m 0s |
| paused | 20m 0s (usage limit) |
| wall | 1h 5m |
| span | 2026-11-18 07:10 (UTC+04:00) → 2026-11-18 08:15 (UTC+04:00) |

**Sessions**

| # | Shift | Host · model · effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |
| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | a11ce001 | cursor · composer-2.5 · unavailable | 2026-11-18 07:10 (UTC+04:00) | 2026-11-18 08:15 (UTC+04:00) | 45m 0s | 20m 0s | 800 | 300 | 100 | 2.0k | 40 | ticked |
| **Total** | 1 session | cursor · composer-2.5 · unavailable |  |  | **45m 0s** | **20m 0s** | **800** | **300** | **100** | **2.0k** | **40** |  |

<!-- session-data
a11ce001e9701101 1794971400 1794975300 2700 800 300 ticked cw=100 cr=2000 rea=40 paused=1200 why=usage%20limit host=cursor/composer-2.5 run=export-notes-helper-n2co checkpoint=a11ce001e9701101:3
-->
<!-- /usage -->

The heading stays Title. A helper on Cursor wrote the change. The session hit a usage limit while this item was open; the watchman revived it and the item then finished.

## Evidence

The file the export wrote: [sample-columns.txt](./02-keep-the-column-heading-n2co/sample-columns.txt)
