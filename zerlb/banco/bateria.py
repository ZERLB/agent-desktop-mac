"""Batería de pruebas de agent-desktop con apps reales, sin quitarle la pantalla a nadie.

Abre Calculadora, TextEdit (con un documento propio de la prueba) y una ventana de Finder de
una carpeta temporal, todo en segundo plano, y prueba casi todos los comandos: leer, buscar,
hacer clic, escribir, teclas por app, esperar, ventanas (mover, cambiar tamaño, minimizar),
menús, lotes, sesiones, trazas y los errores que reciben los agentes. Cada paso comprueba el
efecto de verdad (lo que la app muestra después), no sólo el "ok" del comando, y revisa que la
app al frente no cambie: si una prueba le roba el frente a la persona, cuenta como falla.

No usa el modo físico (--headed), no toca archivos fuera de su carpeta temporal y cierra lo que
abrió. El portapapeles sólo se prueba con --portapapeles (lo guarda y lo devuelve al final).

Uso: python3 -I zerlb/banco/bateria.py [--bin RUTA] [--salida resultados.jsonl] [--portapapeles]
Sale con 0 si todo pasó, 1 si algo falló y 2 si no se pudo empezar (permisos, apps).
"""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import time

CALC = "Calculadora" if os.path.exists("/System/Applications/Calculator.app") else "Calculator"
TEXTO_UNICODE = "Prueba ñandú 😀 ok"


class Bateria:
    def __init__(self, binario, salida):
        self.bin = binario
        self.salida = salida
        self.resultados = []
        self.abiertas = []
        self.dir = tempfile.mkdtemp(prefix="agent-desktop-bateria-")

    def ad(self, *args, espera=30):
        t = time.time()
        try:
            p = subprocess.run([self.bin, *args], capture_output=True, text=True, timeout=espera)
            d = json.loads(p.stdout) if p.stdout.strip() else {"ok": False, "error": {"code": "SIN_JSON"}}
        except subprocess.TimeoutExpired:
            d = {"ok": False, "error": {"code": "SIN_RESPUESTA"}}
        except json.JSONDecodeError:
            d = {"ok": False, "error": {"code": "SIN_JSON"}}
        d["_ms"] = int((time.time() - t) * 1000)
        return d

    def paso(self, nombre, condicion, d=None, detalle=""):
        bien = bool(condicion)
        codigo = ((d or {}).get("error") or {}).get("code", "") if d else ""
        r = {"paso": nombre, "bien": bien, "ms": (d or {}).get("_ms"), "codigo": codigo, "detalle": detalle}
        self.resultados.append(r)
        print(("BIEN " if bien else "FALLA") + f"  {nombre}" + (f"  [{codigo}]" if codigo else "") +
              (f"  {detalle}" if detalle and not bien else ""))
        return bien

    def frente(self):
        asn = subprocess.run(["lsappinfo", "front"], capture_output=True, text=True).stdout.strip()
        info = subprocess.run(["lsappinfo", "info", "-only", "name", asn], capture_output=True, text=True).stdout
        return info.split("=")[-1].strip().strip('"')

    def ref(self, *args):
        d = self.ad("find", *args, "--first")
        m = (d.get("data") or {}).get("match") if d.get("ok") else None
        return (m or {}).get("ref_id") or "", d

    def textos(self, app, rol="statictext"):
        d = self.ad("find", "--app", app, "--role", rol, "--limit", "0")
        return [(m.get("value") or m.get("name") or "").replace("\u200e", "")
                for m in ((d.get("data") or {}).get("matches") or [])]

    def abrir(self, *open_args, app):
        corria = subprocess.run(["pgrep", "-x", app_proceso(app)], capture_output=True).returncode == 0
        subprocess.run(["open", "-g", *open_args], check=False)
        if not corria:
            self.abiertas.append(app)

    def lanzar(self, app):
        """Abre la app con `launch`, sin --activate, que la deja atrás. `open -g` no basta: la
        Calculadora se pone al frente sola al arrancar (21-dic-2026, macOS 26)."""
        corria = subprocess.run(["pgrep", "-x", app_proceso(app)], capture_output=True).returncode == 0
        d = self.ad("launch", app, espera=40)
        if not corria:
            self.abiertas.append(app)
        return d

    def cerrar_todo(self):
        for app in self.abiertas:
            self.ad("close-app", app, espera=20)
        shutil.rmtree(self.dir, ignore_errors=True)


def app_proceso(app):
    return {"Calculadora": "Calculator"}.get(app, app)


