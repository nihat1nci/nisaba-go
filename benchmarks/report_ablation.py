"""Combine the unmodified M01 replay and M12 raw sessions. Preserve raw denominators."""
import json
import statistics
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from baseline import SIZES, stats, sha
from ablation import PHASES

assert __debug__
replay, measurements, output = map(Path, sys.argv[1:])
summary = json.loads((replay/"summary.json").read_bytes())
raw = (replay/"samples.jsonl").read_bytes()
assert sha(raw) == summary["raw_sha256"] and summary["tests"] == 9
rows = [json.loads(line) for line in raw.splitlines()]
rows.extend(json.loads(line) for line in (measurements/"trials.jsonl").read_bytes().splitlines())
assert len(rows) == 300 and not any("error" in r for r in rows)
setup = json.loads((measurements/"setup.json").read_bytes())
assert all(len(setup[str(n)]) == 10 for n in SIZES[1:])
cells = {}
for n in SIZES:
    for arm in ("host_mock","nee","B","C","D"):
        sessions = [r for r in rows if r["files"] == n and r.get("arm",r.get("mode")) == arm]
        assert len(sessions) == 20 and all(len(r["samples"]) == 3 for r in sessions)
        if arm in ("B","C","D"):
            assert {r["trial"] for r in sessions} == set(range(20))
        for i, phase in enumerate(PHASES):
            group = [r["samples"][i] for r in sessions]
            assert all(s["phase"] == phase and s["excluded_ok"] for s in group)
            if arm in ("B","C","D"):
                assert all(s["preference_ok"] and s["recall_at_2"]==1 and s["syntax_retained"] for s in group)
                assert all(s["model_calls"]==0 and s["total_tokens"] is None for s in group)
            elapsed = [s["wall_ms"] for s in group]
            mid = statistics.median(elapsed)
            cell = dict(count=len(group), wall_mad_ms=statistics.median(abs(t-mid) for t in elapsed),
                        preferred=sum(s["preference_ok"] for s in group),
                        recall_at_2=statistics.mean(s["recall_at_2"] for s in group),
                        mcp_calls=sum(len(s["calls"]) for s in group) if "calls" in group[0] else None,
                        driver_file_reads=sum(s.get("file_reads",0) for s in group) if "file_reads" in group[0] else None,
                        simulated_steps=sum(s.get("planned",0) for s in group), skill_selections=sum(bool(s.get("skill")) for s in group),
                        recalled_notes=sum(s.get("notes",0) for s in group))
            for metric in ("wall_ms","scan_ms","peak_rss_bytes","cpu_ms","driver_cpu_ms",
                           "context_bytes","wire_in","wire_out","cache_hits","logical_operations"):
                if group[0].get(metric) is not None:
                    cell[metric] = stats([s[metric] for s in group])
            if not i:
                cell["startup_ms"] = stats([r["startup_ms"] for r in sessions])
                cell["startup_plus_cold_ms"] = stats([r["startup_ms"] + r["samples"][0]["wall_ms"] for r in sessions])
                if "startup_bytes" in sessions[0]:
                    cell["handshake_bytes"] = stats([r["startup_bytes"] for r in sessions])
            cells[f"{n}/{arm}/{phase}"] = cell

# Compare exact numbers before rounding. NEE b/m10/test_gate.py and verify.py
# require a complete run and do not round away a 5% threshold crossing.
def compare(before, after):
    a, b = cells[before], cells[after]
    old, new = a["wall_ms"]["p50"], b["wall_ms"]["p50"]
    delta = new - old
    return dict(before=before, after=after, denominator_ms=old, delta_ms=delta,
                delta_percent=delta*100/old, p95_delta_percent=(b["wall_ms"]["p95"]/a["wall_ms"]["p95"]-1)*100,
                investigate=delta > max(.05*old, 2*(a["wall_mad_ms"]+b["wall_mad_ms"])))

comparisons = [compare(f"{n}/{a}/{p}",f"{n}/{b}/{p}") for n in SIZES for p in PHASES
               for a,b in (("host_mock","B"),("nee","B"),("B","C"),("C","D"),("host_mock","D"))]
out = dict(cells=cells, comparisons=comparisons, setup_processes=sum(map(len,setup.values())),
           setup_ms=sum(r["wall_ms"] for group in setup.values() for r in group),
           mcp_calls=sum(c["mcp_calls"] or 0 for c in cells.values()), mcp_handshakes=180,
           provider_calls=0, actual_tokens=None, billing=None)
with output.open("x", encoding="utf8") as f:
    json.dump(out,f,indent=2)
print(len(cells), out["mcp_calls"], out["setup_processes"], round(out["setup_ms"],1))
