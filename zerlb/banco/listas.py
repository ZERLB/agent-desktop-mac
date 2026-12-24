"""Prueba de `select` en siete clases de lista de página web y de una tabla de 300 renglones.

Uso: python3 -I listas.py "<App>" [--bin RUTA] [--ventana ID]

Abre antes listas.html recién cargada en esa app, como dice LEEME.md. En cada lista elige
«Perú» y comprueba lo que recibió la página, no lo que se ve en el campo; la que no tiene lista
sólo recibe el texto. Una opción que la lista no ofrece («Narnia») debe responder
`option_not_offered`; las listas que se abren como menú, además, en menos de 3 s y con el nombre de
las opciones que sí tienen. En la tabla, cada botón debe salir una sola vez y el clic debe caer en
su renglón.
"""
import json
import subprocess
import sys
import time

APP = sys.argv[1]
BIN = sys.argv[sys.argv.index("--bin") + 1] if "--bin" in sys.argv else "agent-desktop"
DONDE = ["--app", APP] + (["--window-id", sys.argv[sys.argv.index("--ventana") + 1]] if "--ventana" in sys.argv else [])
LISTAS = ["Abre al enfocar", "Abre al hacer clic", "Filtra al escribir", "Datalist nativo",
          "Select nativo", "Botón con lista", "Sin lista"]
SIN_ESA = ["Abre al enfocar", "Select nativo", "Botón con lista"]
CON_MENU = SIN_ESA[1:]


def ad(*args):
    p = subprocess.run([BIN, *args], capture_output=True, text=True)
    try:
        return json.loads(p.stdout)
    except ValueError:
        return {"ok": False, "error": {"code": "SIN_JSON", "message": (p.stdout + p.stderr)[:200]}}


def buscar(rol, nombre):
    d = ad("find", *DONDE, "--role", rol, "--name", nombre, "--exact", "--limit", "0")
    return [m["ref_id"] for m in (d.get("data") or {}).get("matches") or [] if m.get("ref_id")]


def textos():
    d = ad("snapshot", *DONDE, "--timeout-ms", "10000")
    hallados = []

    def rec(n):
        hallados.append(str(n.get("name") or n.get("value") or ""))
        for c in n.get("children") or []:
            rec(c)

    if d.get("ok"):
        rec(d["data"]["tree"])
    return hallados


def recibido(nombre):
    """Lo que dice la salida que sigue a esa lista en la página."""
    vistos = textos()
    desde = max((i for i, t in enumerate(vistos) if t == nombre), default=len(vistos))
    return next((t for t in vistos[desde:] if t.split(" ")[0] in ("nada", "elegido", "cambio")), "?")


def esperar_pagina():
    """Un navegador publica la página unos segundos después de cargarla: sin esto, todo sale «sin referencia»."""
    limite = time.time() + 30
    while time.time() < limite and not buscar("button", "Editar 300"):
        time.sleep(0.5)


def main():
    bien = 0
    esperar_pagina()
    for nombre, opcion in [(n, "Narnia") for n in SIN_ESA] + [(n, "Perú") for n in LISTAS]:
        refs = [r for rol in ("combobox", "textfield", "popupbutton") for r in buscar(rol, nombre)]
        inicio = time.time()
        d = ad("select", refs[0], opcion) if refs else {"error": {"code": "SIN_REF"}}
        ms = round((time.time() - inicio) * 1000)
        time.sleep(0.3)
        pagina = recibido(nombre)
        detalles = (d.get("error") or {}).get("details") or {}
        clase = detalles.get("kind")
        if opcion == "Narnia":
            paso = not d.get("ok") and clase == "option_not_offered" and pagina == "nada"
            if nombre in CON_MENU:
                paso = paso and ms < 3000 and detalles.get("option_names") == ["México", "Perú", "Chile"]
        elif nombre == "Sin lista":
            paso = bool(d.get("ok")) and pagina == "nada"
        else:
            paso = bool(d.get("ok")) and pagina.endswith("Perú")
        bien += paso
        respuesta = "ok" if d.get("ok") else clase or (d.get("error") or {}).get("code")
        print(f"  {'bien' if paso else 'MAL '} {nombre:20} {opcion:7} {ms:5} ms  respuesta: {respuesta}  página: {pagina}")

    refs = buscar("button", "Editar 250")
    d = ad("click", refs[0]) if refs else {}
    time.sleep(0.3)
    paso = len(refs) == 1 and bool(d.get("ok")) and "renglón 250" in textos()
    bien += paso
    print(f"  {'bien' if paso else 'MAL '} Tabla de 300: el botón salió {len(refs)} vez/veces y el clic cayó en "
          f"{'su renglón' if paso else 'otro lado'}")
    total = len(LISTAS) + len(SIN_ESA) + 1
    print(f"  {bien} de {total}")
    sys.exit(0 if bien == total else 1)


main()
