<!-- vibe-review:start -->
<details><summary>How it flows (at `b6f391c`)</summary>

```mermaid
sequenceDiagram
  participant P1 as Agent host
  participant P2 as vibe hook
  participant P3 as flow policy
  participant P4 as core shell reader
  P1->>P2: shell command
  P2->>P3: pre-tool check
  P3->>P4: which files does it write
  P4->>P3: file list
  P3->>P1: warning when a file is protected
```

Drawn by a reviewer agent, not verified.

</details>
<!-- vibe-review:end -->
