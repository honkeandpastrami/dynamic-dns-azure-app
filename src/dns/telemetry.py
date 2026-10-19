import json
import logging

_defaults: dict[str, object] = {}


def set_defaults(**fields: object) -> None:
    """Fields added to every event (the running version), set once at startup."""
    _defaults.update(fields)


def log_event(level: int, **fields: object) -> None:
    """Emit one machine-parsable line (`ddns_event {json}`) so KQL can parse_json() it."""
    fields = {**_defaults, **fields}
    logging.log(level, "ddns_event %s", json.dumps(fields, sort_keys=True, default=str))
