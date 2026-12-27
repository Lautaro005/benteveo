# Sistema visual

La interfaz es la cabeza del benteveo en tres bandas. Los valores están en `app/src/tokens.css`; la maqueta aprobada, en `docs/direccion-visual/`.

| Banda | Clase | Qué va | Qué no va |
|---|---|---|---|
| Ceja | `.brow` | Lo que Benteveo dice o pregunta, y el contenido de las ventanas | |
| Antifaz | `.mask` | Donde el usuario escribe y elige | |
| Pecho | `.chest`, `.b.give` | Está mirando, tiene el control, o ese botón se lo da | Decoración, enlaces, elegido, «Seguir», «Guardar» |

## Color

| Variable | Claro | Oscuro |
|---|---|---|
| `--brow`, `--brow2`, `--brow3` | `#fcfcfb` `#f0f1ef` `#e3e5e2` | `#262826` `#323532` `#3f433f` |
| `--ink`, `--soft` | `#151615` `#5b5e5a` | `#f3f4f1` `#b0b4ae` |
| `--mask`, `--mask2`, `--mask3` | `#151615` `#2a2c2a` `#3a3d3a` | `#101110`, el resto igual |
| `--on`, `--onsoft` | `#f6f7f5` `#a9ada7` | igual |
| `--chest`, `--onchest` | `#fbcb18` `#151615` | igual |
| `--bad` (errores y borrar) | `#a3260f` | `#ffa08c` |

El tema sale de `prefers-color-scheme`; la app le cambia el tema a la ventana, no a la página.

## Letra

Archivo variable (OFL), incluida en la app. Escala fija: 13 detalle, 14 botón chico, 15 texto, 17 título de grupo y campo de la barra, 26 título de sección, 40 bienvenida. Los títulos van más anchos (106 a 112 %) y pesados (650 a 700). Números de ancho parejo.

## Forma y medidas

- Radio 16 en la barra, 9 en botones, campos y avisos, 6 dentro de un selector.
- Botón 34 px, chico 28 a 30, en la bienvenida 40. El interruptor mide 38 × 23 con 45 px de zona de clic.
- Sin tarjetas: los grupos se separan con aire y una línea. `.note` es la única caja, para lo que hay que leer o completar antes de seguir.
- `.facts` es una lista sin líneas: el dato en tinta, debajo cómo se supo en `--soft`, y a la derecha botones de ícono de 34 px con nombre propio.
- Íconos de Phosphor (MIT), con nombre accesible. Nunca un ícono solo sin nombre.

## Estados

- **Foco:** contorno de 2 px, tinta sobre la ceja y amarillo sobre el antifaz.
- **Cargando:** el texto dice qué está haciendo («Buscando modelos», «Probando»). Sin ruedas.
- **Error:** al lado de lo que falló, en `--bad`, con qué hacer. Si un cambio no se pudo guardar, el control vuelve a como estaba.
- **Vacío:** dice qué falta y ofrece el paso siguiente.
- **Algo que no tiene vuelta:** se abre en el lugar, con el foco en «Cancelar» o en «No».

## Movimiento

`--out: cubic-bezier(0.23, 1, 0.32, 1)`. Solo `transform`, `opacity` y color; siempre transiciones, que se pueden interrumpir.

- **Barra:** no se anima al abrir, cerrar ni crecer. Se usa todo el día y con el teclado.
- **Botones:** bajan a 97 % en 80 ms y vuelven en 140.
- **Interruptor:** 180 ms.
- **Bienvenida:** se ve una vez; el texto de cada paso entra en 260 ms.
- **Cursor:** 120 a 260 ms según la distancia. El que más importa: muestra a dónde va antes de tocar.
- **Medidor de voz:** cuatro barras que siguen el volumen real, en 90 ms. Es lo único que se mueve solo en la barra, y solo con el micrófono abierto. Con «Reducir movimiento» cambia la opacidad y no el alto.
- Con «Reducir movimiento» queda solo el cambio de color y de opacidad.

## La barra

600 px de ancho. El antifaz mide 56 px y **no se mueve nunca**: la ceja crece hacia arriba (hasta 320 px, después se desplaza) y el pecho hacia abajo (5 px en reposo, 42 trabajando). La sombra la dibuja el sistema con la forma de la ventana.

El micrófono va en el antifaz, siempre a la vista, y se pone amarillo como el ojo mientras escucha. En reposo, escuchar o leer en voz alta también agranda el pecho a 42 px: qué está pasando, el medidor y el botón para cortarlo. Con una tarea en marcha manda la tarea y solo se suma el medidor. Lo que entendió va arriba en la ceja, en `--soft`, para notar enseguida si escuchó mal.

El anillo del contexto abre su detalle arriba de todo en la ceja, con el mouse o con el teclado. Empuja hacia arriba: una pregunta que ya estaba no se tapa ni cambia de lugar.

## El sitio

`site/`, sin dependencias: `node site/build.mjs` arma `site/dist/`. Repite los colores y la letra de la app en `site/site.css`; si cambian en `tokens.css`, cambian ahí también.

- **Bandas:** ceja, antifaz y pecho a todo el ancho. El amarillo sigue siendo «mira o actúa»: aparece en la portada, en las bandas y en el ojo, y en ningún botón que no le dé el control a Benteveo.
- **Los textos nombran las bandas por su lugar** («arriba», «el negro», «en amarillo»), porque en oscuro la ceja es gris.
- **Letra:** Archivo a 112 % y 700 en títulos, 17 en el texto. Ancho de lectura de 65 caracteres.
- **Forma:** los mismos radios de la app, 9 y 16. Sin tarjetas; solo llevan sombra la ventana de Configuración y la barra que flota sobre la página.
- **Movimiento:** `--out` de la app. Los botones y los estados, menos de 200 ms; la escala de un segundo dura lo que dice.
- **Páginas de lectura:** el título primero y el índice a la izquierda desde 1024 px, en dos columnas en celular.
- **Las imágenes** se rehacen con `scripts/shots.sh`; los textos están en `site/text/` y `site/pages/`.
