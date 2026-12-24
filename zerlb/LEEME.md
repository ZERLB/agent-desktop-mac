# agent-desktop para Mac · copia de ZERLB

[In English](README.md)

Esta es la versión **para Mac** de [vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop), la herramienta que deja que un agente de IA lea y maneje las apps de escritorio por la accesibilidad del sistema. La mantenemos para arreglar lo que falla en el uso real (sobre todo macOS en español, macOS 26 y páginas web) y para recibir cada versión nueva del original.

Se compila, se prueba y se usa en macOS (Apple Silicon). El código de Windows y Linux del original se conserva sin cambios, sólo para poder juntar cada versión nueva de Vercel sin conflictos; esta copia no lo prueba ni lo da por bueno.

Todo lo demás es igual que en el original: mismos comandos, mismo JSON, misma licencia (Apache-2.0). Lo propio de esta copia vive en esta carpeta `zerlb/` y en los commits que se listan abajo.

## Qué arregla esta copia

Cada arreglo salió de una prueba real en una Mac con macOS 26 en español, y tiene su commit, su prueba automática y su prueba con la app de verdad.

| Falla en el original | Qué pasaba | Arreglo |
| --- | --- | --- |
| Centro de notificaciones en una Mac que no está en inglés | `list-notifications --headed` y `dismiss-notification` buscaban el reloj de la barra de menú por su nombre en inglés, «Clock», y fallaban con el error -1719 de System Events | Se busca por su identificador, `com.apple.menuextra.clock`, igual en todos los idiomas |
| Descartar notificaciones en macOS 26 | El botón de cerrar ahora es una acción interna con nombre en el idioma del sistema («Cerrar»); fallaban los cuatro métodos | Se usa esa acción, reconociendo «Close», «Cerrar», «Fermer» y otros, y nunca «Borrar todo» |
| `minimize` y `restore` | Respondían `TIMEOUT` aunque la ventana sí se minimizaba, porque leían el estado en plena animación | La lectura «ocupado» se repite hasta el límite de tiempo |
| `select` en una página web | En Chrome, Edge y Electron abría el menú del clic derecho, esperaba 5 s y lo dejaba abierto. En las listas que dibuja la página, a veces escribía el texto en el campo y respondía «entregado» sin haber elegido nada (3 de 7 clases de lista) | La lista se abre como la página lo espera (con el foco, con un clic o al escribir) y se elige la opción. Si la lista no la ofrece, responde `option_not_offered` con los nombres de las que sí tiene (`option_names`) |
| `select` en una lista nativa (`<select>`) con una opción que no existe | En Chrome esperaba 5 s, respondía `TIMEOUT` y dejaba el menú abierto encima de todas las ventanas. Chromium publica esa lista dos veces, dentro de la página y en la pantalla, y se cerraba la que no era | Se lee y se cierra la que está en la pantalla: en unos 2 s responde `option_not_offered` con las opciones que sí hay, y el menú queda cerrado |
| `type` y `set-value` en una página web | Safari y Chrome aceptaban el texto y lo borraban; el campo quedaba vacío | El campo se enfoca dentro de su app (sin pasarla al frente) y, si hace falta, el texto se mete en la posición del cursor |
| `type` en editores web (chats, documentos) | En Edge, Chrome y Safari, un editor `contenteditable` como los de los chats web o el cuerpo de un documento no recibía el texto: `type` decía «entregado» y la página no se enteraba, o lo borraba al instante (en el uso real, `ACTION_FAILED`) | El texto llega como teclas dirigidas sólo al proceso de esa app, sin pasarla al frente ni mover el puntero, de una en una: Chromium descarta en segundo plano las teclas que traen más de un carácter. Cada salto de línea va como Shift+Enter, así que en un chat agrega una línea en vez de enviar; para enviar, `press --app App return` |
| Referencias escritas en zsh | `"@$SNAP:e5"` llegaba como `@5`, porque zsh lee `:e` como modificador de la variable, y el error sólo pedía la forma completa | El error explica la causa y da la forma con llaves, `"@${SNAP}:e5"`; la guía para agentes también lo dice |
| `--app` con el nombre en inglés | En una Mac en español, `--app Calculator` respondía `APP_NOT_FOUND` porque la app se llama «Calculadora» | Desde la 1.1.0 lo arregla también el original (nombre del ejecutable, sólo si ninguna app abierta tiene ese nombre visible), y esta copia usa ya esa versión |
| `launch` con el nombre en español | `launch Calculadora` respondía `APP_NOT_FOUND` y sólo `launch Calculator` abría la app, aunque `list-apps` y `--app` la llaman «Calculadora» | Si el nombre no es el del archivo de la app, se busca entre los nombres traducidos de cada app (los del idioma del usuario), sin importar mayúsculas ni acentos: «Calculadora», «configuracion del sistema», «Vista Previa». Desde diciembre de 2026 lo trae también el original (su #800 incluyó nuestra propuesta #725) |
| Botones de las notificaciones | La lista no mostraba ninguna acción y `notification-action` no encontraba «Responder» ni «Archivar», que en macOS 26 son acciones internas | La lista muestra las acciones internas (menos las de cerrar) y `notification-action` las ejecuta |
| `type` en buscadores nativos | En Ajustes o Mensajes, `type` respondía `POLICY_DENIED`, o aceptaba el texto y lo descartaba si el campo no tenía el foco | En un campo de una sola línea sin foco, el texto se agrega al final del valor; con foco se sigue escribiendo en el cursor. Nunca en áreas de texto de varias líneas, para no perder su formato |
| Búsquedas con acentos | `find --name "Sin título"` no encontraba el título de TextEdit (macOS lo entrega con el acento separado), y «Bateria» no encontraba «Batería» | Las búsquedas comparan sin acentos y aceptan las dos formas de escribirlos. Desde diciembre de 2026 lo trae también el original (su #803 incluyó nuestra propuesta #726) |
| `scroll` en una página web | En Edge, Chrome y Electron respondía `ACTION_NOT_SUPPORTED` («Scroll is not available») con cualquier elemento de la página: sólo el contenedor anuncia el desplazamiento, no recibe ref y en Chromium no tiene barras ni acciones | Un elemento que se puede traer a la vista desplaza su contenedor: por las barras si las tiene y, si no, con una flecha por unidad enviada al proceso de la app, sólo si su ventana es la activa de esa app (si no, no manda nada y sugiere `scroll-to`) |
| Choque de ventanas de la misma app | Con `--app` y sin `--window-id`, el agente tomaba la ventana enfocada: si la persona ponía otra ventana de la misma app al frente, el agente se pasaba a la suya; con varias ventanas y ninguna enfocada respondía `AMBIGUOUS_TARGET` | Ventana fija: `snapshot`, `find` y `screenshot` siguen en la ventana del último snapshot de ese agente mientras exista; el snapshot lo avisa en `data.window_affinity` |
| Títulos de ventana sin el permiso de Grabación de pantalla | Sin ese permiso, macOS no da el título de las ventanas y `list-windows` las llamaba a todas como la app («Finder», «TextEdit»): `wait --window documento` nunca encontraba la ventana y el agente no sabía cuál era la suya | Si macOS omite el título, se toma el de accesibilidad de cada ventana, que no pide ese permiso: `list-windows`, `snapshot` y `wait --window` ya ven «documento.txt» o el nombre de la carpeta, igual de rápido |
| Chrome o Edge recién abiertos en segundo plano | Con un perfil nuevo, `snapshot` daba sólo el marco y las pestañas (13 a 16 elementos) y nunca la página, porque la barra de pestañas contaba como prueba de que la app ya mostraba su contenido y no se le pedía encender su accesibilidad | La parte desplazable de la barra de pestañas ya no cuenta como contenido: Chrome o Edge encienden su accesibilidad y la página aparece entera en unos 3 s, sin pasar al frente |
| Opción mal escrita | `find --rol button` o `mouse-wheel --direction` respondían sólo «unexpected argument» y el agente volvía a adivinar | El error lista las opciones que sí lleva ese comando, con sus valores: «`find` takes: --app <APP>, --role <ROLE>…» |
| Referencia mal formada | `click "$REF"` con la variable vacía (porque el `find` o el `jq` que la llenaba no encontró nada), `click "Guardar"` (el nombre del botón en vez de su referencia), una referencia sin su `@`, dos referencias en el mismo valor o una con un salto de línea al final recibían todas la misma explicación de cómo se escribe una referencia | El error dice qué tiene mal y cómo pasarla: que la variable quedó vacía y hay que revisar el paso que la llenaba, que primero se busque el elemento con `find`, la referencia ya con su `@`, una sola de las referencias o la referencia sin espacios |
| Páginas largas: `snapshot` | Si leer la página tomaba más que el plazo (3 s), `snapshot` respondía `TIMEOUT` y tiraba lo ya leído | Entrega la parte leída con `complete:false`, como dice su contrato. En una página de 12.000 líneas: de nada a unos 7.000 elementos en 3 s |
| Listas muy largas: `find` | De cada lista sólo se leían 4.096 elementos; lo que estaba después no se encontraba, ni con más tiempo | Se leen hasta 16.384. El botón al final de 12.000 líneas aparece en unos 9 s con `--timeout-ms 20000` |
| Páginas con miles de enlaces: `snapshot` | Las referencias de una lectura caben en 1 MB. Si la página tenía más, `snapshot` respondía `TREE_TOO_LARGE` y no entregaba nada | Entrega en orden la parte que cabe (unos 1.900 enlaces), con referencias que sirven, `complete:false` y `data.ref_limit`, que dice cuántas quedaron fuera y cómo llegar a ellas |
| `wait --text` en páginas con miles de enlaces | El texto aparecía, pero la orden fallaba al guardar las referencias de toda la página | Responde con el texto encontrado y guarda sólo su referencia |
| Listas largas de una app: `find` | Leía todos los renglones, y cada uno que no se ve tarda. En una carpeta de 1.500 archivos en Finder, o en el Monitor de Actividad, se acababa el tiempo y respondía `TIMEOUT` aunque lo buscado estuviera a la vista | Empieza por lo que se ve y contesta en 0,1 a 0,3 s; `rows_not_searched` dice cuántos renglones faltaron. Con más tiempo los lee todos (1.500 en 9 a 22 s, según lo ocupada que esté la Mac) |
| Apps que rehacen su lista sin parar | El Monitor de Actividad cambia sus renglones mientras se leen: unas 2 de cada 100 lecturas salían con renglones de menos y sin avisar | La lectura se repite sola. En 454 lecturas de prueba, ninguna salió corta. Si la app no deja, lo dice en `changed_while_reading` |
| Tablas de páginas web | El navegador publica cada celda dos veces, por renglón y por columna: cada botón salía repetido, la lectura pesaba el doble, `find` respondía `STALE_REF` con un botón dentro de un renglón y una tabla de 300 renglones no se podía leer (`TREE_TOO_LARGE`) | Cada celda sale una vez, dentro de su renglón, y `find` da un botón por renglón. La tabla de 100 renglones: de 235.000 a 114.000 letras y de 0,7 a 0,4 s |
| Botón «Copiar» de una página en segundo plano | El navegador niega el portapapeles a una página sin foco: el clic respondía bien y no se copiaba nada | La app se mantiene despierta durante el clic en los botones de copiar |
| `collapsed` en casi todo | Chromium contesta «no expandido» en todos sus elementos y cada botón o texto salía como `collapsed` | Sólo lo llevan los elementos que sí se pueden abrir |
| Texto de `snapshot --text` | Repetía nombres y descripciones, y no decía los errores de un formulario | Una línea por elemento, sin repeticiones y con sus errores, ayudas y listas abiertas: en la página de prueba, de 7.961 a 1.920 letras |
| De la imagen al elemento | La captura de una ventana traía la sombra, así que un punto de la imagen no era el de la ventana | La captura mide lo mismo que la ventana y trae sus medidas; `element-at --window-xy X,Y` da la referencia de lo que hay en ese punto |
| Guardar con una ruta que empieza en `../` | La ruta se rechazaba | Se acepta |

**Propuestas al original.** Lo que le sirve a cualquiera se le propone a Vercel, un arreglo por propuesta. Ya están en el original el nombre traducido en `launch` y las búsquedas sin acentos (sus #800 y #803, con crédito de coautor). En revisión desde el 21-dic-2026: los títulos de ventana sin Grabación de pantalla ([#1024](https://github.com/vercel-labs/agent-desktop/pull/1024)), Chrome o Edge recién abiertos en segundo plano ([#1025](https://github.com/vercel-labs/agent-desktop/pull/1025)), la opción mal escrita ([#1026](https://github.com/vercel-labs/agent-desktop/pull/1026)) y la referencia mal formada ([#1027](https://github.com/vercel-labs/agent-desktop/pull/1027)). Desde el 23-dic-2026: cada celda de una tabla web una sola vez ([#1071](https://github.com/vercel-labs/agent-desktop/pull/1071)), el renglón que se trae a la vista, confirmado por el nombre que le dan sus celdas ([#1072](https://github.com/vercel-labs/agent-desktop/pull/1072)), `collapsed` sólo en lo que se puede abrir ([#1073](https://github.com/vercel-labs/agent-desktop/pull/1073)) y las rutas que empiezan en `../` ([#1074](https://github.com/vercel-labs/agent-desktop/pull/1074)).

**Propuestas de otras personas que ya usa esta copia.** El 23-dic-2026 se revisaron una por una las 105 propuestas abiertas en el original y se juntaron las 36 que sirven en una Mac, con el nombre de quien las hizo en el historial: [element-at](https://github.com/vercel-labs/agent-desktop/pull/967), del punto en la pantalla a la referencia (#965, #967); texto compacto del snapshot (#1010, #1021, #1022); relaciones entre elementos, como el error de un campo (#1028 a #1033, #1001); estilos del texto (#1066 a #1069); listas de páginas web (#994, #949); permisos en macOS 27.3 (#1002 a #1007); puntero más fiel, que se tapa con las ventanas de enfrente (#716, #717, #718, #968); atajos de teclado de los menús (#1011); lectura de ventanas más rápida (#972); y arreglos de seguridad, memoria y documentación (#379, #633, #822, #978, #982, #983). Las demás son de Windows o Linux, repiten algo que ya está o cambian las pruebas por otras.

**Archivos cambiados respecto del original.** Al 24-dic-2026 son 454: los propios, casi todos en `crates/macos/` y `crates/core/`, los de las propuestas juntadas y esta carpeta. La lista al día: [comparación en GitHub](https://github.com/vercel-labs/agent-desktop/compare/main...ZERLB:agent-desktop-mac:main) o `git diff --stat upstream/main`. Con el historial de Git, es el aviso de cambios que pide la licencia Apache-2.0.

## Banco de pruebas web

`zerlb/banco/` tiene una página con un formulario (texto, correo, lista, casilla, opciones, área de texto), una ventanita y una lista larga, y `recorrido.py`, que la llena y la comprueba paso a paso, primero sin tocar el mouse ni el teclado.

```sh
cd zerlb/banco && python3 -m http.server 8799 --bind 127.0.0.1 &
open -a Safari http://127.0.0.1:8799/          # o Edge, Chrome, cualquier navegador
python3 zerlb/banco/recorrido.py Safari --bin target/release/agent-desktop
```

`editores.html` y `editores.py` prueban `type` en cuatro campos como los de las apps web: un editor `contenteditable` simple, uno controlado por la página (como Lexical, ProseMirror o Draft.js, que descartan lo que no llega como evento), un campo de texto controlado (como en React) y un chat donde Enter envía y Shift+Enter agrega una línea (como Slack o WhatsApp Web). La página anota lo que de verdad recibió, no sólo lo que se ve:

```sh
open -a Safari http://127.0.0.1:8799/editores.html
python3 -I zerlb/banco/editores.py Safari --bin target/release/agent-desktop
```

Resultado del 3-nov-2026: con la 1.1.0 y los arreglos anteriores, en Chrome for Testing `type` respondía bien en los tres pero la página no recibía nada en el editor simple y borraba el texto del controlado; con esta copia, los tres reciben «Hola, ¿qué tal? ñ 😀» en Chrome for Testing (ventana abierta detrás de otras, sin pasar al frente), en Microsoft Edge (instancia aparte con perfil de prueba) y en Safari, con el texto al final del campo y `delivered_verified` (10 de 10 seguidos en el editor controlado). El banco de formularios sigue en 12 de 12 en los tres.

`zerlb/banco/controles.html` y `controles.py` prueban tres controles que fallaron en paneles web reales: una lista desplegable hecha por la página (`select`), un botón que copia al portapapeles (`click`) y un deslizador (`set-value`). Guarda el portapapeles antes y lo devuelve al final.

```sh
open -g -a "Google Chrome for Testing" http://127.0.0.1:8799/controles.html
python3 -I zerlb/banco/controles.py "Google Chrome for Testing" --bin target/release/agent-desktop
```

Resultado del 20-nov-2026 en Chrome for Testing, con la ventana atrás: la versión anterior, 1 de 3 (`select` daba `TIMEOUT` a los 5 s y `set-value` no movía el deslizador); con esta copia, 3 de 3.

`zerlb/banco/listas.html` y `listas.py` prueban `select` en siete clases de lista y una tabla de 300 renglones. Comprueban lo que recibió la página, no lo que se ve en el campo, y que una opción que no existe se responda con las que sí hay. Recarga la página antes de cada corrida. Con varias ventanas o varios Chrome abiertos, `--ventana` elige cuál (el `id` de `list-windows`).

```sh
open -g -a "Google Chrome for Testing" http://127.0.0.1:8799/listas.html
python3 -I zerlb/banco/listas.py "Google Chrome for Testing" --bin target/release/agent-desktop
```

Resultado del 24-dic-2026 en Chrome for Testing, con la ventana atrás: 11 de 11 y ningún menú abierto al final. Con el motor de Safari (una ventana de WebKit), 9 de 11: publica como texto simple un campo con `datalist` (`select` responde `ACTION_NOT_SUPPORTED`) y como lista cerrada un combobox que no tiene ninguna (`option_not_offered`). En los dos sirve `set-value`.

`zerlb/banco/enlaces.html` y `enlaces.py` prueban una página con 4.000 enlaces, el doble de lo que cabe en una lectura: que `snapshot` entregue los primeros en orden, diga cuántos faltaron y deje servibles los que dio, y que `find` y `click` lleguen a uno de los que quedaron fuera.

```sh
open -g -a "Google Chrome for Testing" http://127.0.0.1:8799/enlaces.html
python3 -I zerlb/banco/enlaces.py "Google Chrome for Testing" --bin target/release/agent-desktop
```

Resultado del 24-dic-2026: 8 de 8. La lectura entregó 1.807 de 4.022 referencias en 3,2 s, y `find` halló el enlace 3.999 en 1,6 s.

Un Chrome for Testing con un perfil nuevo pide la clave del llavero («Chromium Safe Storage») en la pantalla de la persona; para que no la pida, ábrelo con `--use-mock-keychain --password-store=basic`. Con la ventana atrás, para ir a otra dirección sin pasarlo al frente: `focus` en la barra de direcciones, `set-value` y `press --app "Google Chrome for Testing" return`.

Resultado del 21-dic-2026, con Chrome for Testing y Microsoft Edge recién abiertos con perfil nuevo y en segundo plano: antes de esta copia, 13 a 16 elementos (sólo marco y pestañas) y el recorrido no podía empezar; con esta copia, la página completa en unos 3 s y `recorrido.py` 12 de 12 en los dos, con el puntero quieto y la misma app al frente. En Chrome for Testing, además, `controles.py` 3 de 3 con la ventana atrás y `editores.py` 3 de 3 (esa vez con Chrome al frente).

**Probar sin quitarle la pantalla a la persona.** Dos sondas en Swift ayudan cuando alguien está usando el Mac durante las pruebas:

```sh
swiftc -O zerlb/herramientas/vigia_frente.swift -o /tmp/vigia_frente
swiftc -O zerlb/herramientas/esperar_ocioso.swift -o /tmp/esperar_ocioso
/tmp/vigia_frente 8 > /tmp/frente.log &          # anota cada cambio de la app al frente
/tmp/esperar_ocioso 2 && agent-desktop press --app "Google Chrome for Testing" cmd+n
```

`vigia_frente` anota cada cambio de la app al frente con su tiempo; `esperar_ocioso` espera a que la persona lleve unos segundos sin teclear ni hacer clic. Así se midió el 20-nov-2026 que un Chrome en segundo plano se pone al frente con cada ventana nueva: sin protección se quedó ahí 2,8 s; con esta copia, 6 a 13 ms, y la respuesta lo dice con el paso `PersonAppKeptInFront`.

`recorrido.py` imprime cada paso con el método que funcionó, lo que se leyó después, cuánto tardó, y si el puntero o la app al frente cambiaron. Resultado con esta copia (2-nov-2026, macOS 26, sin modo físico): 12 de 12 pasos en Safari, Microsoft Edge y Chrome for Testing, con el puntero quieto; en Chrome for Testing también con la ventana en segundo plano. Con el original 1.0.2, en el mismo banco: 11 de 12 en Chrome for Testing (falla la lista) y 8 de 12 en Safari (fallan la lista y los tres campos de texto).

## Apps probadas

Prueba del 2-nov-2026 en macOS 26 en español, con la app abierta en segundo plano: leer la ventana, los menús y una captura, y escribir en el buscador cuando no cambia nada. Las apps se leen sin pasarlas al frente.

| Resultado | Apps |
| --- | --- |
| Se leen bien y se manejan sin pantalla | Finder, Ajustes, Calculadora, Teléfono, FaceTime, Mensajes, Mail, Notas, Recordatorios, Calendario, Fotos, Vista Previa, QuickTime, Monitor de Actividad, App Store, TextEdit, Safari, Google Chrome, Microsoft Edge, Word, Excel, Obsidian, Claude, ChatGPT, Canva, una app web de Safari, un cliente de bases de datos hecho en Java y un descompresor |
| Necesitan unos segundos después de abrirse | ChatGPT, Canva y las apps web: al principio sólo muestran el marco de la ventana (3 a 10 elementos) y a los 10 s muestran su contenido. Esperar con `snapshot --wait-for` o volver a leer |
| Se leen, pero escribir pide el modo físico | WhatsApp: sus campos no aceptan texto ni muestran su valor por accesibilidad; hace falta `--headed type` con la app al frente |
| No exponen su contenido | Spotify (ni macOS ve sus botones; se controla con AppleScript: `tell application "Spotify" to playpause`) y Warp (expone sólo el marco) |
| Sin ventana | Apps que viven sólo en la barra de menú (VPN, utilidades): `snapshot` responde `WINDOW_NOT_FOUND`. Desde la 1.1.0 sus íconos se leen con `snapshot --surface menu-bar-extras` (con `--app`, el de esa app); el 3-nov se leyeron los del sistema y el de Hidden Bar. Desde la 1.2.0, la barra de menús de una app abierta sin ventanas se lee con `snapshot --app App --surface menubar` (9-nov: TextEdit sin ventanas, sus seis menús; con la 1.1.0 respondía `WINDOW_NOT_FOUND`) |

Paneles de Guardar y Abrir (TextEdit, macOS 26): Guardar funciona sin pantalla (nombre con `set-value` y el botón Guardar). En el panel de Abrir la lista de archivos de iCloud se redibuja todo el tiempo y el archivo elegido queda `STALE_REF`; para abrir un archivo es mejor `open -a App archivo`. Los atajos de teclado van con `press --app App`, que los manda a esa app sin pasarla al frente; un `press` sin `--app` va a la app que esté al frente.

## Apps ocultas o en segundo plano

Prueba del 3-nov-2026 con Chrome for Testing y Safari, para trabajar sin estorbar a quien usa la Mac:

- **Lo que sí funciona siempre:** la ventana abierta detrás de otras (o en una esquina), sin pasar al frente. `snapshot`, `click`, `scroll-to` y `type` la manejan sin moverle el puntero a nadie, en unos 270 ms por campo.
- **Con la app oculta (⌘H) funciona a ratos.** La app sigue oculta y sin pasar al frente, pero Chromium (Chrome, Edge, apps Electron) atrasa sus actualizaciones de accesibilidad: el foco y los valores llegan tarde, y `type` en un editor enriquecido falló en las últimas pruebas aunque los campos normales siguieron funcionando.
- En Chromium, una página que **carga o se recarga** con la app oculta o la ventana minimizada no muestra su contenido por accesibilidad hasta que la ventana se ve una vez; ni las opciones de arranque contra el ahorro en segundo plano lo cambian.
- `screenshot` de una ventana oculta devuelve el último cuadro de antes de ocultarla, no lo que pasó después: el estado se lee con `get` o `snapshot`.
- En Safari, dar el foco a un campo web puede pasar Safari al frente (pasaba también antes de estos arreglos).

## Instalar sin compilar

En una Mac con Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/ZERLB/agent-desktop-mac/main/zerlb/install.sh | sh
~/.local/bin/agent-desktop permissions --guide
```

[`install.sh`](install.sh) baja los dos programas de la [última versión publicada](https://github.com/ZERLB/agent-desktop-mac/releases/latest), comprueba su SHA-256 y los deja en `~/.local/bin`. No pide contraseña. Para actualizar, se corre otra vez; para quitarlo, se borran `agent-desktop` y `agent-desktop-macos-helper` de esa carpeta. `AGENT_DESKTOP_DIR` cambia la carpeta y `AGENT_DESKTOP_VERSION` pide una versión en particular. Si la suma no coincide o el programa no corre en esa Mac, no instala nada. Los programas van firmados «ad hoc», sin una cuenta de desarrollador de Apple.

`npm install -g agent-desktop` y Homebrew instalan el original, no esta copia.

**Publicar una versión.** Con todo en un commit ya probado y subido:

```sh
sh zerlb/herramientas/empaquetar.sh ~/paquete     # compila sin rutas del equipo y arma el paquete con su suma
gh release create 1.4.1-mac.1 ~/paquete/agent-desktop-mac-arm64.tar.gz* --target main --notes-file notas.md
```

La etiqueta es la versión del original más el número de esta copia (`1.4.1-mac.1`), sin `v`, para no confundirla con las de Vercel. `python3 -I zerlb/herramientas/prueba_install.py CARPETA_DEL_PAQUETE` prueba el instalador con un servidor local antes de publicar.

## Compilar e instalar

Necesita Rust (la versión la fija `rust-toolchain.toml`) y las herramientas de línea de comandos de Xcode. La compilación ocupa unos 2 GB: si la copia vive en una carpeta que se respalda, compila fuera con `CARGO_TARGET_DIR` (por ejemplo `~/.cargo-target/agent-desktop`). Para una copia liviana sin las imágenes de la documentación: `git clone --filter=blob:none --no-checkout …` y `git sparse-checkout set --no-cone '/*' '!/assets/'`.

```sh
sh zerlb/herramientas/compilar.sh                       # compila la CLI y el ayudante de macOS
sh zerlb/herramientas/compilar.sh --instalar ~/bin/ad   # además los instala y guarda los anteriores
```

Las pruebas del proyecto se corren como dice `AGENTS.md`. Al 24-dic-2026 pasan las 4,635 de los cuatro paquetes de Mac.

En GitHub, `ci.yml` prueba cada cambio. A veces no hay una Mac libre y la corrida queda en rojo sin haber probado nada: `zerlb-retry.yml` la vuelve a pedir cada diez minutos, hasta quince intentos. Una prueba que sí corrió y falló se queda en rojo.

## Medir el uso para saber qué mejorar

`zerlb/herramientas/registro.sh` es un envoltorio: se instala con el nombre `agent-desktop`, apunta al binario real con `AGENT_DESKTOP_REAL` y anota por cada llamada el comando, si fue en modo físico, si salió bien, el código de error, los milisegundos, la app (la de `--app` o, en una acción por referencia, la de la lectura de donde salió), los nombres de las opciones usadas, la forma de la referencia (`completa`, `corta` o `vaciada-por-zsh`) y si fue una consulta de ayuda, que no cuenta como error. También anota la vía con que se entregó la acción (el nombre del primer paso, como `AXPress` o `PIDTargetedUnicodeText`) y cómo quedó la entrega (`delivered_verified`, `not_delivered`…); el resumen las agrupa por comando y app. En un `INVALID_ARGS` guarda el mensaje sin lo que iba entre comillas ni números; en los demás errores, sólo el tipo y la causa, que son claves fijas de agent-desktop (`locator_budget_limit traversal_limit`). **No guarda textos, referencias, valores, capturas ni la salida.** El registro queda en el equipo (`~/.agent-desktop-uso/registro.jsonl`) y nunca se sube.

`agent-desktop mcp` (el servidor MCP del original, desde el 3-nov-2026) habla por la entrada y la salida estándar durante toda la sesión, y corre cada herramienta con el binario real. Por eso el envoltorio no retiene su salida: lo pasa a `zerlb/herramientas/registro_mcp.py`, que deja pasar cada mensaje tal cual y anota cada `tools/call` con los mismos campos, más `"via":"mcp"`. Si el servidor rechaza un argumento, anota `TOOL_ERROR` con el motivo sin lo que iba entre comillas. Al cerrarse el servidor deja una línea `mcp` con su duración, que el resumen cuenta aparte. Para conectarlo a un cliente MCP, el comando es el envoltorio con el argumento `mcp`. Su prueba, sin pantalla: `python3 -I zerlb/herramientas/prueba_registro_mcp.py`.

**La app Claude de escritorio** arranca sus servidores MCP con un ayudante (`disclaimer`) que hace que macOS cobre los permisos al programa arrancado y no a la app. Si ese programa es un script, el permiso le toca al intérprete. Si es el binario de agent-desktop, su firma cambia con cada compilación y el permiso se pierde. Por eso hay un lanzador fijo, `zerlb/herramientas/lanzador_mcp.c`, que se queda como padre y arranca el envoltorio con el binario real. Se compila una vez, fuera de las carpetas protegidas, con las rutas del equipo:

```sh
sh zerlb/herramientas/compilar_lanzador_mcp.sh ~/Library/Application\ Support/AgentDesktop/mcp/agent-desktop-mcp RUTA/agent-desktop RUTA/registro.sh
```

En la configuración de la app Claude: `"agent-desktop": {"command": "<ruta del lanzador>"}`. La primera vez, macOS pide para el lanzador los permisos de la carpeta donde estén el binario y el envoltorio, Accesibilidad y Grabación de pantalla. No lo vuelvas a compilar si no cambian las rutas: los permisos van atados a su firma. Comprobado el 4-nov-2026 con el mismo ayudante: un chat sin terminal hizo 12 × 4 en la Calculadora sin pasarla al frente y leyó 48 en la lectura y en la captura.

```sh
python3 zerlb/herramientas/uso.py --dias 7          # resumen en texto
python3 zerlb/herramientas/uso.py --dias 30 --md    # en Markdown, para un reporte
```

El resumen ordena los comandos por uso y dice cuántos fallan y con qué código: lo que más se usa y más falla es lo siguiente que hay que arreglar, con una prueba en el banco o en la app donde falló.

## Recibir las actualizaciones del original

```sh
sh zerlb/herramientas/novedades.sh
```

Consulta `vercel-labs/agent-desktop` y dice cuántos commits nuevos tiene el original, cuál es su último lanzamiento y qué versión está instalada. Para juntarlos: `git merge upstream/main` (sin reescribir historia), compilar, correr las pruebas y el banco web, y subir.

## Probar todas las apps

`zerlb/banco/apps.py` repite esa prueba con una lista de apps (una ruta por renglón en un archivo de texto) y deja un renglón JSON por app. No lee contenido: sólo cuenta elementos y anota si cada paso funcionó.

```sh
python3 zerlb/banco/apps.py lista-de-apps.txt resultados.jsonl
```

## Batería con apps reales

`zerlb/banco/bateria.py` prueba casi todos los comandos con apps del sistema abiertas en segundo plano: Calculadora (clics por identificador, teclas por app, `get`, `is`, `wait --text`, menús), TextEdit con un documento propio (escribir con ñ, acentos y emoji, `set-value`, `clear`, `snapshot --diff`, lotes, y mover, cambiar el tamaño, minimizar y cerrar su ventana), Finder con una carpeta temporal, sesiones, trazas y los errores que más reciben los agentes. Cada paso comprueba lo que la app muestra después, no sólo el «ok», y que la app al frente siga siendo la misma. Cierra lo que abrió y borra su carpeta; el portapapeles sólo se prueba con `--portapapeles` y se devuelve al final.

```sh
python3 -I zerlb/banco/bateria.py --bin target/release/agent-desktop --salida resultados.jsonl
```

Para cerrar la ventana del agente: `press --window-id W cmd+w`, que le pasa el teclado a esa ventana sólo para el comando, o su propio botón, `find --app App --window-id W --role button --name Close --first` y `click`, que funciona aunque esté minimizada. `press --app App cmd+w` sin `--window-id` puede cerrar otra ventana de la app, incluso una de la persona: así se cerró una en la primera versión de esta batería.

Las apps que no estaban abiertas se abren con `launch` (sin `--activate`), que las deja atrás: `open -g` no basta, porque la Calculadora se pone al frente sola al arrancar.

Resultado del 21-dic-2026 (macOS 26 en español, sin el permiso de Grabación de pantalla): con esta copia, 59 de 59, también con lo instalado. Con la versión anterior, 4 fallas en los 41 pasos que alcanzó a correr: no encontraba las ventanas de TextEdit ni de Finder por su título (y se saltó el resto de TextEdit) y no explicaba la opción mal escrita ni la referencia vacía. El 24-dic-2026, con los arreglos de las listas y las páginas enormes: 59 de 59.

**Si las pruebas fallan sólo por tiempo,** mira la prioridad del proceso que las corre (`ps -o pri= -p $$`). macOS pone en 4 lo que nace de un trabajo de `launchd` en segundo plano: usa los núcleos lentos y una espera de 5 ms dura unos 200. Con `taskpolicy -a` delante de la orden corren a velocidad normal.

## Licencia

Apache-2.0, como el original de Vercel Labs. Ver `LICENSE`.
