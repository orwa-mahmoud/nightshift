# 1. Write the folder export.

<!-- usage -->
| Tokens | Amount |
| --- | ---: |
| input | 1.0k |
| cache write | 200 |
| cache read | 3.0k |
| output | 400 |
| reasoning | 50 |

<!-- tokens 1000 200 3000 400 50 -->
claude claude-sonnet · 1 session. Cache reads and cache writes are separate from the input figure; reasoning is inside output.

| Time | |
| --- | --- |
| working | 1h 0m |
| wall | 1h 0m |
| span | 2026-11-18 06:00 (UTC+04:00) → 2026-11-18 07:00 (UTC+04:00) |

**Sessions**

| # | Shift | Host · model · effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |
| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | a11ce001 | claude · claude-sonnet · unavailable | 2026-11-18 06:00 (UTC+04:00) | 2026-11-18 07:00 (UTC+04:00) | 1h 0m | — | 1.0k | 400 | 200 | 3.0k | 50 | ticked |
| **Total** | 1 session | claude · claude-sonnet · unavailable |  |  | **1h 0m** | **—** | **1.0k** | **400** | **200** | **3.0k** | **50** |  |

<!-- session-data
a11ce001e9701101 1794967200 1794970800 3600 1000 400 ticked cw=200 cr=3000 rea=50 paused=0 host=claude/claude-sonnet run=export-notes checkpoint=a11ce001e9701101:2
-->
<!-- /usage -->

Each note is written to its own file. A note titled Hello becomes hello.md. The coordinator did this item before the helper joined.
