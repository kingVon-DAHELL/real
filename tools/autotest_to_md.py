"""Render logs/autotest/autotest_report.json as Markdown (steps, counters, per-segment frame times).

Usage: python3 tools/autotest_to_md.py <autotest_report.json>
"""

import json
import sys


def main():
    r = json.load(open(sys.argv[1]))
    out = []
    out.append(f"**Result: {'PASS' if r['ok'] else 'FAIL'}**. {len(r['steps_completed'])} steps completed, "
               f"{len(r['failures'])} failures, {r['total_seconds']:.0f} s wall time, window {r['window']}, "
               f"adapter `{r['adapter']}`.")
    out.append("")
    out.append("Steps completed, in order:")
    out.append("")
    for s in r["steps_completed"]:
        out.append(f"- {s}")
    for f in r["failures"]:
        out.append(f"- **FAILED:** {f}")
    out.append("")
    out.append("| Counter | Value |")
    out.append("|---|---:|")
    for k in ("hits_dealt", "hits_taken", "enemies_killed", "dummies_struck", "quest_mission", "quest_objective", "entity_count"):
        out.append(f"| {k} | {r[k]} |")
    out.append("")
    out.append("Frame times per segment (High preset, 1280x720, llvmpipe CPU rendering):")
    out.append("")
    out.append("| Segment | Frames | Avg FPS | Min FPS | Avg ms | p95 ms |")
    out.append("|---|---:|---:|---:|---:|---:|")
    for s in r["segments"]:
        out.append(f"| {s['name']} | {s['frames']} | {s['avg_fps']:.2f} | {s['min_fps']:.2f} | {s['avg_ms']:.0f} | {s['p95_ms']:.0f} |")
    out.append("")
    out.append(f"{len(r['screenshots'])} screenshots were saved (`logs/autotest/*.png`).")
    print("\n".join(out))


if __name__ == "__main__":
    main()
