import json
import logging


def log_event(level, **fields):
    """Emit one machine-parsable line (`ddns_event {json}`) so KQL can parse_json() it."""
    logging.log(level, "ddns_event %s", json.dumps(fields, sort_keys=True, default=str))
