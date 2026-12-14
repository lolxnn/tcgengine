"""One parser process of measure.py: reads texts (one JSON string a line), writes results (one JSON list a line).

On Linux its memory is limited (argument 1, bytes). A sentence that needs more makes the process fail; measure.py records
that sentence as too costly to parse only if it was the process's first, and starts another process. macOS refuses
RLIMIT_AS, so there the process has no limit (the owner's choice, 2026-12-13): no sentence is too costly, and a few that
are on Linux parse.
"""
import json
import resource
import sys

limit = int(sys.argv[1])
if sys.platform != "darwin":
    resource.setrlimit(resource.RLIMIT_AS, (limit, limit))

import measure  # noqa: E402  (after the limit, so that loading the grammar counts too)

measure.init()
for line in sys.stdin:
    try:
        _, res = measure.analyse(json.loads(line))
    except MemoryError:
        sys.exit(3)
    sys.stdout.write(json.dumps(res) + "\n")
    sys.stdout.flush()
