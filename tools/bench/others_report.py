"""others.py's report: DIR/REPORT.md from a run's JSON files, the lab's and the internet's
tables, and each run's requests in order from the lab server's log (`others.py report DIR`,
`others.py timeline DIR`). `skip`: the runs that can't say anything, (scenario, client) -> why;
`scenarios`: every scenario's (name, title, ...).
"""

import json
from pathlib import Path


def report(out, skip, scenarios):
    out = Path(out)
    env = json.loads((out / "environment.json").read_text())
    lines = [f"# DDM vs other downloaders — {env['date']}", "",
             f"{env['cpu']}, {env['os']}. {env.get('server', 'real servers')}. {env.get('settings', '')}.", ""]
    lines += [f"- {k}: {v}" for k, v in env.get("clients", {}).items()]
    skipped = [f"- {k}: {v}" for k, v in env.get("skipped", {}).items()]
    if (out / "runs.json").exists():
        ran = {(r["scenario"], r["client"]) for r in json.loads((out / "runs.json").read_text())}
        scen = {s for s, _ in ran}
        who = {c for _, c in ran}
        skipped += [f"- {c} in {s}: {why}" for (s, c), why in skip.items()
                    if s in scen and c in who and (s, c) not in ran]
    if skipped:
        lines += ["", "Skipped:", "", *skipped]
    if (out / "runs.json").exists():
        lines += ["", *lab_table(out, scenarios)]
    if (out / "internet.json").exists():
        lines += ["", *internet_table(out)]
    (out / "REPORT.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))


def lab_table(out, scenarios):
    import statistics as st
    from collections import defaultdict
    runs = json.loads((out / "runs.json").read_text())
    log = []
    if (out / "server.jsonl").exists():
        log = [json.loads(x) for x in (out / "server.jsonl").read_text().splitlines() if x.strip()]
    by_name = defaultdict(list)
    for e in log:
        by_name[e["path"].rsplit("/", 1)[-1]].append(e)
    # Without the server's log (a published run keeps only runs.json), the phases worked out
    # before are kept.
    for r in runs if log else []:
        reqs = [e for n in r.get("names", [r["name"]]) for e in by_name.get(n, []) if e.get("method") == "GET"]
        cal = by_name.get("cal-" + r["name"], [])
        r["requests"] = len(reqs)
        r["connections"] = len({e["peer"] for e in reqs})
        r["sent_ratio"] = round(sum(e["bytes_sent"] for e in reqs) / r["expected_bytes"], 3) if reqs else None
        r["transfer_ms"] = r["startup_ms"] = None
        good = [e for e in reqs if e["status"] in (200, 206)]
        if good and cal and r["ok"]:
            off = r["cal_ms"] - cal[0]["t_start_ms"]
            first = min(e["t_start_ms"] for e in reqs) + off
            last = max(e["t_end_ms"] for e in good) + off
            r["startup_ms"] = round(first - r["t0_ms"], 1)
            r["transfer_ms"] = round(last - first, 1)
    if log:
        (out / "runs.json").write_text(json.dumps(runs, indent=1))
    clients = list(dict.fromkeys(r["client"] for r in runs))
    scen = list(dict.fromkeys(r["scenario"] for r in runs))
    titles = {s[0]: s[1] for s in scenarios}
    q = lambda x, p: st.quantiles(x, n=4)[p] if len(x) > 1 else x[0]  # noqa: E731

    def cell(xs):
        if not xs:
            return "—"
        return f"{st.median(xs):.0f} ({q(xs, 0):.0f}–{q(xs, 2):.0f})"

    head = "| scenario | " + " | ".join(f"{c} median ms (IQR)" for c in clients) + " | " + \
           " | ".join(f"{c} / DDM" for c in clients if c != "ddm") + " |"
    lines = ["## Lab server: end to end (command -> complete file)", "", head,
             "|" + "---|" * (1 + len(clients) + len([c for c in clients if c != "ddm"]))]
    phases = ["", "Phases (median ms): startup / transfer; connections, requests, bytes sent / file size", ""]
    for s in scen:
        meas = {c: [r for r in runs if r["scenario"] == s and r["client"] == c and not r["warmup"]] for c in clients}
        ok = {c: [r["e2e_ms"] for r in rs if r["ok"]] for c, rs in meas.items()}
        failed = {c: len(rs) - len(ok[c]) for c, rs in meas.items()}
        base = st.median(ok["ddm"]) if ok.get("ddm") else None
        ratios = []
        for c in clients:
            if c == "ddm":
                continue
            ratios.append(f"{st.median(ok[c]) / base:.2f}×" if base and ok[c] else "—")
        cells = [cell(ok[c]) + (f" ({failed[c]} failed)" if failed[c] else "") for c in clients]
        lines.append(f"| {titles.get(s, s)} | " + " | ".join(cells) + " | " + " | ".join(ratios) + " |")
        for c in clients:
            rs = [r for r in meas[c] if r["ok"]]
            med = lambda k: (lambda v: f"{st.median(v):.0f}" if v else "—")(  # noqa: E731
                [r[k] for r in rs if r.get(k) is not None])
            medf = lambda k: (lambda v: f"{st.median(v):.2f}" if v else "—")(  # noqa: E731
                [r[k] for r in rs if r.get(k) is not None])
            phases.append(f"- {s} {c}: {med('startup_ms')} / {med('transfer_ms')}; connections {med('connections')}, "
                          f"requests {med('requests')}, sent {medf('sent_ratio')}, CPU {med('cpu_ms')} ms, "
                          f"peak memory {med('peak_ws_mb')} MB")
    return lines + phases


def internet_table(out):
    import statistics as st
    res = json.loads((out / "internet.json").read_text())
    clients = list(dict.fromkeys(r["client"] for r in res))
    urls = list(dict.fromkeys(r["url"] for r in res))
    lines = ["## Real servers: average speed over the first seconds (MiB/s, median of rounds)", "",
             "| address | " + " | ".join(clients) + " |", "|" + "---|" * (1 + len(clients))]
    for u in urls:
        cells = []
        for c in clients:
            rs = [r for r in res if r["url"] == u and r["client"] == c]
            good = [r["mb_s"] for r in rs if r["ok"] or r["error"] == "stopped"]
            conns = [r["peak_connections"] for r in rs if r.get("peak_connections")]
            cells.append((f"{st.median(good):.2f}" if good else "failed")
                         + (f" ({max(conns)} conn.)" if conns else ""))
        lines.append(f"| {u} | " + " | ".join(cells) + " |")
    return lines


def timeline(out, flt, most):
    """Every download's requests as the lab server logged them (DIR/server.jsonl): when each began
    and ended (ms from the download's first), on which TCP connection (c0, c1, ... in the order
    they appeared; rN: its Nth request), the range asked, where the answer began, what it sent and
    how it ended."""
    from collections import OrderedDict
    by = OrderedDict()
    for line in (out / "server.jsonl").read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        e = json.loads(line)
        if "/cal-" in e["path"] or flt not in e["path"] + "?" + (e.get("query") or ""):
            continue
        by.setdefault(e["path"], []).append(e)
    for path, es in by.items():
        es.sort(key=lambda e: (e["t_start_ms"], e["req"]))
        t0 = es[0]["t_start_ms"]
        ports = []
        heads = {k: es[0].get(k) for k in ("user_agent", "accept_encoding", "referer", "cookie")}
        print(f"== {path}  requests {len(es)}, connections {len({e['peer'] for e in es})}, "
              f"{max(e['t_end_ms'] for e in es) - t0} ms; {heads}")
        for e in es[:most]:
            port = e["peer"].rsplit(":", 1)[1]
            if port not in ports:
                ports.append(port)
            link = ""
            for part in (e.get("query") or "").split("&"):
                if part.startswith(("link=", "expires=")):
                    link += " " + part
            print(f"  +{e['t_start_ms'] - t0:6d}..{e['t_end_ms'] - t0:6d}  c{ports.index(port):<3d}"
                  f" r{e['conn_req']:<2d} {e['method']:4s} {e['status']} {(e['range'] or '-'):30s}"
                  f" from {e['body_start']:>10d} sent {e['bytes_sent']:>10d} {e['outcome']}{link}"
                  + (f" if-range {e['if_range']}" if e.get("if_range") else ""))
        if len(es) > most:
            print(f"  ... {len(es) - most} more")
