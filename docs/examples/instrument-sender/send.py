#!/usr/bin/env python3
"""Send an instrument's readings to XL (spec 096).

A reference, not a driver: it reads one reading a line from standard input,
`<value>` or `<value> <moment>`, with the moment in ISO 8601 and its offset,
and sends them to the workspace's instrument door in batches of up to five
hundred. Each line's sequence is its place in the input, starting at 1.
Sending the same input again does not store those readings a second time.
Whatever talks to the instrument itself (a serial port, a file the
instrument writes, a vendor's library) prints those lines; this sends them.

    XL_URL=https://acme.xl.example XL_KEY=xli_... python3 send.py < readings.txt

Only the Python standard library. The key is the channel's, made on the
channel's screen and shown once; it writes that channel's readings and nothing
else, so keep it on the instrument's computer alone.
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request

MOST_IN_A_BATCH = 500


def batches(lines):
    batch = []
    n = 0
    for line in lines:
        parts = line.split()
        if not parts:
            continue
        n += 1
        reading = {"value": parts[0], "sequence": str(n)}
        if len(parts) > 1:
            reading["measuredAt"] = parts[1]
        batch.append(reading)
        if len(batch) == MOST_IN_A_BATCH:
            yield batch
            batch = []
    if batch:
        yield batch


def send(url, key, batch):
    request = urllib.request.Request(
        url.rstrip("/") + "/instrument/v1/readings",
        data=json.dumps({"readings": batch}).encode(),
        headers={"authorization": "Bearer " + key, "content-type": "application/json"},
        method="POST",
    )
    for attempt in range(5):
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)
        except urllib.error.HTTPError as refused:
            said = json.load(refused)
            # A channel may send 120 requests a minute: wait and go again.
            if refused.code == 429:
                time.sleep(15 * (attempt + 1))
                continue
            raise SystemExit("refused: %s %s" % (refused.code, said.get("code")))
    raise SystemExit("still told to wait after five tries")


def main():
    url = os.environ.get("XL_URL")
    key = os.environ.get("XL_KEY")
    if not url or not key:
        raise SystemExit("set XL_URL and XL_KEY")
    for batch in batches(sys.stdin):
        answer = send(url, key, batch)
        for one in answer.get("results", []):
            if one.get("code") and one.get("code") != "lab_results.reading_duplicate":
                print("reading %d refused: %s" % (one["at"], one["code"]), file=sys.stderr)
        print(
            "kept %d, refused %d, duplicates %d"
            % (answer.get("kept", 0), answer.get("refused", 0), answer.get("duplicates", 0))
        )


if __name__ == "__main__":
    main()
