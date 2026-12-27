# Etapa 4: voz

Medido el 26 y 27/12/2026 en una MacBook Pro M1 Pro de 16 GB, con macOS 27.3. Decide Nemotron 3.5 Bolt E4B (Q4) y escucha LFM3 Omni 2B (Q8), los dos en la app Llama. Es la app instalada. El audio de prueba es sintético y entra por donde entraría el del micrófono, que no se abrió.

## Cómo quedó

- **Hablar:** el botón del micrófono en la barra, mantener apretado el atajo, o escuchar siempre al abrirla. Se puede escribir y hablar en la misma sesión.
- **Quién escucha:** el modelo elegido si sabe y corre en esta Mac; si no, otro de esta Mac. El audio no sale ni se guarda.
- **Qué se hace con lo dicho:** pasa a texto y sigue el mismo camino que lo escrito. Valen las acciones sin modelo, los apodos y las correcciones.
- **Con una tarea en marcha:** «frená» frena y cualquier otra cosa corrige.
- **Confirmaciones:** «no» rechaza. «Sí» no autoriza: el micrófono también oye un video o a otra persona, así que hace falta el mouse o el teclado.
- **Respuesta hablada:** si el modelo elegido tiene voz, contesta hablando cuando le hablan. Si no, solo texto, y se puede activar en Configuración con la voz de LFM3 o las de macOS.
- **Se calla** al hablarle, escribir, contestar una pregunta, frenar o cerrar.
- **Se ve siempre:** el micrófono y el pecho quedan amarillos mientras escucha. Se apaga al cerrar la barra o tras 60 segundos sin voz ni tarea.

## Lo que se comprobó antes de programar

- **La app Llama ya hace hablar a LFM3 Omni.** No hace falta `llama-server`. Va por `/tts`; por la conversación no devuelve audio.
- **Sin Swift.** El micrófono, la cancelación de eco y las voces de macOS se usan desde Rust.
- **Una instrucción escrita junto al audio arruina la transcripción:** el modelo la repite como si la hubieran dicho. Se manda solo el audio.
- **Con silencio o ruido, el modelo inventa «Gracias».** Por eso un detector de voz decide antes si hubo una frase.
- **El idioma se pide.** Con la pista en inglés, el español sale mal. Se piden juntos los del usuario.

## Velocidad

| De la voz | Medido |
|---|---|
| De callarse a que se cumpla un pedido sin modelo | 0,8 a 0,9 s; el primero, 1,2 a 1,8 |
| De callarse a que arranque una tarea con modelo | 0,8 a 0,9 s |
| Entender una frase | 0,35 a 0,5 s |
| Frenar hablando | 1,0 a 1,5 s |
| Callarse al interrumpirla | 0,13 a 0,17 s |
| Primer sonido, voz de LFM3 | 0,2 s; el primero, 0,9 |
| Primer sonido, voz de macOS | 0,2 a 0,6 s; el primero, 1,6 |

Frenar hablando no llega a los 200 ms: hay que esperar a que termine la palabra y entenderla. Para eso siguen estando Esc, el atajo y el mouse.

| Meta de siempre | Etapa 3 | Etapa 4 | |
|---|---|---|---|
| Abrir la barra, menos de 100 ms | 58, peor 77 | 63, peor 68 | cumple |
| Señal de entendido, menos de 200 ms | 3, peor 47 | 3, peor 36 | cumple |
| Primera acción sin modelo, menos de 300 ms | 18, peor 41 | 32, peor 34 | cumple |
| Primera acción con modelo, menos de 1,5 s | 927, peor 1.052 | 960, peor 1.748 | **el peor caso, no** |
| Frenar o soltar, menos de 200 ms | peor 10 | peor 8, en 12 momentos | cumple |

Tres tareas de treinta pasaron de 1,5 s en la primera acción. Dos se repitieron dos veces y dieron 1.028 ms o menos. Cada paso siguiente sigue sin cumplir el segundo.

## Aciertos

| Prueba | Resultado |
|---|---|
| Las 20 tareas | 20 de 20 |
| Las 10 tareas nuevas | 10 de 10 |
| Frenar hablando: «frená», «stop», «cancelá», «pará» | 4 de 4 |
| Silencio, ruido, clics y un tono | ninguno se volvió un pedido |
| Tarea hablada, corrección hablada, «sí» y «no» ante una confirmación | bien |
| Transcripción de 14 frases en español e inglés | 90 % de las palabras; casi todo el resto son números y puntos |

## Pruebas

- 52 de interfaz (`npm test` en `app/`) y 84 de Rust (`cargo test --workspace`).
- `--voice` mide la voz en la app real; con `--tasks`, hace tareas enteras.

**Errores que encontraron y ya están arreglados**

- Con macOS en inglés, francés y alemán, el español quedaba afuera y «frená» se entendía «For now».
- La voz de macOS nunca avisa que terminó y hacía esperar 6 segundos.
- Crear esa voz de nuevo cada vez sumaba medio segundo.
- La prueba de modelos buscaba la voz donde la app Llama no la da.

## Límites

- LFM3 a veces escribe los nombres en minúscula: «impuestos» en vez de «Impuestos».
- «Frená» lo suele entender mal. Con una tarea en marcha alcanza con que se parezca.
- Una respuesta larga se lee hasta unas 400 letras; el resto queda en pantalla.
- En alemán, la voz de LFM3 se entiende poco.
- Si el equipo no permite sacar el eco, no escucha mientras habla.

## Sin probar

- **Con el micrófono de verdad:** el permiso, una voz y una habitación reales, la cancelación de eco, los auriculares y cambiarlos en el medio. Falta que el usuario dé el permiso.
- **Mantener apretado el atajo** con las manos.
- Cómo suena: las pruebas corrieron en silencio.
- Hablar en portugués, francés, italiano y alemán en una tarea completa.
- Gemma 4 u otro modelo que escuche, y LM Studio.

## Licencias

- `earshot` (detector de voz): MIT o Apache-2.0. `objc2-avf-audio` y `objc2-exception-helper`: Zlib, Apache-2.0 o MIT.
- **LFM3 Omni 2B no es Apache.** LFM Open License v1.0: el uso comercial es libre por debajo de 10 millones de dólares de ingresos al año. La app no incluye los pesos.

## Repetir

```bash
open -n -W --env BENTEVEO_HOME=/tmp/benteveo-prueba /Applications/Benteveo.app --args --voice /tmp/benteveo-voz.json --audio /tmp/audios --mute
```

Los audios son `.wav` de 16.000 muestras hechos con `say`; los nombres que espera están en `talks`, en `app/src-tauri/src/bench.rs`.
