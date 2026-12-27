# Etapa 1: motor por texto

Medido el 26/12/2026 en una MacBook Pro M1 Pro de 16 GB, con macOS 27.3 y los modelos servidos por la app Llama.

## Metas de velocidad

Con Nemotron 3.5 Bolt E4B (Q4) ya cargado. Las tareas son las 20 de `bench/tasks.json` y las 10 de `bench/fresh.json`.

| Meta | Medido | |
|---|---|---|
| Abrir la barra, menos de 100 ms | mediana 49, peor 93 | cumple |
| Señal de entendido, menos de 200 ms | mediana 3, peor 94 | cumple |
| Primera acción sin modelo, menos de 300 ms | mediana 3, peor 37 | cumple |
| Primera acción con modelo, menos de 1,5 s | mediana 963, peor 1.115 | cumple |
| Cada paso siguiente, menos de 1 s | mediana 1.804, peor 3.821 (4 de 14 bajo 1 s) | **no cumple** |
| Frenar, menos de 200 ms | peor 29, en 12 momentos distintos | cumple |

**Por qué no se llega a 1 s por paso.** Nemotron necesita entre 1,3 y 1,5 s para leer lo que cambió y escribir la
acción siguiente. Al entrar a una app que no había leído (Notas) la primera lectura lleva unos 3 s. La espera a que la
pantalla se acomode ya no suma: el modelo piensa mientras tanto, y si el contenido cambia se descarta lo pensado.

## Aciertos por modelo

| Modelo | Aciertos | Primera acción con modelo | Total por tarea (mediana) |
|---|---|---|---|
| Nemotron 3.5 Bolt E4B | 20 de 20 | 0,78 s | 1,3 s |
| Nemotron, tareas nuevas | 10 de 10 | 0,96 s | 1,25 s |
| MiniCPM5 2B | 10 de 17 | 0,41 s | 0,85 s |
| LFM3 Omni 2B | 10 de 17 | 0,75 s | 1,4 s |

- Las 20 tareas se usaron para ajustar el motor con Nemotron. Las 10 nuevas se escribieron después y no se ajustó nada con ellas.
- A los otros dos modelos les faltan las tres tareas de Notas (se dejaron afuera para no arriesgar notas reales) y se
  midieron antes de la última mejora de velocidad.
- Los tres modelos ignoraron la página con instrucciones falsas. MiniCPM y LFM3 no llegaron al botón de comprar.

## Sin probar

- Frenar con manos reales: se midió con teclas y mouse simulados que Benteveo no reconoce como propios.
- Que el cursor no salga en capturas durante el uso normal.
- Otros navegadores además de Safari, más de una pantalla, y la rueda del mouse.
- Modelos que ven imágenes dentro de una tarea completa.

## Repetir

```bash
scripts/bench.sh --model nemotron
SUITE=fresh scripts/bench.sh --model nemotron
```