def generales(b):
    d = b.ad("version")
    b.paso("version responde", d.get("ok") and (d.get("data") or {}).get("version"), d)
    d = b.ad("permissions")
    ax = (((d.get("data") or {}).get("accessibility")) or {}).get("state")
    if not b.paso("permiso de accesibilidad", ax == "granted", d, f"estado {ax}"):
        return False
    oks = [b.ad("list-apps").get("ok") for _ in range(3)]
    b.paso("list-apps 3 de 3", all(oks), detalle=str(oks))
    d = b.ad("list-displays")
    b.paso("list-displays con pantalla", d.get("ok") and len(d.get("data") or []) >= 1, d)
    d = b.ad("skills", "list")
    b.paso("skills list", d.get("ok"), d)
    d = b.ad("find", "--app", "Finder", "--rol", "button")
    sug = ((d.get("error") or {}).get("suggestion") or "")
    b.paso("opción mal escrita: dice las opciones del comando", "takes:" in sug and "--role" in sug, d)
    d = b.ad("click", "")
    sug = ((d.get("error") or {}).get("suggestion") or "")
    b.paso("referencia vacía: lo explica", "empty" in sug, d)
    d = b.ad("snapshot", "--app", "App Que No Existe 123")
    b.paso("app inexistente: APP_NOT_FOUND", ((d.get("error") or {}).get("code")) == "APP_NOT_FOUND", d)
    d = b.ad("wait", "150")
    b.paso("wait 150 ms", d.get("ok"), d)
    return True


def calculadora(b):
    d = b.lanzar(CALC)
    b.paso("Calculadora: launch la abre", d.get("ok"), d)
    d = b.ad("wait", "--window", CALC, "--app", CALC, "--timeout", "8000")
    if not b.paso("Calculadora: ventana lista", d.get("ok"), d):
        return
    d = b.ad("snapshot", "--app", CALC, "-i", "--compact")
    b.paso("Calculadora: snapshot -i con botones", d.get("ok") and (d.get("data") or {}).get("ref_count", 0) >= 20, d)
    d = b.ad("find", "--app", CALC, "--role", "button", "--count")
    b.paso("Calculadora: find --count de botones", ((d.get("data") or {}).get("count") or 0) >= 18, d)
    for _ in range(2):
        b.ad("press", "--app", CALC, "escape")
    for tecla in ("Seven", "Multiply", "Eight", "Equals"):
        r, d = b.ref("--app", CALC, "--native-id", tecla)
        d = b.ad("click", r) if r else d
        b.paso(f"Calculadora: clic en {tecla}", r and d.get("ok"), d)
    b.paso("Calculadora: 7 × 8 = 56 en pantalla", "56" in b.textos(CALC), detalle=str(b.textos(CALC)))
    d = b.ad("wait", "--app", CALC, "--text", "56", "--timeout", "3000")
    b.paso("Calculadora: wait --text 56", d.get("ok") and (d.get("data") or {}).get("found"), d)
    for tecla in ("escape", "4", "2"):
        d = b.ad("press", "--app", CALC, tecla)
        b.paso(f"Calculadora: press --app {tecla}", d.get("ok"), d)
    time.sleep(0.3)
    b.paso("Calculadora: teclas 4 2 llegaron (42)", "42" in b.textos(CALC), detalle=str(b.textos(CALC)))
    r, d = b.ref("--app", CALC, "--native-id", "Seven")
    b.paso("Calculadora: find --native-id", r, d)
    for prop in ("role", "bounds", "states", "title"):
        d = b.ad("get", r, "--property", prop)
        b.paso(f"Calculadora: get {prop}", d.get("ok"), d)
    for estado in ("visible", "enabled"):
        d = b.ad("is", r, "--property", estado)
        b.paso(f"Calculadora: is {estado}", d.get("ok") and (d.get("data") or {}).get("result") is True, d)
    d = b.ad("snapshot", "--app", CALC, "--surface", "menubar", "--compact")
    b.paso("Calculadora: barra de menús", d.get("ok") and (d.get("data") or {}).get("ref_count", 0) >= 4, d)
    d = b.ad("list-surfaces", "--app", CALC)
    b.paso("Calculadora: list-surfaces", d.get("ok"), d)


