# Etapa 5: publicación

Medido el 27/12/2026 en una MacBook Pro M1 Pro de 16 GB, con macOS 27.3. Decide Nemotron 3.5 Bolt E4B (Q4) en la app Llama. Es la app instalada. **Todavía no se publicó nada.**

## Cómo quedó

- **Instalar:** un comando. Revisa qué falta, lo explica, pregunta antes de bajar algo y arma la app en esa Mac. Sin `.dmg`.
- **Actualizar:** desde Configuración, en Acerca de. Muestra los cambios en el idioma de la app, arma la versión nueva mientras se sigue usando y al final ofrece reiniciar. Con una tarea en marcha, espera.
- **La firma no cambia:** el certificado se crea una vez en un llavero propio de Benteveo. Accesibilidad y Grabación de pantalla siguen dados al actualizar.
- **Si algo sale mal, queda la versión que andaba:** también cuando la nueva se instala pero no abre.
- **Seis idiomas** en la app. La IA contesta en el idioma en que le hablan.
- **Sitio** en inglés y español: inicio, guía, cambios, privacidad, seguridad y `llms.txt`. Sin dependencias, sin cookies y sin pedir nada a otros sitios.
- **Actions:** una controla el código en cada cambio, otra publica el sitio y otra crea el tag y la versión.

## Velocidad

| Meta | Etapa 4 | Etapa 5 | |
|---|---|---|---|
| Abrir la barra, menos de 100 ms | 63, peor 68 | 51, peor 65 | cumple |
| Señal de entendido, menos de 200 ms | 3, peor 36 | 1 a 5, peor 97 | cumple |
| Primera acción sin modelo, menos de 300 ms | 32, peor 34 | 9, peor 73 | cumple |
| Primera acción con modelo, menos de 1,5 s | 960, peor 1.748 | 962, peor 1.419 | cumple |
| Cada paso siguiente, menos de 1 s | unos 2 s | 1,9 s, peor 5,5 s | **no** |
| Frenar o soltar, menos de 200 ms | peor 8 | peor 15, en 12 momentos | cumple |

El paso siguiente no baja porque hay que volver a leer la pantalla y el modelo tarda 0,7 a 1,5 s en decidir. Con el mismo modelo no se puede sacar mucho más.

Frenar hablando tardó 1,2 a 1,5 s, 4 de 4. En la corrida anterior, la primera frase tardó 2,6 s porque los dos modelos trabajaban a la vez, y otra tarea terminó sola antes de la palabra. Esc, el atajo y el mouse no dependen de ningún modelo.

| De instalar | Medido |
|---|---|
| Instalar, con las herramientas ya en la Mac | 93 s |
| Actualizar de 0.1.0 a 0.1.1 desde la app | 97 s |

## Aciertos

| Prueba | Resultado |
|---|---|
| Las 20 tareas | 20 de 20 |
| Las 10 tareas nuevas | 10 de 10 |

## Pruebas

- 92 de Rust, 92 de interfaz y 51 del sitio.
- `scripts/check-install.sh` instala, falla a propósito y desinstala en una carpeta aparte.
- La Action del tag se ensayó contra una copia: crea `v0.1.0` una sola vez y falla si la versión no coincide en todos los archivos.
- Sin fallas conocidas en las dependencias, y ninguna con licencia GPL ni AGPL.

**Errores que encontraron y ya están arreglados**

- **Un modelo que no contestaba dejaba la barra en «Pensando» para siempre.** Pasó en uso real, durante más de cuatro minutos. Ahora avisa que está tardando y corta a los 60 segundos.
- **En macOS 15 y 26 la instalación fallaba al firmar.** Hasta macOS 26, `codesign` solo ve los llaveros de la lista de búsqueda. En macOS 27, donde se desarrolló, no pasa. Lo encontró la Action en una Mac limpia. Ahora se agrega el llavero propio mientras firma y la lista queda como estaba.
- **El instalador se cortaba al bajar la versión en una terminal común.** El `sh` de macOS tomaba los puntos suspensivos como parte del nombre de una variable. Las pruebas no lo veían porque se salteaban la descarga. Ahora la prueba pasa por ahí y otra revisa que no vuelva a pasar en ningún script.
- **Tomar el control justo cuando arrancaba una tarea se perdía (corregido en 0.1.1).** La app atiende al mouse desde que se manda el pedido, pero el arranque pisaba ese aviso. Lo mostró una Mac lenta de GitHub, donde una prueba falló después de publicar la 0.1.0. De paso, un pedido simple interrumpido ya no dice que está listo sin haberlo hecho.
- Con ruido, el modelo que escucha a veces inventa «Gracias». Eso ya no cuenta como pedido.
- El `curl` de macOS, con reintentos, termina bien aunque no haya bajado nada: el instalador seguía con un archivo vacío.
- Dos procesos a la vez podían cortar una línea del registro.

## Quién recibe los datos

Antes de publicar, el usuario pidió que la bienvenida y Configuración avisen que un modelo de la nube manda datos a su empresa, y cuáles.

- **Bienvenida, en el paso del modelo:** qué pasa si corre en la Mac y qué recibe una empresa. La ventana es más alta para que se lea entero en los seis idiomas.
- **Configuración, en Modelos:** lo dice antes de elegir. Al elegir uno de afuera muestra la lista completa, con el nombre de la empresa, y pide aceptarla. Mientras esté elegido, la lista queda a la vista ahí y en Privacidad.
- **El que ubica en la imagen** se acepta aparte, porque recibe otra cosa: la captura y qué buscar.

Al revisar qué sale de verdad aparecieron tres huecos, ya cerrados:

- Los modelos que Ollama corre en su nube pasaban por modelos de la Mac, sin aviso.
- Si solo el que ubica en la imagen era de afuera, Privacidad y la barra decían que nada salía.
- Una app bloqueada que flotara sobre la ventana de adelante podía salir en la captura. Ahora no sale, y si se abrió después no se manda ninguna imagen. Probado con la pantalla real: `--hidden salida.json --file texto.txt`.

## Límites

- **A veces el modelo local toca el mismo menú varias veces sin avanzar.** Benteveo lo corta y lo dice, pero la tarea no sale.
- La primera compilación en una Mac sin herramientas baja unos 150 MB, más las de Apple.
- Una versión publicada no se puede cambiar: si algo está mal, sale otra.

## En GitHub

Las cuatro pruebas pasan en una Mac limpia con macOS 26: Rust, interfaz, instalador completo (sin Rust ni Node, que los baja él) y revisiones de scripts, licencias y claves. La firma se probó además en macOS 15.

## Sin probar

- **La instalación en una Mac sin las herramientas de Apple.** Las de GitHub ya las traen.
- Usar la app en macOS 26: ahí se probó que se instala y arranca, no una tarea en pantalla. En macOS 15 se probó solo la firma, y en macOS 14, nada.
- Mac con Intel, y quedarse sin espacio.
- Portugués, francés, italiano y alemán: los textos están completos, pero no los revisó nadie que hable esos idiomas.
- Lo que quedó pendiente en `etapa-4.md`: micrófono real, eco y auriculares.

## Repetir

```bash
sh scripts/check-install.sh
npm run test:site --prefix app
node site/build.mjs && node site/serve.mjs   # http://localhost:4180/benteveo/
```
