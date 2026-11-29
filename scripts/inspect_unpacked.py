"""Summarize verified length-prefixed names in a locally decoded save."""
import json
import re
import struct
import sys
from pathlib import Path

body = Path(sys.argv[1]).read_bytes()
root = Path(__file__).resolve().parents[1]
def names(pattern):
    for m in re.finditer(pattern, body):
        at = m.start()
        if at < 2:
            continue
        size = int.from_bytes(body[at-2:at], "little")
        value = body[at:at+size]
        if 0 < size < 160 and re.fullmatch(pattern, value):
            yield value.decode(), at
sections = [{"name":name,"offset":at,"following_u32":struct.unpack_from("<I",body,at+len(name))[0]} for name,at in names(rb"struct F[A-Za-z0-9_]+")]
artifacts = dict(names(rb"[ACEFG]Artifact[A-Za-z0-9_]+"))
catalog = [dict(id=name, name=None,category=None,rank=None,hint=None,source=f"sample-01 decoded byte {at}") for name,at in sorted(artifacts.items())]
(root/"data/artifacts.json").write_text(json.dumps(catalog,indent=2)+"\n")
summary=dict(sample="sample-01",source_count=1,packed_size=7297884,header_hex="ee329e018c06",codec="Kraken",decoded_size=len(body),gvas_occurrences=body.count(b"GVAS"),sections=sections,artifact_id_count=len(catalog),verified_player_items=None,verified_achievements=None)
(root/"docs/SAMPLE_STRUCTURE.json").write_text(json.dumps(summary,indent=2)+"\n")
