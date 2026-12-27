# Etapa 2: app usable

Medido el 26/12/2026 en una MacBook Pro M1 Pro de 16 GB, con macOS 27.3. Es la app instalada, con sus permisos.

## Qué anda

- **Barra:** pedir, corregir en el camino, confirmar, frenar, soltar el control y seguir. Se cierra al tocar afuera y guarda lo que se estaba escribiendo.
- **Bienvenida:** seis pasos que se retoman donde quedaron, con una demostración del cursor y una primera tarea de verdad.
- **Configuración:** ocho secciones. Voz y Memoria dicen que todavía no existen.
- **Modelos:** detección sola, prueba con una pantalla inventada, un modelo para todo o uno que decide y otro que ubica, y apagar los que no se quieran. Los de afuera piden aceptar qué se les manda.
- **Claves:** en el llavero de macOS. La ventana nunca las vuelve a recibir.
- **Español e inglés**, claro y oscuro.

## Velocidad

Con Nemotron 3.5 Bolt E4B (Q4) y las 20 tareas de `bench/tasks.json`.

| Meta | Medido | |
|---|---|---|
| Abrir la barra, menos de 100 ms | mediana 59, peor 69 (12 veces) | cumple |
| Señal de entendido, menos de 200 ms | mediana 2, peor 28 | cumple |
| Primera acción sin modelo, menos de 300 ms | mediana 8, peor 39 | cumple |
| Primera acción con modelo, menos de 1,5 s | mediana 987, peor 1.133 | cumple |
| Cada paso siguiente, menos de 1 s | mediana 1.831, peor 3.558 (2 de 10 bajo 1 s) | **no cumple** |
| Frenar o soltar, menos de 200 ms | peor 10, en 12 momentos distintos | cumple |
| Primera tarea desde la bienvenida | 4,4 s | sin meta |

## Aciertos

| Modelo | Aciertos | Primera acción con modelo | Paso siguiente |
|---|---|---|---|
| Nemotron 3.5 Bolt E4B | 20 de 20 | 0,99 s | 1,8 s |
| Nemotron, tareas nuevas | 10 de 10 | 0,95 s | 0,9 s |
| Qwen3.5 4B | 16 de 17 | 1,8 s | 2,5 s |

- **Nemotron sigue recomendado.** Qwen3.5 ve imágenes y Nemotron no, pero tarda casi el doble.
- A Qwen3.5 le faltan las tres tareas de Notas, para no arriesgar notas reales. Falló al renombrar: abrió el archivo, vio la opción apagada y avisó.
- Las 10 tareas nuevas se midieron antes del último arreglo. Una corrida dio 9 de 10 porque otra prueba usaba la pantalla a la vez, y se repitió sola.

## Prueba corta de cada modelo

Tres preguntas con una pantalla inventada.

| Modelo | Decide | Ve y ubica | Un paso |
|---|---|---|---|
| Qwen3.5 4B, app Llama | 3 de 3 | sí | 0,6 s |
| LFM3 Omni 2B, app Llama | 1 de 3 | sí, y escucha | 0,6 s |
| Claude Haiku, Claude Code | 3 de 3 | sí | 1,1 s |
| Claude Haiku 4.5, Claude Code | 3 de 3 | sí | 1,4 s |
| GPT 6 Luna, Codex | 3 de 3 | sin dato | 1,3 s |

## Pruebas

- 40 de interfaz (`npm test` en `app/`), sobre lo mismo que va en la app y con su regla de seguridad.
- 56 de Rust (`cargo test --workspace`).
- `--look` recorre las ventanas reales y `--first` hace la primera tarea como un usuario nuevo.

**Errores que encontraron y ya están arreglados**

- Con Configuración o la bienvenida adelante, Benteveo no encontraba dónde trabajar.
- Al mover el mouse dejaba de actuar en el momento, pero el aviso podía tardar 751 ms.
- La flecha de los selectores no se veía en la app real.
- Una dirección de servidor mal escrita pasaba como buena.

## Sin probar

- Las API de Anthropic, OpenAI, Gemini y CheaperInference con una clave real, y LM Studio prendido.
- Una tarea completa con un modelo de afuera: le mandaría la pantalla real.
- «Abrir al iniciar sesión»: cambia un ajuste de la Mac.
- Dar los permisos desde cero. Esta Mac ya los tenía.
- El modelo que ubica en la imagen, dentro de una tarea completa.
- Frenar con manos reales, otros navegadores además de Safari, y más de una pantalla.

## Repetir

```bash
scripts/bench.sh --model nemotron
open -n -W --env BENTEVEO_HOME=/tmp/benteveo-prueba /Applications/Benteveo.app --args --look /tmp/benteveo-look
open -n -W --env BENTEVEO_HOME=/tmp/benteveo-prueba /Applications/Benteveo.app --args --first /tmp/benteveo-first.json
```
