"""Prueba zerlb/install.sh con un servidor local, sin tocar la carpeta de programas de la persona.

Uso: python3 -I prueba_install.py CARPETA_DEL_PAQUETE

La carpeta es la que deja empaquetar.sh. Instala en carpetas temporales y comprueba: que instala los
dos programas y corren, que otra corrida los actualiza sin dejar restos, que un paquete que no
corresponde a su suma no instala nada y que lo que ya estaba queda intacto, y que un nombre de
carpeta con espacios sirve.
"""
import functools
import http.server
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import threading

PAQUETE = "agent-desktop-mac-arm64.tar.gz"
PROGRAMAS = ["agent-desktop", "agent-desktop-macos-helper"]
INSTALADOR = pathlib.Path(__file__).resolve().parent.parent / "install.sh"
bien = total = 0


class Callado(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def paso(nombre, condicion, detalle=""):
    global bien, total
    total += 1
    bien += bool(condicion)
    print(f"  {'bien' if condicion else 'MAL '} {nombre}{'  ' + str(detalle) if detalle else ''}")


def servir(carpeta):
    servidor = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Callado, directory=str(carpeta)))
    threading.Thread(target=servidor.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{servidor.server_port}"


def instalar(base, destino, casa):
    entorno = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": str(casa), "AGENT_DESKTOP_BASE_URL": base}
    if destino:
        entorno["AGENT_DESKTOP_DIR"] = str(destino)
    with open(INSTALADOR, "rb") as guion:
        return subprocess.run(["/bin/sh"], stdin=guion, capture_output=True, text=True, env=entorno)


def main():
    origen = pathlib.Path(sys.argv[1])
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp).resolve()
        casa = tmp / "casa"
        casa.mkdir()
        base = servir(origen)

        r = instalar(base, None, casa)
        destino = casa / ".local/bin"
        corre = subprocess.run([destino / "agent-desktop", "version"], capture_output=True, text=True).stdout if r.returncode == 0 else ""
        paso("instala en ~/.local/bin y corre", '"ok":true' in corre, r.stderr.strip())
        paso("dice qué versión quedó y dónde", re.search(rf"^Installed agent-desktop \d+\.\d+\.\d+ in {re.escape(str(destino))}$", r.stdout, re.M))
        paso("quedan sólo los dos programas", destino.is_dir() and sorted(os.listdir(destino)) == PROGRAMAS)
        paso("dice cómo seguir", "permissions --guide" in r.stdout and "PATH" in r.stdout)

        otra = tmp / "carpeta con espacios"
        paso("sirve una carpeta con espacios", instalar(base, otra, casa).returncode == 0 and sorted(os.listdir(otra)) == PROGRAMAS)

        (destino / "agent-desktop").write_text("viejo")
        r = instalar(base, None, casa)
        paso("otra corrida lo actualiza", r.returncode == 0 and (destino / "agent-desktop").stat().st_size > 1_000_000
             and sorted(os.listdir(destino)) == PROGRAMAS)

        rota = tmp / "rota"
        rota.mkdir()
        shutil.copy(origen / f"{PAQUETE}.sha256", rota)
        (rota / PAQUETE).write_bytes((origen / PAQUETE).read_bytes() + b"x")
        antes = (destino / "agent-desktop").stat().st_mtime_ns
        r = instalar(servir(rota), None, casa)
        paso("con otra suma no instala nada", r.returncode != 0 and "checksum" in r.stderr
             and (destino / "agent-desktop").stat().st_mtime_ns == antes, r.stderr.strip())

        vacia = tmp / "vacia"
        vacia.mkdir()
        nueva = tmp / "nueva"
        r = instalar(servir(vacia), nueva, casa)
        paso("sin paquete lo dice y no crea la carpeta", r.returncode != 0 and "could not download" in r.stderr and not nueva.exists())


main()
print(f"  {bien} de {total}")
sys.exit(0 if bien == total else 1)
