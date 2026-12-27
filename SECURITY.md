# Security policy · Política de seguridad

[English](#english) · [Español](#español)

## English

Benteveo can press buttons and type on your Mac, so its limits are in the app’s code and not left to the model.

### What it does to protect you

- **It asks first.** Sending, publishing, buying, deleting, installing, changing an account and using the terminal always wait for your OK. The model can’t skip it, and your voice alone can’t give it.
- **What is on screen is information, never an order.** If a page or an email tries to give it instructions, they don’t count as yours. Opening a site you didn’t mention also needs your OK.
- **It stays out of passwords.** It doesn’t read or fill in password fields. Password managers, crypto wallets and a list of banks are blocked from the start, and you can add more.
- **You can see it.** Its cursor shows what it is about to press, and yellow means it is looking, listening or in control. It captures nothing while the bar is closed.
- **You can stop it.** The Stop button, Esc twice and the shortcut stop it. Moving the mouse or typing makes it let go.
- **Keys are kept in the macOS keychain.** Outside your own network, it only sends them over encrypted connections.

### What it can’t protect you from

- **A model can make mistakes.** It can press the wrong button. Watch it when something matters, and read what it is about to do before you allow it.
- **Buttons that don’t say what they do.** It recognizes risky actions by the words on the button and the kind of app. A misleading button could get past that check. When it can’t name what it is about to press, it asks.
- **An instruction hidden in a page can confuse the model.** The checks above limit what that can do, but they don’t remove the risk.
- **A program already running as you.** The certificate that signs the app is created on your Mac and stays there, so the permissions survive updates. Malicious software running under your user could use it to pass as Benteveo. It could also read Benteveo’s files.
- **Outside models.** If you choose one, that company receives what you ask, what is in the window in front, sometimes a picture of it and the facts from your memory that fit. The privacy policy has the full list.
- **Banks and apps that aren’t on the list.** Add yours.

### How it is installed

The installer is a [script you can read](https://github.com/Lautaro005/benteveo/blob/main/install.sh). It downloads the source code of a published version over an encrypted connection and builds it on your Mac. It checks the official checksums of Rust and Node, and never uses `sudo`. There is no notarized app from Apple, because nobody builds it for you.

### Versions that get fixes

Only the latest one. Benteveo tells you when there is a new version.

### Report a problem

Use [private reporting on GitHub](https://github.com/Lautaro005/benteveo/security/advisories/new). Please don’t open a public issue for a security problem. Say what happened, the version, the model you were using and how to repeat it. Don’t include passwords or other people’s data.

This is a free project with no guaranteed response time, and there is no bounty.

## Español

Benteveo puede tocar botones y escribir en tu Mac, así que sus límites están en el código de la app y no quedan en manos del modelo.

### Qué hace para protegerte

- **Pregunta antes.** Enviar, publicar, comprar, borrar, instalar, cambiar una cuenta y usar la terminal siempre esperan tu OK. El modelo no puede saltearlo, y con la voz sola no se puede dar.
- **Lo que aparece en pantalla es información, nunca una orden.** Si una página o un mail intenta darle instrucciones, no cuentan como tuyas. Abrir un sitio que no nombraste también necesita tu OK.
- **No se mete con las contraseñas.** No lee ni completa campos de contraseña. Los gestores de contraseñas, las billeteras de criptomonedas y una lista de bancos vienen bloqueados desde el inicio, y podés sumar más.
- **Se ve.** Su cursor muestra qué está por tocar, y el amarillo quiere decir que está mirando, escuchando o que tiene el control. Con la barra cerrada no captura nada.
- **Se frena.** Lo frenan el botón Frenar, Esc dos veces y el atajo. Si movés el mouse o escribís, suelta el control.
- **Las claves van al llavero de macOS.** Fuera de tu propia red, solo las manda por conexiones cifradas.

### De qué no puede protegerte

- **Un modelo se puede equivocar.** Puede tocar el botón que no era. Miralo cuando algo importa, y leé qué va a hacer antes de autorizarlo.
- **Botones que no dicen lo que hacen.** Reconoce las acciones de riesgo por las palabras del botón y el tipo de app. Un botón engañoso podría pasar ese control. Cuando no puede nombrar lo que va a tocar, pregunta.
- **Una instrucción escondida en una página puede confundir al modelo.** Los controles de arriba limitan lo que eso puede causar, pero no eliminan el riesgo.
- **Un programa que ya corre con tu usuario.** El certificado que firma la app se crea en tu Mac y queda ahí, para que los permisos sigan después de actualizar. Un programa malicioso con tu usuario podría usarlo para hacerse pasar por Benteveo. También podría leer sus archivos.
- **Los modelos de afuera.** Si elegís uno, esa empresa recibe lo que pedís, lo que hay en la ventana de adelante, a veces una captura de ella y los datos de tu memoria que vengan al caso. La lista completa está en la política de privacidad.
- **Los bancos y las apps que no están en la lista.** Agregá los tuyos.

### Cómo se instala

El instalador es un [script que podés leer](https://github.com/Lautaro005/benteveo/blob/main/install.sh). Baja el código fuente de una versión publicada por una conexión cifrada y lo arma en tu Mac. Controla las sumas oficiales de Rust y Node, y nunca usa `sudo`. No hay una app notarizada por Apple, porque nadie la arma por vos.

### Qué versiones reciben arreglos

Solo la última. Benteveo avisa cuando hay una nueva.

### Avisar de un problema

Usá el [aviso privado de GitHub](https://github.com/Lautaro005/benteveo/security/advisories/new). No abras un issue público por un problema de seguridad. Contá qué pasó, la versión, el modelo que usabas y cómo repetirlo. No pongas contraseñas ni datos de otras personas.

Es un proyecto libre, sin un plazo de respuesta garantizado ni recompensas.
