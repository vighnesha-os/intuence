"""The control run of TASKS item 212 alone: what cargo-deny printed, for each run of it."""
import collections, json, pathlib, sys

for path in sorted(pathlib.Path(sys.argv[1]).glob("*.jsonl")):
    lines = path.read_text().splitlines()
    counts, shown = collections.Counter(), []
    for line in lines:
        try:
            value = json.loads(line)
        except ValueError:
            shown.append(("NOT JSON", line))
            continue
        fields = value.get("fields", {})
        kind = value.get("type")
        key = (kind, fields.get("severity") or fields.get("level"), fields.get("code"))
        counts[key] += 1
        worth = kind == "summary" or fields.get("severity") in ("error", "bug")
        worth = worth or fields.get("level") in ("WARN", "ERROR")
        worth = worth or (kind == "diagnostic" and counts[key] <= 1)
        worth = worth or (kind == "log" and "gathered" in str(fields.get("message")))
        if worth:
            shown.append((key, line[:3000]))
    print(f"::group::{path.name}: {len(lines)} lines")
    for key, n in sorted(counts.items(), key=str):
        print(n, key)
    for key, line in shown:
        print("LINE", line)
    print("::endgroup::")
