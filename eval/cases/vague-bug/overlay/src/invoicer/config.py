"""Settings read from the environment."""
import os


def company() -> str:
    return os.environ.get("INVOICER_COMPANY", "My shop")
