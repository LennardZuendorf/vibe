---
type: tech
applies: ["src/runtime/**"]
updated: 2027-01-02
---

# Workspace runtime

The runtime owns Docker startup. Repository sync expects a healthy daemon before fetch.
Folder-only workspaces must keep working when Docker is unavailable.
