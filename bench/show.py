"""Resumen de una corrida de la prueba repetible."""
import json, statistics as st, sys

r = json.load(open(sys.argv[1]))
if "error" in r:
    sys.exit(r["error"])
ms = lambda v: "-" if v is None else f"{v:.0f}"
for t in r["tasks"]:
    print(f"{'ok ' if t['pass'] else 'MAL'} {t['id']:20} 1ª {ms(t['first_action_ms']):>6}  total {ms(t['total_ms']):>6}  modelo {t['model_calls']}  {'; '.join(t['missing'])}")
rows = r["tasks"]
fast = [t for t in rows if t["model_calls"] == 0 and t["first_action_ms"] is not None]
slow = [t for t in rows if t["model_calls"] and t["first_action_ms"] is not None and all(s["name"] != "fast_path" or s["ms"] < 50 for s in t["spans"] or [])]
med = lambda v: "-" if not v else f"mediana {st.median(v):.0f}, peor {max(v):.0f} ({len(v)})"
spans = lambda n: [s["ms"] for t in rows for s in (t["spans"] or []) if s["name"] == n]
print(f"\nModelo {r['model']}: {r['pass']}/{r['total']}")
print("señal de entendido:", med(r["ack_ms"]))
print("primera acción, camino corto:", med([t["first_action_ms"] for t in fast]))
print("primera acción, con modelo:", med([t["first_action_ms"] for t in slow]))
for n in ("observe", "decide", "act", "settle"):
    print(f"{n}:", med(spans(n)))
print("total por tarea:", med([t["total_ms"] for t in rows if t["total_ms"]]))
