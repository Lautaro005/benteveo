# Bitácora del equipo de diseño

Orden fijo: Taste, Impeccable, Emil Kowalski, Scroll Craft, Playwright. Superficie: app de escritorio, con el scroll en nivel funcional.

## 1. Taste (instalada). Aprobada el 26/12/2026

**Lectura.** Esto es una app de escritorio chica para gente que le presta su Mac a una IA, con un lenguaje sobrio y muy legible, apoyado en CSS propio, sin librería de componentes.

**Idea.** La interfaz es la cabeza del benteveo, en tres bandas, y cada color dice quién habla o quién tiene el control:

- **Ceja (blanca):** lo que Benteveo te dice o te pregunta.
- **Antifaz (negro):** donde escribís y elegís vos.
- **Pecho (amarillo):** está mirando, tiene el control, o ese botón se lo da. No se usa como decoración.

**Color**

| Rol | Claro | Oscuro |
|---|---|---|
| Ceja / botón tranquilo | `#fcfcfb` / `#f0f1ef` | `#262826` / `#323532` |
| Texto / texto suave | `#151615` / `#5b5e5a` | `#f3f4f1` / `#b0b4ae` |
| Antifaz / elegido | `#151615` / `#2a2c2a` | `#101110` / `#2a2c2a` |
| Texto sobre antifaz / suave | `#f6f7f5` / `#a9ada7` | igual |
| Pecho / texto encima | `#fbcb18` / `#151615` | igual |

**Letra.** Archivo variable (Omnibus-Type, Buenos Aires, licencia OFL) en toda la app. La jerarquía sale del peso y del ancho: títulos a 112 % y 700, textos a 100 % y 400.

**Forma.** Ventanas y barra con radio 16; botones, campos y etiqueta del cursor con radio 9. Íconos de Phosphor (MIT).

**Estructura**

- **Barra:** el antifaz no se mueve nunca. La ceja crece hacia arriba y el pecho hacia abajo.
- **Walkthrough:** la ceja explica, en el antifaz se hace el paso, abajo están los nombres de los seis pasos.
- **Configuración:** secciones en el antifaz a la izquierda, contenido en la ceja.

**No tocar.** El amarillo solo para «mira o actúa», y el lugar fijo donde se escribe.

**Capturas.** `docs/direccion-visual/claro.png` y `oscuro.png`; la maqueta es `direccion.html`.

**Logo.** Se rehízo a pedido: la cabeza del benteveo en tres bandas y un ojo, sin cursor.

## 2. Impeccable (instalada; su lanzador no se ejecutó)

El lanzador baja un binario y no se le dio permiso, así que el contexto se leyó directo de los archivos. Se siguieron sus guías de calidad mínima, uso, bienvenida y casos difíciles.

**Hecho:** `PRODUCT.md`, `DESIGN.md`, `app/src/tokens.css` y las tres ventanas: barra, bienvenida y Configuración.

**Decisiones**

- La bienvenida pesa sobre el texto grande y una sola acción por paso. El botón para seguir está siempre en el mismo lugar.
- Un solo cambio de ideas respecto de la maqueta: cuando el usuario toma el control, el pecho deja de ser amarillo. Si no, el color mentiría.
- El aviso de un modelo que corre afuera se abre debajo del selector, sin ventana encima.
- Qué datos recibe la empresa de un modelo se dice en la bienvenida, antes de elegir y mientras esté elegido, con la misma lista.
- Voz y Memoria dicen que todavía no existen. No hay controles de adorno.

**Una vuelta de capturas, con esto corregido:** el botón «Seguir» quedaba flotando en el medio, un botón saltaba de renglón al pedir el segundo permiso, las secciones no elegidas tenían el mismo peso que la elegida y la bienvenida era demasiado alta.

## 3. Emil Kowalski (instalada)

Se usaron `emil-design-eng` y `improve-animations review`. Lo principal fue decidir qué no se anima: la barra se abre con el teclado muchas veces por día. El resto está en «Movimiento», en `DESIGN.md`.

**Corregido en la revisión:** los botones bajaban y volvían a la misma velocidad, y «Reducir movimiento» también apagaba los cambios de color, que ayudan a entender.

## 4. Scroll Craft (sin instalar; se leyeron sus instrucciones oficiales)

Está pensada para sitios que se cuentan con el scroll. Acá va el nivel funcional: cada zona se desplaza por su cuenta sin arrastrar la ventana, al cambiar de sección se vuelve arriba, y una respuesta larga también se recorre con el teclado.

## 5. Playwright (instalada)

`app/tests`, con la app simulada: `npm test` dentro de `app/`. Revisa las tres ventanas en español e inglés, claro y oscuro, con `axe`, teclado, textos largos, el tamaño mínimo y sin errores en la consola. Los tamaños de teléfono y tablet se cambiaron por los de las ventanas: 600 de ancho para la barra, 800 × 600 y 640 × 440 para las otras.

**Encontró:** una respuesta larga no se podía recorrer con el teclado.

**En la app real**, con `--look`, aparecieron tres cosas que la simulada no mostraba: la flecha de los selectores no se veía por la regla de seguridad, el título de cada paso quedaba con un recuadro y los botones de la ventana estaban pegados al borde. Desde entonces las pruebas corren con esa misma regla.

