"""Prueba de una página con miles de enlaces: 4.000 en una lista, el doble de lo que guarda una lectura.

Uso: python3 -I enlaces.py "<App>" [--bin RUTA] [--ventana ID]

Abre antes enlaces.html en esa app, como dice LEEME.md. `snapshot` debe entregar la parte que cabe,
en el orden de la página, decir cuántas referencias faltaron y dejar servibles las que sí dio; lo
que quedó fuera debe aparecer con `find`.
"""
import json
import subprocess
import sys
import time

APP = sys.argv[1]
BIN = sys.argv[sys.argv.index("--bin") + 1] if "--bin" in sys.argv else "agent-desktop"
DONDE = ["--app", APP] + (["--window-id", sys.argv[sys.argv.index("--ventana") + 1]] if "--ventana" in sys.argv else [])
bien = total = 0


def ad(*args):
    t = time.time()
    p = subprocess.run([BIN, *args], capture_output=True, text=True)
    try:
        d = json.loads(p.stdout)
    except ValueError:
        d = {"ok": False, "error": {"code": "SIN_JSON", "message": (p.stdout + p.stderr)[:200]}}
    d["_ms"] = round((time.time() - t) * 1000)
    d["_letras"] = len(p.stdout)
    return d


def paso(nombre, condicion, detalle=""):
    global bien, total
    total += 1
    bien += bool(condicion)
    print(f"  {'bien' if condicion else 'MAL '} {nombre}{'  ' + str(detalle) if detalle != '' else ''}")


def nodos(n):
    yield n
    for c in n.get("children") or []:
        yield from nodos(c)


def main():
    d = ad("snapshot", *DONDE, "--timeout-ms", "20000")
    datos = d.get("data") or {}
    limite = datos.get("ref_limit") or {}
    codigo = (d.get("error") or {}).get("code", "")
    paso("la página se lee", d.get("ok"), codigo or f"{d['_ms']} ms, {d['_letras']} letras")
    if not d.get("ok"):
        return
    arbol = list(nodos(datos["tree"]))
    numeros = [int(n["ref_id"].rsplit(":e", 1)[1]) for n in arbol if n.get("ref_id")]
    enlaces = [n for n in arbol if n["role"] == "link" and (n.get("name") or "").startswith("Enlace ")]
    paso("dice que falta una parte y cuánto", datos["complete"] is False and limite.get("refs_omitted", 0) > 0,
         f"{len(numeros)} referencias dadas, {limite.get('refs_omitted')} fuera")
    paso("va en orden y sin huecos", numeros == list(range(1, len(numeros) + 1)))
    paso("trae los primeros enlaces", [n["name"] for n in enlaces[:3]] == ["Enlace 1", "Enlace 2", "Enlace 3"])
    paso("avisa dónde se cortó", datos["tree"].get("subtree_truncated") is True)
    d = ad("click", enlaces[-1]["ref_id"]) if enlaces else {}
    paso("el último que dio sirve", d.get("ok"), f"{enlaces[-1]['name'] if enlaces else ''} {(d.get('error') or {}).get('code', '')}")
    d = ad("find", *DONDE, "--role", "link", "--name", "Enlace 3999", "--first", "--timeout-ms", "30000")
    ref = (((d.get("data") or {}).get("match") or {}).get("ref_id")
           or next((m.get("ref_id") for m in (d.get("data") or {}).get("matches") or []), None))
    paso("lo que quedó fuera se busca", ref, f"{d['_ms']} ms {(d.get('error') or {}).get('code', '')}")
    d = ad("click", ref, "--timeout-ms", "30000") if ref else {}
    paso("y se le puede hacer clic", d.get("ok"), (d.get("error") or {}).get("code", ""))


main()
print(f"  {bien} de {total}")
sys.exit(0 if total == 8 and bien == total else 1)
