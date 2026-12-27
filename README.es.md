<p align="center">
  <a href="https://lautaro005.github.io/benteveo/es/"><img src="site/media/og-es.png" width="820" alt="Pedíselo a tu Mac. Miralo hacerlo. Benteveo."></a>
</p>

[English](README.md) · [Sitio](https://lautaro005.github.io/benteveo/es/) · [Guía](https://lautaro005.github.io/benteveo/es/docs.html) · [Cambios](CHANGELOG.md)

# Benteveo

Una app libre y gratis que maneja tu Mac con un cursor que se ve, o te muestra dónde tocar. Le pedís algo en la barra, escribiendo o hablando, y lo hace delante tuyo.

[![Benteveo completa un formulario y pregunta antes de enviarlo](site/media/film-es.webp)](https://lautaro005.github.io/benteveo/es/)

- **Pregunta antes.** De enviar, publicar, comprar, borrar, instalar, cambiar una cuenta o usar la terminal. Lo controla el código de la app, no el modelo.
- **Se frena en cualquier momento.** Con el botón Frenar, con Esc dos veces o con el atajo. Si movés el mouse o escribís, suelta el control.
- **El modelo lo elegís vos.** Llama, LM Studio u Ollama en tu Mac, y nada de lo que ve sale de ahí. O Claude Code, Codex, Anthropic, OpenAI, Gemini, CheaperInference y servidores compatibles con OpenAI. Con uno de estos, tus datos van a esa empresa: antes de usarlo la app te muestra [cuáles](https://lautaro005.github.io/benteveo/es/privacy.html).
- **Sin cuenta y sin telemetría.** La memoria y el registro son archivos de tu Mac que podés leer y borrar.
- **Seis idiomas.** Inglés, español, portugués, francés, italiano y alemán.

## Instalar

Pegá esto en la Terminal:

```sh
curl -fsSL https://lautaro005.github.io/benteveo/install.sh | sh
```

Hace falta macOS 14 o posterior y 4 GB libres mientras se arma. El [script](install.sh) revisa qué falta, te lo explica y pregunta antes de bajar algo. Después arma Benteveo en tu Mac y lo pone en Aplicaciones. Está probado en Mac con chip de Apple.

También hace falta un modelo. La [guía](https://lautaro005.github.io/benteveo/es/docs.html#elegir-un-modelo) dice cómo conseguir uno gratis.

## Actualizar

Benteveo busca versiones nuevas una vez por día y avisa. Se actualiza desde Configuración, en Acerca de, o pegando otra vez el mismo comando. La configuración, la memoria y los permisos que diste siguen igual.

## Cambios

En [CHANGELOG.md](CHANGELOG.md) está cada versión, en inglés y en español.

## Medido

En una M1 Pro de 16 GB, con Nemotron 3.5 Bolt E4B corriendo en esa misma Mac:

| | |
|---|---|
| Abrir la barra | 51 ms |
| Primera acción sin modelo, como «abrí la Calculadora» | 9 ms |
| Primera acción con el modelo | 962 ms |
| Cada paso después de ese | unos 2 s |
| Frenar, en el peor caso | 15 ms |
| Tareas de prueba bien hechas | 30 de 30 |

El detalle, lo que no llegó a la meta y lo que falta probar está en [docs](docs).

## Trabajar en el código

Está hecho con Rust, [Tauri](https://tauri.app) y React. Hacen falta Rust 1.90, Node 24 y las Command Line Tools de Apple.

```sh
npm ci --prefix app
sh scripts/build.sh
```

| | |
|---|---|
| `crates/core` | El agente, las reglas de seguridad, los modelos y la memoria. No toca la Mac |
| `crates/macos` | Leer la pantalla, el cursor, el teclado, el mouse y el sonido |
| `app` | Las ventanas y lo que une todo |
| `locales` | Todos los textos, un archivo por idioma |
| `site` | El sitio |

```sh
cargo test --workspace            # el núcleo
npm test --prefix app             # las ventanas
npm run test:site --prefix app    # el sitio
sh scripts/check-install.sh       # el instalador, en una carpeta aparte
```

**Para sumar un idioma,** copiá `locales/en.json`, traducilo y agregalo en `crates/core/src/i18n.rs`. Las pruebas avisan si falta algo.

**Para publicar una versión,** cambiá el número en `Cargo.toml` y en los archivos que nombra `scripts/check-version.sh`, y sumá su entrada a los cambios en los dos idiomas. Cuando llega a `main`, el tag y la publicación se crean solos.

## Seguridad y privacidad

Leé la [política de seguridad](SECURITY.md) y la [de privacidad](https://lautaro005.github.io/benteveo/es/privacy.html). Para avisar de una falla, usá el [aviso privado](https://github.com/Lautaro005/benteveo/security/advisories/new).

## Licencia

[Apache 2.0](LICENSE). La letra Archivo tiene la [licencia OFL](app/src/fonts/OFL.txt) y los íconos Phosphor, MIT. Benteveo no incluye ningún modelo: los bajás vos y cada uno tiene su propia licencia.