## Etapa 3: Memoria y contexto

Sin dirección nueva: se siguió `DESIGN.md`. No se volvió a cargar ninguna herramienta.

- **Memoria** dejó de ser una pantalla vacía. Lo que Benteveo da por seguro va separado de lo que dedujo una sola vez, y cada dato dice cómo lo supo y cuándo.
- **El detalle del contexto** va en la ceja y no en un cartel flotante: la ventana de la barra mide lo que su contenido, y un cartel quedaría cortado.
- **Una vuelta de capturas, con esto corregido:** la hora sobraba en cada dato, los datos arrancaban en minúscula y «Guardado» quedaba a la vista después de borrar todo.
- **Playwright encontró** que la barra, al crecer, saca el anillo de abajo del mouse por un instante y el detalle se cerraba solo. Ahora espera 160 ms antes de cerrarlo.

`@axe-core/playwright` es MPL-2.0. Se usa solo para probar y no va dentro de la app.

## Etapa 4: Voz

Sin dirección nueva: se siguió `DESIGN.md` y se releyó el piso de calidad de Impeccable. No se volvió a cargar ninguna otra herramienta.

- **Escuchar usa los colores que ya había:** amarillo es que Benteveo está mirando, escuchando o tiene el control. No hizo falta un color ni una ventana nuevos.
- **Voz** dejó de ser una pantalla vacía. Va en dos grupos, «Cuando me hablás» y «Cuando te contesto», y dice por qué hablando no se puede autorizar.
- **El micrófono es opcional** y va último en los permisos de la bienvenida, con «Seguir sin voz» al lado.
- **Una vuelta de capturas, con esto corregido:** en silencio, el medidor parecía un menú de puntos.
- **Playwright encontró** el permiso de Micrófono sin nombre en la bienvenida.

## Etapa 5: Landing y publicación

**Lectura.** Landing de una app libre para gente que usa Mac, sin que haga falta que programe. Va con el lenguaje visual que ya tiene Benteveo, no con uno nuevo.

### 1. Taste (alto)

Diales: variedad 7, movimiento 7, densidad 3. Se cargó y se pasó su control final.

- **La portada es la cabeza del benteveo a tamaño página:** la ceja dice qué es, en el antifaz está el comando y el pecho pone a prueba el cursor. Es la misma regla de la app: arriba habla, en el negro escribe la persona, en amarillo actúa.
- **Nada de la app está simulado con cajas:** la grabación es de la app real en la Mac, y las imágenes de Configuración salen de su interfaz con datos de ejemplo.
- **Los números salen de `site/numbers.json`**, que se copian de las mediciones de `docs/`. Se muestra también lo que no llegó a la meta.
- **Excepción al «un solo tema»:** el negro y el amarillo son partes de la cabeza y están en los dos temas.

### 2. Impeccable (medio)

Su programa ya venía con la skill, así que esta vez se corrió el detector. Marcó de 6 a 7 veces «texto pegado al borde» en las bandas: es falso, porque el margen está en el contenedor de adentro. No marcó nada más, y nada en la guía.

**Corregido mirando las capturas:** el ícono se perdía sobre el fondo claro, el botón de pausa tapaba la grabación, las pestañas se cortaban en celular, el comando se partía en cualquier lado y el índice de la guía ocupaba toda la primera pantalla del teléfono.

### 3. Emil Kowalski (medio)

- El cursor de la portada se mueve como el de la app: primero muestra a dónde va, después toca. Solo arranca cuando se lo piden.
- Copiar contesta en el mismo botón. Si el navegador no deja, lo dice y deja el texto elegido.
- Pasar el mouse solo cambia algo donde hay mouse.

### 4. Scroll Craft (completo; sin instalar, se leyeron sus instrucciones oficiales)

- **Recorrido:** qué es, verlo trabajar, cómo se lee, qué no hace solo, cuánto tarda, qué se elige, instalar.
- **Curva:** alta en la portada, baja en la grabación, **el momento principal en las bandas**, quieta en los permisos y en los tiempos, y baja hasta el comando.
- **Movimiento propio:** la página se vuelve la cabeza de Benteveo. Las tres bandas pasan llenando la pantalla, se juntan y terminan siendo el ícono.
- **La escala de un segundo** corre en tiempo real: 9 ms se ven como 9 ms.
- **Celular:** composición aparte. Las bandas van una debajo de la otra, sin fijar la pantalla.
- El scroll es el del navegador y se usa solo CSS. Si el navegador no lo soporta, o con «Reducir movimiento», la página se lee entera sin animación.

### 5. Playwright (alto)

`npm run test:site`: 51 pruebas en 390 × 844, 768 × 1024 y 1440 × 900, claro y oscuro, en los dos idiomas. Revisa `axe`, que nada se salga de costado, áreas de toque de 44 px, teclado, sin JavaScript, enlaces, 404, que no se pida nada a otros sitios y la consola. También se miró con el motor de Safari.

**Encontró:** la barra de la escala de tiempos estaba mal puesta dentro de su lista, y un lector de pantalla podía leerla mal.
