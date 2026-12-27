Benteveo corre en tu Mac. No hay cuenta, ni telemetría, ni un servidor nuestro. Esta página dice qué lee, qué guarda y qué puede salir de tu computadora.

Último cambio: 27 de diciembre de 2026.

## Qué lee

**La pantalla, solo con la barra abierta.** Lee los nombres, los textos y los botones de la app que tenés al frente. Cuando una app no se describe sola, usa una imagen de esa ventana. La imagen sirve para ese paso y nunca se guarda.

**El micrófono, solo mientras está prendido.** Un modelo de tu Mac pasa a texto lo que decís. El audio nunca sale de tu Mac ni se guarda.

No lee los campos de contraseña ni las apps y los sitios de tu lista de bloqueados.

## Qué guarda en tu Mac

| Qué | Dónde |
|---|---|
| Tu configuración | `config.json` |
| Lo que aprendió de vos | `memory.json` |
| Cómo le fue a cada modelo en la prueba | `models.json` |
| Qué hizo en cada pedido, con los nombres de los botones que tocó. No lo que escribiste, ni lo que escribió él, ni imágenes | `log/actions.jsonl` |
| El certificado con el que se firma la app | `signing` |
| Las claves que agregues | El llavero de macOS |

Los archivos están en `~/Library/Application Support/Benteveo`. En Configuración, en Privacidad, podés borrar el registro o borrar todo.

Está hecho para no guardar nunca contraseñas, códigos, datos de pago ni documentos en la memoria. Si le pedís que recuerde uno, dice que no.

## Qué puede salir de tu Mac

**A la empresa del modelo que elegís, si corre afuera.** Por ejemplo, Anthropic si elegís Claude, Google si elegís Gemini u OpenAI si usás Codex. Con cada pedido recibe:

- Lo que le pedís a Benteveo, escrito o hablado. El audio no.
- Lo que muestra la ventana de adelante: el nombre de la app, el título, la dirección si es una página, los textos, los campos, los botones y los menús. Si hay un mail o un documento abierto, también lo que dice.
- Una captura de esa ventana, con lo que tenga encima, si la app no describe lo que muestra.
- Los datos de tu memoria que vienen al caso, salvo que lo apagues en Configuración, en Memoria.

Podés elegir otro modelo solo para ubicar cosas en la imagen. Si ese corre afuera, su empresa recibe la captura y qué tiene que buscar.

No recibe lo que hay en los campos de contraseña ni nada de las apps y los sitios bloqueados. Benteveo te muestra esta lista y te pide que la aceptes antes de usar un modelo de esa empresa, y la deja a la vista en Configuración. Qué hace la empresa con esos datos está en su propia política.

Algunos programas de tu Mac también ofrecen modelos que corren en la nube, como los de Ollama que terminan en `cloud`. Benteveo los trata como modelos de afuera. Si agregás un servidor tuyo que le pasa los pedidos a una empresa, esa empresa recibe lo mismo.

Con un modelo que corre en tu Mac, nada de esto sale.

**A GitHub.** Una vez por día Benteveo pregunta cuál es la última versión. No manda nada sobre vos, aunque GitHub ve tu dirección IP, como cualquier sitio. Se apaga en Configuración, en Acerca de.

**Al instalar o actualizar.** El código fuente viene de GitHub, y sus partes, de crates.io y npm. Si faltan Rust o Node, vienen de sus sitios oficiales.

**A los sitios que le pedís abrir.** Igual que si los abrieras vos.

## Este sitio

No tiene cookies ni analítica, y no carga nada de otras empresas. Si cambiás el tema, esa elección se guarda en tu navegador. Está alojado en GitHub Pages, y [GitHub registra la dirección IP de quien entra](https://docs.github.com/es/pages/getting-started-with-github-pages/what-is-github-pages#data-collection) por seguridad.

## Cambios y preguntas

Si esta política cambia, la nueva versión se publica acá y en los cambios. Las preguntas van a [GitHub](https://github.com/Lautaro005/benteveo/issues), que es público: no pongas datos privados.
