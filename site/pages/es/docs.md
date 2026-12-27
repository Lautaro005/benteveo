## Instalar

Abrí la Terminal, pegá esto y apretá Enter:

```
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh
```

Hace falta macOS 14 o posterior y 4 GB libres mientras se arma. Está probado en Mac con chip de Apple. En las Mac con Intel también debería armarse, pero todavía nadie lo probó.

El instalador revisa qué le falta a tu Mac y pregunta antes de bajar algo:

- **Las Command Line Tools de Apple.** Para esto Apple muestra su propia ventana.
- **Rust**, unos 100 MB, y **Node**, unos 50 MB. Quedan en la carpeta de Benteveo y no cambian tu Terminal.

Después baja el código fuente de la última versión, lo arma, lo firma con un certificado que se crea en tu Mac y lo copia en Aplicaciones. El instalador nunca te pide la contraseña, aunque la ventana de Apple puede pedirla.

Podés [leer el script](https://github.com/Lautaro005/benteveo/blob/main/install.sh) antes de correrlo.

## Elegir un modelo

Benteveo necesita un modelo para pensar. No trae ninguno: lo elegís vos y lo cambiás cuando quieras en Configuración, en Modelos.

**En tu Mac.** Instalá la [app Llama](https://llama.app), [LM Studio](https://lmstudio.ai) u [Ollama](https://ollama.com) y bajá un modelo desde ahí. Nada de lo que ve Benteveo sale de tu Mac. En Configuración te recomienda uno según la memoria que tengas. Con 16 GB, el que mejor anduvo en las pruebas es Nemotron 3.5 Bolt E4B.

**Afuera.** Conectá Claude Code o Codex con la cuenta que ya usás, una clave de Anthropic, OpenAI, Gemini o CheaperInference, o cualquier servidor compatible con OpenAI. Con cada pedido, tus datos van a esa empresa: lo que pedís, lo que hay en la ventana de adelante, a veces una captura y los datos de tu memoria que vengan al caso. Antes de usarlo, Benteveo te muestra la lista y te pide que la aceptes. Está completa en [Privacidad](privacy.html).

Cada modelo tiene su propia licencia. Revisala antes de usarlo en el trabajo.

## Darle permisos

La primera vez que lo abrís, Benteveo explica dos permisos de macOS y te lleva a donde se activan:

- **Accesibilidad**, para leer los botones de tus apps y tocarlos.
- **Grabación de pantalla**, para notar cuándo cambia la pantalla y ver lo que una app no describe.

El micrófono es solo para hablarle, y es opcional. Al actualizar, los permisos siguen dados.

## Pedirle algo

Apretá Comando Shift Espacio en cualquier app, escribí lo que querés y apretá Enter. Por ejemplo:

- Abrí la Calculadora y calculá 12 por 8
- Creá una carpeta Impuestos en Documentos
- Completá el formulario con mi nombre y mandalo

Vas a ver un cursor amarillo que va a cada cosa, con una nota de lo que está haciendo. Mientras trabaja podés sumar o cambiar algo en la misma barra. Para cerrarla, tocá afuera o apretá Esc.

Contesta en el idioma en que le escribís, aunque la app esté en otro.

## Que te muestre dónde

Con «Mostrame dónde», Benteveo no toca nada. Señala cada botón y espera a que lo toques vos.

## Frenarlo

- Tocá el botón Frenar de la barra.
- Apretá Esc dos veces.
- Apretá el atajo que abre la barra.
- Mové el mouse o escribí. Suelta el control en el momento, y vos decidís si sigue.

## Lo que siempre pregunta

Antes de enviar, publicar, comprar, borrar, instalar, cambiar una cuenta o usar la terminal, muestra qué va a hacer y espera. Eso no se puede apagar.

También pregunta antes de escribir sobre un texto que ya estaba y antes de abrir un sitio que no nombraste. Esas dos se pueden apagar en Configuración, en Comportamiento.

Nunca lee ni completa contraseñas.

## Hablarle

Hace falta un modelo de tu Mac que sepa escuchar, como LFM3 Omni 2B, que se baja desde la app Llama. Ocupa unos 3 GB. Su licencia no es abierta: una empresa que factura más de 10 millones de dólares por año necesita otra.

Mantené apretado el atajo mientras hablás, o tocá el micrófono de la barra. Mientras escucha, el micrófono está en amarillo. Hablando podés frenarlo o decirle que no, pero para autorizar algo hace falta el mouse o el teclado.

También puede leerte lo que contesta. Se activa en Configuración, en Voz.

## Lo que recuerda

Cuando termina una tarea anota lo que va a servir otro día: cómo te gustan las cosas, qué app usás para qué, los apodos que les ponés a los archivos. Aprende solo de lo que escribís y de lo que corregís, nunca de una página, un mail o la pantalla.

Todo está en Configuración, en Memoria. Lo podés editar, borrar, exportar o apagar el aprendizaje. También podés escribir «acordate de que…» u «olvidate de que…» en la barra.

## Bloquear apps y sitios

Los gestores de contraseñas, las billeteras de criptomonedas y una lista de bancos vienen bloqueados desde el inicio. Benteveo no los lee ni los toca. Si tu banco no está, agregalo en Configuración, en Privacidad.

## Actualizar

Benteveo busca versiones nuevas una vez por día y avisa en su menú. Baja y arma la nueva mientras lo seguís usando, y después pide reiniciar. Si algo falla, la versión que tenías sigue andando.

También podés buscar a mano en Configuración, en Acerca de, o pegar otra vez el comando de instalación.

## Desinstalar

Esto saca la app y lo que se bajó para armarla. La configuración y la memoria quedan:

```
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh -s -- --uninstall
```

Sumale `--all` para borrar también la configuración, la memoria y el registro. Si agregaste claves, quedan en el llavero de macOS con el nombre Benteveo hasta que las borres.

## Si algo anda mal

- **Dice que falta un permiso, pero está dado.** Apagá y volvé a prender Benteveo en Ajustes del Sistema, en Privacidad y seguridad, y reinicialo.
- **No encontró ningún modelo.** Abrí la app Llama, LM Studio u Ollama y fijate que haya un modelo bajado.
- **El modelo tarda.** El primer pedido lo carga en memoria. Si todos los pasos son lentos, probá con uno más chico.
- **No encuentra un botón.** Algunas apps no describen los suyos. Ayuda un modelo que sepa ubicar cosas en una imagen: en Configuración dice cuáles saben.
- **La instalación se cortó.** Las últimas líneas dicen por qué, y el detalle está en `~/Library/Caches/Benteveo/build/log.txt`.

Si es otra cosa, [avisá en GitHub](https://github.com/Lautaro005/benteveo/issues). No pongas contraseñas ni datos privados.
