"""Combine two matching Forever route exports into an optional-dungeon addon guide."""
import argparse
import json
from pathlib import Path
import sqlite3
import subprocess

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("solo", type=Path)
parser.add_argument("dungeons", type=Path)
parser.add_argument("name")
args = parser.parse_args()
solo, dungeon = [json.loads((d / "request.json").read_text()) for d in (args.solo, args.dungeons)]
for key in ("start", "race", "class", "from_level", "to_level"):
    if solo[key] != dungeon[key]:
        parser.error(f"the routes differ in {key}")
if not solo["start"] or not args.name.strip() or args.name in (solo["name"], dungeon["name"]):
    parser.error("use a saved profile and a new guide name")

# Only retire optional leaf quests when extra XP pushes them to the bottom of green.
protected = {r["quest"] for r in solo["required_quests"]}
with sqlite3.connect((root / "data/forever.sqlite").as_uri() + "?mode=ro", uri=True) as db:
    protected.update(r[0] for r in db.execute(
        "SELECT other_id FROM m_quest_link WHERE kind IN ('pre_all','pre_any','child')"))
    levels = db.execute("SELECT id, level FROM m_quest WHERE level > 0")
    rows = "".join(f"{q} {level}\n" for q, level in levels if q not in protected)
subprocess.run(["luajit", "addon/tools/hybrid.lua", str(args.solo.resolve() / "addon-guide.lua"),
                solo["name"], str(args.dungeons.resolve() / "addon-guide.lua"), dungeon["name"],
                args.name], cwd=root, input=rows, text=True, check=True)
