def prepare_workspace(start_daemon, *, repository_sync):
    """Folder-only workspaces need no daemon."""
    if repository_sync:
        start_daemon()
