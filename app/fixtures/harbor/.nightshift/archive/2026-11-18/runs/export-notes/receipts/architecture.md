# Architecture

```mermaid
flowchart LR
  notes[Notes folder] --> export[Export]
  export --> files[One file per note]
```

The export reads the notes folder and writes one file per note. The column heading stays Title.
