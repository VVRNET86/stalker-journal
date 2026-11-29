"""Rebuild deterministic, synthetic GVAS samples and their expected dumps."""
import json
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / "data/simulation"

def string(value):
    data = value.encode("utf-8") + b"\0"
    return struct.pack("<I", len(data)) + data

def sample(payload):
    body = string(json.dumps(payload, separators=(",", ":")))
    return (b"GVAS" + struct.pack("<IIIHHHI", 3, 522, 1000, 5, 1, 0, 0)
            + string("Synthetic") + struct.pack("<II", 3, 0)
            + string("JournalSimulation") + string("SnapshotV1") + string("StrProperty")
            + struct.pack("<IIB", len(body), 0, 0) + body + string("None") + bytes(4))

for index, (run, slot, inventory) in enumerate([
    ("Alpha", "manual", [(1, "inventory")]),
    ("Alpha", "quick", [(1, "equipped"), (2, "inventory")]),
    ("Alpha", "auto", [(2, "stash"), (3, "inventory")]),
    ("Beta", "manual", [(4, "inventory")]),
    ("Alpha", "quick", [(3, "equipped"), (5, "inventory")]),
]):
    data = dict(playthrough=run, slot=slot, items=[dict(id=f"sim-{i:02}", context=c) for i, c in inventory])
    (DEST / f"{index+1}.gvas").write_bytes(sample(data))
    (DEST / f"{index+1}.json").write_text(json.dumps(data, indent=2)+"\n")

names = [("Янтарь","Amber","thermal"),("Линза","Lens","gravity"),("Нить","Filament","electric"),("Спираль","Helix","chemical"),("Искра","Spark","electric"),("Кварц","Quartz","thermal")]
catalog = [dict(id=f"sim-{i:02}",ru=ru,en=en,category=cat,rank=(i-1)%3+1,hint=None,source="scripts/generate_demo.py") for i,(ru,en,cat) in enumerate(names,1)]
(ROOT/"data/simulation/catalog.json").write_text(json.dumps(catalog,ensure_ascii=False,indent=2)+"\n")