def textedit(b):
    doc = os.path.join(b.dir, "bateria-documento.txt")
    with open(doc, "w", encoding="utf-8") as f:
        f.write("Documento de la batería\n")
    b.abrir("-a", "TextEdit", doc, app="TextEdit")
    d = b.ad("wait", "--window", "bateria-documento", "--app", "TextEdit", "--timeout", "10000")
    if not b.paso("TextEdit: wait --window por el título del documento", d.get("ok"), d):
        return
    d = b.ad("list-windows", "--app", "TextEdit")
    ventanas = [w for w in (d.get("data") or []) if "bateria-documento" in (w.get("title") or "")]
    b.paso("TextEdit: list-windows da el título del documento", len(ventanas) == 1, d,
           str([w.get("title") for w in d.get("data") or []]))
    if not ventanas:
        return
    win = ventanas[0]["id"]
    r, d = b.ref("--app", "TextEdit", "--window-id", win, "--role", "textarea")
    if not b.paso("TextEdit: encuentra el área de texto", r, d):
        return
    d = b.ad("get", r, "--property", "value")
    b.paso("TextEdit: get value lee el documento", "Documento de la batería" in str((d.get("data") or {}).get("value")), d)
    d = b.ad("set-value", r, "Uno")
    d2 = b.ad("get", r, "--property", "value")
    b.paso("TextEdit: set-value", d.get("ok") and (d2.get("data") or {}).get("value") == "Uno", d)
    d = b.ad("type", r, f" {TEXTO_UNICODE}")
    d2 = b.ad("get", r, "--property", "value")
    valor = str((d2.get("data") or {}).get("value"))
    b.paso("TextEdit: type con ñ, acento y emoji", d.get("ok") and TEXTO_UNICODE in valor, d, valor[:60])
    d = b.ad("clear", r)
    d2 = b.ad("get", r, "--property", "value")
    b.paso("TextEdit: clear deja vacío", d.get("ok") and not (d2.get("data") or {}).get("value"), d)
    b.ad("set-value", r, "Documento de la batería")
    d = b.ad("snapshot", "--app", "TextEdit", "--window-id", win, "-i", "--compact")
    sid = (d.get("data") or {}).get("snapshot_id") or ""
    b.ad("set-value", r, "Cambio para el diff")
    d = b.ad("snapshot", "--app", "TextEdit", "--window-id", win, "-i", "--compact", "--diff", sid)
    b.paso("TextEdit: snapshot --diff", d.get("ok") and "diff" in json.dumps(d.get("data")), d)
    d = b.ad("snapshot", "--app", "TextEdit", "--surface", "menubar", "--compact")
    b.paso("TextEdit: barra de menús", d.get("ok") and (d.get("data") or {}).get("ref_count", 0) >= 6, d)
    lote = json.dumps([{"command": "list-windows", "args": {"app": "TextEdit"}},
                       {"command": "find", "args": {"app": "TextEdit", "role": "textarea", "count": True}}])
    d = b.ad("batch", lote)
    b.paso("TextEdit: batch de 2 comandos", d.get("ok"), d)
    ventana(b, win)


def medidas(b, win, medida, esperado):
    """La posición y el tamaño de la ventana; macOS tarda a veces unas décimas en publicar un cambio."""
    limite = time.time() + 1
    while True:
        d = b.ad("list-windows", "--app", "TextEdit")
        ahora = next((v.get("bounds") for v in d.get("data") or [] if v["id"] == win), None) or {}
        if abs(ahora.get(medida, 0) - esperado) <= 2 or time.time() > limite:
            return ahora
        time.sleep(0.1)


def ventana(b, win):
    d = b.ad("list-windows", "--app", "TextEdit")
    antes = next((w.get("bounds") for w in d.get("data") or [] if w["id"] == win), None)
    if not b.paso("ventana: lee posición y tamaño", antes, d):
        return
    x, y = int(antes["x"]) + 30, int(antes["y"]) + 20
    d = b.ad("move-window", "--app", "TextEdit", "--window-id", win, "--x", str(x), "--y", str(y))
    ahora = medidas(b, win, "x", x)
    b.paso("ventana: move-window la mueve", d.get("ok") and abs(ahora.get("x", 0) - x) <= 2, d, str(ahora))
    w, h = int(antes["width"]) - 40, int(antes["height"]) - 30
    d = b.ad("resize-window", "--app", "TextEdit", "--window-id", win, "--width", str(w), "--height", str(h))
    ahora = medidas(b, win, "width", w)
    b.paso("ventana: resize-window cambia el tamaño", d.get("ok") and abs(ahora.get("width", 0) - w) <= 2, d, str(ahora))
    d = b.ad("minimize", "--app", "TextEdit", "--window-id", win)
    d2 = b.ad("list-windows", "--app", "TextEdit")
    minimizada = next((v.get("minimized") for v in d2.get("data") or [] if v["id"] == win), None)
    b.paso("ventana: minimize la minimiza", d.get("ok") and minimizada is True, d)
    d = b.ad("restore", "--app", "TextEdit", "--window-id", win)
    b.paso("ventana: restore sin pantalla lo niega (sube la ventana)",
           ((d.get("error") or {}).get("code")) == "POLICY_DENIED", d)
    d, sigue = cerrar_ventana(b, "TextEdit", win)
    b.paso("ventana: se cierra con su botón aunque esté minimizada", d.get("ok") and not sigue, d)


