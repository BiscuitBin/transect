"""Positive control for just api-proposal and just py-ty: every checker must fail this file.

It is the first mistake of `scenes/type_checker_catches.py`, with no comment to excuse it.
If a checker passes it, that checker is not reading the proposal's stub.
"""

from scenes.tables import confluence, heartbeats

with confluence.get_client() as client:
    client.write(heartbeats, {"role": "task", "rss_bytes": "many"})
