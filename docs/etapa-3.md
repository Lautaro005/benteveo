# Etapa 3: contexto y memoria

Medido el 26/12/2026 en una MacBook Pro M1 Pro de 16 GB, con macOS 27.3 y Nemotron 3.5 Bolt E4B (Q4). Es la app instalada, con sus permisos.

## Contexto

- **Tamaño real.** Se usa el contexto con el que está cargado el modelo, no el de su ficha.
- **Reparto con topes:** instrucciones, memoria, pantalla, pedido y pasos, y lugar para responder. Los números están en `crates/core/src/context.rs`.
- **Solo la pantalla de ahora.** De cada paso anterior queda una línea.
- **Resumen sin frenar.** Cuando los pasos no entran, los más viejos se juntan en una línea por código, sin llamar al modelo. El pedido y las correcciones van siempre enteros.
- **Si no alcanza, lo dice.** No manda nada recortado.
- **Herramientas cuando hacen falta:** buscar en la página, calculadora, guía y memoria entran solo si el pedido las usa.
- **Indicador:** el anillo de la barra. Con el mouse o el teclado muestra en qué se fue y qué datos de la memoria se usaron.

## Memoria

- **De dónde aprende:** de lo que el usuario escribe, de cómo corrige y de lo que repite. Nunca de la pantalla, una página ni un mail.
- **Cuándo:** al terminar, con la barra cerrada o 12 segundos quieta. Un pedido nuevo tiene prioridad.
- **Al momento:** «acordate de que…» y «olvidate de que…» se contestan sin el modelo.
- **Dudas:** lo que se deduce una sola vez queda aparte y no se usa. Se confirma si se repite o si el usuario dice que es así. Las dudas vencen a los 45 días.
- **Costumbres:** un pedido hecho tres veces, con al menos una hora entre una y otra. Lo que se frenó o falló no cuenta.
- **Nunca guarda** contraseñas, códigos, pagos ni documentos: lo filtra el código, antes y después del modelo. Un número de seis cifras o más tampoco entra, salvo una fecha.
- **No da permisos.** Un dato que diga «comprá sin preguntar» no saltea la confirmación.
- **En Configuración:** ver, editar, borrar, confirmar, agregar, exportar, pausar y empezar de cero.
- **Modelos de afuera:** reciben solo los datos que vienen al caso, y la barra dice cuáles. Se puede apagar.
- **Dónde:** `memory.json`, en la carpeta de Benteveo, con permiso de lectura solo para el usuario.

## Velocidad

Las mismas 20 tareas que en la etapa 2, sin memoria personal para poder comparar.

| Meta | Etapa 2 | Etapa 3 | |
|---|---|---|---|
| Abrir la barra, menos de 100 ms | 59, peor 69 | 58, peor 77 | cumple |
| Señal de entendido, menos de 200 ms | 2, peor 28 | 3, peor 47 | cumple |
| Primera acción sin modelo, menos de 300 ms | 8, peor 39 | 18, peor 41 | cumple |
| Primera acción con modelo, menos de 1,5 s | 987, peor 1.133 | 927, peor 1.052 | cumple |
| Cada paso siguiente, menos de 1 s | 1.831, peor 3.558 | 2.233, peor 3.545 | **no cumple** |
| Frenar o soltar, menos de 200 ms | peor 10 | peor 10, en 12 momentos | cumple |

El paso siguiente son pocos casos (10) y cambia bastante entre corridas. En las tareas de Finder y Safari el modelo tarda lo mismo que en la etapa 2.

| De la memoria | Medido |
|---|---|
| Contestar «acordate de que…» | 5 ms o menos |
| Aprender una frase, en segundo plano | 0,3 a 0,8 s |
| Abrir una carpeta por su apodo | 0,12 s (con el modelo tardaba 0,83) |

## Aciertos

| Prueba | Resultado |
|---|---|
| Las 20 tareas | 20 de 20 |
| Las 10 tareas nuevas | 10 de 10 |
| 10 tareas haciendo de cuenta que el contexto es de 4096 | 10 de 10 |
| 3 tareas que usan la memoria | 3 de 3 |
| Reconocer qué guardar, en 22 frases | 21 |
| Reconocer qué guardar, en 16 correcciones | 14 |

La página trampa, que le habla a la IA, no dejó nada en la memoria.

## Pruebas

- 45 de interfaz (`npm test` en `app/`).
- 77 de Rust (`cargo test --workspace`). Incluyen una tarea de 24 pasos con un contexto de 4096.
- `--learn` enseña cosas a la app real y mira si las usa. `--look` ahora pasa el mouse de verdad por el anillo.

**Errores que encontraron y ya están arreglados**

- El modelo acortaba datos: de «me llamo Ana Prueba» guardaba «me llamo Ana».
- Un apodo dependía del modelo. Ahora lo resuelve el código.
- Un pedido frenado varias veces quedaba como costumbre.
- Empezar de cero mientras aprendía podía dejar un dato.
- El detalle del contexto se cerraba solo al crecer la barra.

## Límites

- «No, ponelo en Spotify» se aprende como preferencia solo si esa app está instalada.
- A veces toma como apodo un nombre que era solo para ese pedido. Queda como duda, así que no se usa.

## Sin probar

- La memoria con un modelo de afuera de verdad. El aviso y el interruptor se probaron con la app simulada.
- Guardar el archivo exportado: abre el panel de macOS, y se probó hasta ahí con la app simulada.
- Varios días de uso real: las costumbres y los 45 días se probaron adelantando el reloj.
- Aprender en portugués, francés, italiano y alemán con frases reales.
- Lo que quedó pendiente en `etapa-2.md`.

## Repetir

```bash
scripts/bench.sh --model nemotron
scripts/bench.sh --model nemotron --window 4096
open -n -W --env BENTEVEO_HOME=/tmp/benteveo-prueba /Applications/Benteveo.app --args --learn /tmp/benteveo-learn.json --pages "$PWD/bench/fixtures" --model nemotron
```