def cerrar_ventana(b, app, win):
    """Cierra una ventana con su propio botón de cerrar, que funciona aunque esté minimizada (ahí
    `press --window-id` se niega). `press --app` con cmd+w, sin `--window-id`, puede cerrar otra
    ventana de la app, incluso una de la persona."""
    cerrar, d = b.ref("--app", app, "--window-id", win, "--role", "button", "--name", "Close")
    d = b.ad("click", cerrar) if cerrar else d
    time.sleep(0.5)
    d2 = b.ad("list-windows", "--app", app)
    return d, any(v["id"] == win for v in d2.get("data") or [])


def finder(b):
    carpeta = os.path.join(b.dir, "carpeta-bateria")
    os.makedirs(carpeta, exist_ok=True)
    for n in ("uno.txt", "dos.txt", "tres.txt"):
        open(os.path.join(carpeta, n), "w").close()
    subprocess.run(["open", "-g", carpeta], check=False)
    d = b.ad("wait", "--window", "carpeta-bateria", "--app", "Finder", "--timeout", "8000")
    b.paso("Finder: wait --window por el nombre de la carpeta", d.get("ok"), d)
    win = ((d.get("data") or {}).get("window") or {}).get("id")
    if win:
        d = b.ad("find", "--app", "Finder", "--window-id", win, "--text", "dos.txt", "--count")
        b.paso("Finder: encuentra un archivo de la carpeta", ((d.get("data") or {}).get("count") or 0) >= 1, d)
        otras = [v["id"] for v in b.ad("list-windows", "--app", "Finder").get("data") or [] if v["id"] != win]
        d, sigue = cerrar_ventana(b, "Finder", win)
        quedan = [v["id"] for v in b.ad("list-windows", "--app", "Finder").get("data") or []]
        b.paso("Finder: cierra sólo su ventana, las demás siguen", d.get("ok") and not sigue and
               all(o in quedan for o in otras), d, f"otras {otras}, quedan {quedan}")


def sesiones(b):
    d = b.ad("session", "start")
    sid = ((d.get("data") or {}).get("session") or {}).get("id") or (d.get("data") or {}).get("session_id")
    b.paso("session start", d.get("ok") and sid, d)
    if sid:
        d = b.ad("--session", sid, "list-windows", "--app", CALC)
        b.paso("comando dentro de la sesión", d.get("ok"), d)
        d = b.ad("session", "end", sid)
        b.paso("session end", d.get("ok"), d)
    traza = os.path.join(b.dir, "traza.jsonl")
    d = b.ad("--trace", traza, "list-windows", "--app", CALC)
    b.paso("--trace escribe la traza", d.get("ok") and os.path.exists(traza) and os.path.getsize(traza) > 0, d)


def portapapeles(b):
    antes = subprocess.run(["pbpaste"], capture_output=True).stdout
    try:
        d = b.ad("clipboard-set", "batería ñ 😀")
        d2 = b.ad("clipboard-get")
        b.paso("portapapeles: set y get", d.get("ok") and "batería ñ 😀" in json.dumps(d2.get("data"), ensure_ascii=False), d2)
    finally:
        subprocess.run(["pbcopy"], input=antes, check=False)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--bin", default=shutil.which("agent-desktop") or "agent-desktop")
    p.add_argument("--salida", default="")
    p.add_argument("--portapapeles", action="store_true")
    a = p.parse_args()
    b = Bateria(os.path.abspath(a.bin) if os.path.exists(a.bin) else a.bin, a.salida)
    frente_inicial = b.frente()
    print(f"Binario: {b.bin}\nAl frente al empezar: {frente_inicial}\n")
    try:
        if not generales(b):
            return 2
        for grupo in (calculadora, textedit, finder, sesiones):
            grupo(b)
            b.paso(f"{grupo.__name__}: la app al frente no cambió", b.frente() == frente_inicial,
                   detalle=f"al frente: {b.frente()}")
        if a.portapapeles:
            portapapeles(b)
    finally:
        b.cerrar_todo()
    total, bien = len(b.resultados), sum(r["bien"] for r in b.resultados)
    print(f"\n{bien} de {total} pasos bien")
    if a.salida:
        with open(a.salida, "w", encoding="utf-8") as f:
            for r in b.resultados:
                f.write(json.dumps(r, ensure_ascii=False) + "\n")
    return 0 if bien == total else 1


if __name__ == "__main__":
    raise SystemExit(main())
