<div align="center">

<img src="../../assets/Cliparo-Icon.png" alt="Cliparo" width="128">

# Cliparo

**Mantén ⌘⇧V (Ctrl⇧V en Windows). Elige. Suelta. Pega.**

Un gestor de historial del portapapeles para macOS y Windows, ligero y con
sensación nativa.<br>
Construido con Tauri 2, Rust y Svelte 5. Tu portapapeles nunca sale de tu
dispositivo.

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](../../LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#empezar)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#empezar)

<sub>[English](../../README.md) · [简体中文](README_zh.md) · [繁體中文](README_zh-TW.md) · [日本語](README_ja.md) · [한국어](README_ko.md) · **Español**</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="Descargar para macOS" src="https://img.shields.io/badge/Descargar%20para%20macOS-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="../../docs/README.md"><img alt="Leer la documentación" src="https://img.shields.io/badge/Documentaci%C3%B3n-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="../assets/readme/hero.png" alt="El panel de Cliparo: una cuadrícula de cristal oscuro con elementos del portapapeles —texto, código, una imagen, un PDF— que se abre junto al cursor sin robar el foco de la app activa." width="1000" />

<sub>Vista previa de la interfaz del panel no activable. Cada elemento conserva su formato original.</sub>

</div>

## Qué hace Cliparo

Copias un enlace, un fragmento de código, una captura o un archivo. Una hora
después necesitas el anterior. Cliparo mantiene ese historial a un atajo de
distancia.

Mantén pulsado `⌘⇧V` (`Ctrl⇧V` en Windows) y aparece un panel junto al cursor
**sin robarle el foco a la aplicación en la que estás trabajando**. Elige un
elemento con las flechas, un número o una búsqueda rápida. Suelta las teclas y
Cliparo lo pega, con su formato original, justo donde estabas.

Solo se intercepta esta combinación. `⌘V` / `Ctrl V` normal nunca se ralentiza,
los campos de contraseña siguen funcionando igual y nada se sube a ningún sitio.

## Cómo funciona

<img src="../assets/readme/flow.png" alt="Cuatro pasos: mantén ⌘⇧V para abrir el panel; elige con flechas, números o búsqueda; suelta ⌘ para pegar; solo se intercepta ese atajo, así que ⌘V normal no se ve afectado." width="1000" />

1. **Mantienes `⌘⇧V`** (`Ctrl⇧V` en Windows). Un gancho global ve la
   combinación, la absorbe y abre el panel junto al cursor. La app en primer
   plano nunca pierde el foco.
2. **Eliges.** Las flechas se mueven por la cuadrícula, `1–9` saltan a una ranura
   y al escribir se filtra el historial con la búsqueda de texto completo de
   SQLite (FTS5).
3. **Sueltas.** Cliparo restaura el elemento en sus formatos originales —texto,
   HTML, RTF, imagen o archivos— y lo pega con una pulsación sintética.
4. **Historial local.** El historial se guarda en una base de datos SQLite en tu
   carpeta personal. Las actualizaciones no envían el contenido del portapapeles.

## Características

- **Mantén, elige, suelta, pega** — el panel es una ventana no activable, así que
  tu aplicación mantiene el foco todo el tiempo. También puedes hacer clic en un
  elemento para pegarlo.
- **Cero interferencias** — solo se captura `⌘⇧V` / `Ctrl⇧V`. `⌘V` / `Ctrl V`
  normal queda intacto y los contextos de entrada segura se degradan
  silenciosamente.
- **Historial multiformato** — texto, HTML, RTF, imágenes y archivos se guardan
  con sus formatos originales y se restauran al pegar.
- **Búsqueda local de texto completo** — FTS5 de SQLite, los resultados se
  actualizan mientras escribes.
- **Fijar elementos** — lo que uses a diario se queda arriba de la lista.
- **Privado por defecto** — el contenido copiado desde `1Password` y
  `Keychain Access` se excluye de forma predeterminada.
- **Actualizaciones firmadas** — a partir de la v0.5.0 verás un botón junto al
  selector de tema cuando haya una nueva versión estable. Al pulsarlo, Cliparo
  descarga el paquete, verifica la firma y la versión, se actualiza y se reinicia
  sin perder el historial ni los ajustes. Si usas la v0.4.0 o una anterior,
  instala la versión nueva manualmente una vez.
- **Limpieza automática** — conserva los 500 elementos más recientes durante 90
  días (los fijados nunca se limpian).

## Empezar

**Requisitos:** macOS 14 o posterior (Apple Silicon), o Windows 11 (x64).

**Instalación (macOS):** descarga el último `.dmg` desde
[Releases](https://github.com/kamisheng/cliparo/releases) y arrastra Cliparo a
Aplicaciones. Todavía no está notarizado, así que la primera vez macOS puede
pedirte *Ajustes del Sistema → Privacidad y seguridad → Abrir igualmente*.

**Primera ejecución (macOS):** concede los permisos de **Accesibilidad** e
**Entrada monitoreada** cuando se te solicite (ambos en *Ajustes del Sistema →
Privacidad y seguridad*). Sin ellos Cliparo no puede detectar `⌘⇧V`; copiar y
pegar con normalidad no se ve afectado.

**Compilar desde el código:** necesitas [Node.js](https://nodejs.org/) 20+ y Rust
stable (vía [rustup](https://rustup.rs/)).

- macOS: también Xcode Command Line Tools (`xcode-select --install`).
- Windows: también las **Microsoft C++ Build Tools** — selecciona la carga de
  trabajo «Desarrollo de escritorio con C++» en el Visual Studio Installer.
  WebView2 viene preinstalado en Windows 11.

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # desarrollo, con recarga en caliente
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

La primera compilación tarda un poco porque compila las dependencias de Rust. Los
paquetes de Windows se generan en `src-tauri\target\release\bundle\`.

Los detalles de firma y la resolución de problemas están en la
[guía de inicio](../../docs/getting-started.md).

## Privacidad por diseño

- Todos los datos se quedan en tu máquina:
  - macOS: `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows: `%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- La base de datos es **SQLite sin cifrar** en esta fase. Para borrar el
  historial por completo, cierra Cliparo y elimina ese archivo.
- La aplicación instalada consulta GitHub al iniciarse y cada 15 minutos.
  Puedes desactivar la comprobación automática en la barra de menús o en la
  bandeja del sistema. Solo se descarga el paquete al pulsar el botón de
  actualización. Sin telemetría ni informes de fallos.
- En contextos seguros (campos de contraseña) Cliparo no abre el panel ni
  inyecta teclas: pegar con normalidad sigue igual.

## Documentación

| Guía | Contenido |
|---|---|
| [Primeros pasos](../../docs/getting-started.md) | Instalación, permisos, compilar desde el código, firma en macOS |
| [Uso de Cliparo](../../docs/usage.md) | El gesto, todos los atajos, búsqueda, fijar, ajustes |
| [Arquitectura](../../docs/architecture.md) | Cómo encajan el panel, el tap de eventos, el almacenamiento y el motor de pegado |
| [Preguntas frecuentes](../../docs/faq.md) | Permisos, entrada segura, Gatekeeper, ubicación de los datos |

> Las guías están por ahora solo en inglés; las traducciones son bienvenidas.

## Cómo contribuir

Aceptamos issues, mejoras de documentación y pull requests; lee antes
[CONTRIBUTING.md](../../CONTRIBUTING.md). Los problemas de seguridad deben
informarse en privado según [SECURITY.md](../../SECURITY.md).

## Limitaciones conocidas

- Las fichas de archivo muestran la extensión en lugar del icono del sistema.
- Linux / Wayland queda fuera de alcance: la intercepción global de teclas no es
  viable en el modelo de seguridad de Wayland.
- Las ventanas elevadas de Windows y algunos contextos de entrada segura no
  aceptan el pegado sintético.
- Todavía no hay interfaz de ajustes: `max_items`, `expire_days` y
  `excluded_apps` se ajustan en la tabla `settings` de la base de datos.

## Licencia

[MIT](../../LICENSE). Las dependencias de terceros y sus licencias están en
[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).
