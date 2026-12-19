# Contribuir a Portix OS

> **Estado:** vigente · **Depende de:** [RFC-0001](docs/plan/rfc/RFC-0001-gobierno.md), [RFC-0024](docs/plan/rfc/RFC-0024-reglas-de-ingenieria.md) · **Revisado:** `99a44b4`

Portix es un kernel x86_64 escrito en Rust freestanding — sin libc, sin Linux, sin abstracciones innecesarias.
Contribuir aquí significa trabajar directamente sobre el hardware: bootloaders en ASM, drivers en Rust `no_std`, gestión de memoria manual.

Es exigente. También es de los proyectos más interesantes en los que puedes trabajar.

---

## Tabla de contenidos

- [Contribuir a Portix OS](#contribuir-a-portix-os)
  - [Tabla de contenidos](#tabla-de-contenidos)
  - [Antes de empezar](#antes-de-empezar)
  - [Primeros pasos](#primeros-pasos)
  - [Configuración del entorno](#configuración-del-entorno)
    - [Dependencias](#dependencias)
    - [Compilar y probar](#compilar-y-probar)
  - [Flujo de Pull Request](#flujo-de-pull-request)
    - [1. Fork y rama](#1-fork-y-rama)
    - [2. Desarrolla y prueba](#2-desarrolla-y-prueba)
    - [3. Abre el Pull Request](#3-abre-el-pull-request)
    - [4. Revisión](#4-revisión)
  - [Convenciones de commits](#convenciones-de-commits)
    - [Formato](#formato)
    - [Tipos](#tipos)
    - [Ejemplos](#ejemplos)
  - [Reglas de código](#reglas-de-código)
    - [Zonas críticas: pregunta antes](#zonas-críticas-pregunta-antes)
  - [Reportar bugs](#reportar-bugs)
  - [Comunicación](#comunicación)

---

## Antes de empezar

Antes de abrir un PR, confirma que:

- [ ] Leíste este documento completo
- [ ] `python3 scripts/check_repo.py` termina sin errores
- [ ] Tu cambio compila con `python3 scripts/build.py --no-run`
- [ ] Probaste en QEMU (`python3 scripts/build.py` y, si afecta al arranque, `--mode=uefi`, `--mode=iso` y `python3 scripts/ci_arranque.py`)
- [ ] Los mensajes de tus commits siguen el formato definido abajo
- [ ] No modificaste zonas de arquitectura crítica sin abrir un Issue primero

Si tienes dudas sobre si un cambio encaja con el proyecto, **abre un Issue antes de escribir código**.
Es mejor discutir el enfoque primero que reescribir un PR completo.

---

## Primeros pasos

El trabajo está en el [plan maestro](docs/plan/PLAN_MAESTRO.md): cada ticket de
[`TICKETS.md`](docs/plan/TICKETS.md) en estado «Listo» tiene una RFC aprobada y un criterio de hecho
que puede fallar. Buenos puntos de entrada:

| Área | Dificultad | Dónde |
|------|-----------|-------|
| Corregir los avisos de compilación del núcleo y compilar con `-D warnings` | Baja | T-096 |
| Que `chdir` a una ruta que no existe dé `ENOENT`, como Linux | Baja | T-180 |
| `/proc/*/mountinfo` con los ids reales de la tabla de montajes | Media | T-158 |
| Que el planificador respete el nice (medir el reparto de CPU) | Media | T-155 |

La consola del núcleo no gana órdenes nuevas: se queda en consola de texto
([RFC-0015](docs/plan/rfc/RFC-0015-escritorio-unico.md)); las herramientas van en Ring 3.

---

## Configuración del entorno

### Dependencias

Están en [`PREREQUISITES.md`](PREREQUISITES.md): un bloque por sistema que se copia entero desde la
raíz del clon. Cada sección marcada **Probada** la ejecuta tal cual el job «Plataformas» de la CI en
un contenedor limpio (o en un runner de macOS) hasta `build.py --no-run` (T-192), así que no se
copia aquí un resumen que se quede atrás. En Windows, WSL 2 con la sección Debian/Ubuntu.

### Subir de nightly

El nightly va fijado en [`rust-toolchain.toml`](rust-toolchain.toml) (T-219). Con
`#![deny(warnings)]`, un nightly nuevo puede traer lints que rompen el build, así que subirlo es un
commit propio:

- solo `rust-toolchain.toml` y lo que haga falta para que compile sin avisos con el nuevo;
- la primera línea del mensaje dice «nightly» y el commit lleva `[suite completa]`, por ejemplo
  `Nightly: 2026-12-15 → 2027-01-10 [suite completa]`.

La CI lo comprueba en cada push (`scripts/toolchain.py --comprobar-push`), y `check_repo.py` falla si
algo del repo pide otro nightly (`scripts/toolchain.py --comprobar`).
Cada job de la CI que compila Rust lo instala con `scripts/toolchain.py --instalar`. Esa orden
comprueba que el toolchain quedó entero y, si no, lo desinstala y lo reintenta hasta 3 veces (T-259).

### Compilar y probar

```sh
# Comprobaciones rápidas del repositorio
python3 scripts/check_repo.py

# Compilar sin lanzar QEMU
python3 scripts/build.py --no-run

# Compilar y lanzar en modo BIOS o UEFI
python3 scripts/build.py
python3 scripts/build.py --mode=uefi

# Limpiar artefactos
python3 scripts/build.py --clean
```

La salida serie del núcleo va a `serial.log` (en el directorio desde el que
lanzas `build.py`). Con `--display=headless` sale en la terminal (`-serial stdio`).

**Workspaces con cuota:** conserva una sola copia persistente del repositorio y únicamente su código/documentación fuente. No dejes imágenes, paquetes descargados, logs, `target/`, toolchains ni otros artefactos en ese Workspace. Ejecuta la build desde una copia temporal fuera de él y borra esa copia al terminar:

```sh
tmp=$(mktemp -d /var/tmp/portix-build.XXXXXX)
tar --exclude=.git --exclude=build --exclude=target -cf - . | tar -xf - -C "$tmp"
(cd "$tmp" && python3 scripts/build.py --no-run --no-vm --no-iso)
# Los artefactos quedan en $tmp/build, fuera del Workspace.
```

`scripts/sonda_t021_espacio.py` aplica la misma regla y rechaza un `--work-dir` situado dentro del repositorio.

---

## Flujo de Pull Request

### 1. Fork y rama

```sh
# Clona tu fork
git clone https://github.com/<tu-usuario>/portix-os.git
cd portix-os

# Crea una rama descriptiva para tu cambio
git checkout -b t-180-chdir-enoent
```

Nombra la rama por su ticket (`t-NNN-descripcion-breve`).

### 2. Desarrolla y prueba

- Haz commits atómicos — un commit, una cosa
- Prueba en QEMU antes de subir (`python3 scripts/build.py`, que arranca `portix.img` en BIOS, como mínimo; `--mode=uefi` si tocaste el cargador UEFI y `--mode=iso` si tocaste la ISO)
- Si tu cambio afecta memoria o drivers, revisa también la salida serie (`serial.log`, o la terminal con `--display=headless`)

### 3. Abre el Pull Request

Al abrir el PR incluye:

```
## ¿Qué hace este PR?
Descripción clara del cambio.

## ¿Por qué es necesario?
Contexto del problema que resuelve o la función que añade.

## ¿Cómo se probó?
- [ ] Compila sin errores
- [ ] Probado en QEMU (BIOS, `--mode=raw`)
- [ ] Probado en QEMU --mode=iso, si toca la ISO
- [ ] Probado en QEMU --mode=uefi
- [ ] No rompe funcionalidad existente

## Notas adicionales
Decisiones de diseño, limitaciones conocidas, etc.
```

### 4. Revisión

- Los PRs se revisan por Omar Palomares
- Puede haber rondas de feedback — es normal y parte del proceso
- Un PR que pase la revisión se integra a `master`

---

## Convenciones de commits

El título empieza por el ticket y dice qué cambia, en español y en frases
normales (sin el formato `tipo(alcance):`):

```
T-NNN: qué cambia, dicho para quien lee el historial [suite completa]
```

- `[suite completa]` al final pide a la CI la suite entera y la certificación
  del total; la lleva todo commit que cambie código o pruebas de un ticket.
- Al cerrar un ticket, un segundo commit deja el registro con la cifra que
  certificó la CI: `T-NNN: registro de la certificación <total>/<total>/0 (run …)`.
- Los cambios del plan sin código empiezan por `Plan:`; los de la CI, por `CI:`.
- Si hace falta contexto (causa, medida, qué se descartó), va en el cuerpo,
  separado por una línea en blanco.

Ejemplos reales del historial:

```
T-232: preversiones 2.2.0-alpha.N por ticket certificado (subir_version.py --alpha, PORTIX_VERSION_PRE, runner y verificar_estado las aceptan, el tag publica pre-release con la ISO); primera 2.2.0-alpha.1 [suite completa]
T-259: la CI instala el nightly fijado antes de usarlo, con reintentos
T-189: permisos de ficheros con la regla de Linux [suite completa]
Plan: T-186 (IPC nativa en contexto de interrupción, P2), T-187 (access sin el modo, P2) y T-188 (bind sin EADDRINUSE y vmsplice con 0 segmentos, P3), etapa 0
CI: reintento de la suite de T-174 (apt falló en el trozo base de la run 48654568293) [suite completa]
```

---

## Reglas de código

Las reglas que se exigen a cada cambio están en
[RFC-0024](docs/plan/rfc/RFC-0024-reglas-de-ingenieria.md), y la guía de estilo en
[`CODING_STANDARDS.md`](docs/CODING_STANDARDS.md). En corto:

- El núcleo es `no_std` y sin crates externas: `alloc::vec::Vec` y `core::…`, nunca `std::`.
- Un cambio está hecho cuando compila, pasan las pruebas de su ticket y queda en el `CHANGELOG.md`.
- Sin `unwrap`/`expect` alcanzables desde un programa: el calendario lo fija RFC-0006.
- Explica cada `unsafe` con un comentario `// SAFETY:`: es obligatorio en el código nuevo y en el que toques (RFC-0024); `scripts/verificar_reglas.py` falla si no (T-214).
- El C compila con `-Wall -Wextra -Werror`; un `.c` nuevo va al inventario de `scripts/c_del_repo.py`, que falla si no (T-216).
- Los nombres del código van en inglés; los comentarios, la documentación y los textos de pantalla, en español (regla 12 de RFC-0024). La traducción de cada término está en el [glosario](docs/GLOSARIO_CODIGO.md). Ningún fichero pasa de 800 líneas. `scripts/code_order.py` falla con un identificador nuevo en español o con un fichero que crece por encima del tope; lo que ya había está congelado en `scripts/deuda_nombres.txt` y `scripts/deuda_tamano.txt` y sale de ahí cuando su zona se reordena, con `--actualizar-deuda` (RFC-0026, T-260).

### Zonas críticas: pregunta antes

Un error en estas zonas no da aviso: produce un triple fallo o corrompe memoria de todo el sistema.
Cualquier cambio aquí requiere **abrir un Issue primero** y esperar aprobación (regla 5 de RFC-0024):

| Zona | Motivo |
|------|--------|
| `boot/` (MBR, `stage2`, cargador UEFI) | rompe el arranque en BIOS, en UEFI o en ambos |
| `kernel/linker.ld` | la imagen del núcleo y la mitad superior dependen de él ([`MEMORY.md`](docs/MEMORY.md)) |
| `kernel/src/arch/` (GDT, IDT, ISR, SMP) | los errores aquí son triples fallos silenciosos |
| `kernel/src/mem/` | un fallo del asignador corrompe la memoria de todo el núcleo |

Cambiar el diseño de cualquier parte (ABI, seguridad, qué se toma de Linux) es una decisión que
se propone como RFC ([RFC-0001](docs/plan/rfc/RFC-0001-gobierno.md)).

---

## Reportar bugs

Antes de abrir un issue de bug, comprueba que no existe ya uno similar abierto.

Usa esta plantilla al reportar:

```
**Versión de Portix:** (ej. v2.1.1; la muestra `uname` o el banner de arranque)
**Sistema host:** (ej. Debian 13, Ubuntu 26.04 en WSL 2, macOS 15)
**Modo de arranque:** (BIOS / UEFI / ambos)

**Descripción del problema**
Qué ocurre y qué se esperaba que ocurriera.

**Pasos para reproducir**
1. Compilar con `python scripts/build.py --mode=iso`
2. ...
3. El kernel hace panic en ...

**Salida serial (si está disponible)**
Pega aquí la salida serie (`serial.log`, o la terminal con `--display=headless`).

**Notas adicionales**
Cualquier contexto relevante: si ocurre solo en QEMU, solo en hardware real, etc.
```

Etiqueta el issue con `bug`. Si el bug produce un kernel panic, añade también `kernel-panic`.

---

## Comunicación

- **Issues** — para bugs, propuestas de features y preguntas técnicas (usa el tag `question`)
- **Pull Requests** — para cambios concretos con código

Toda contribución, por pequeña que sea, es bienvenida.

---

**Portix OS** · Desarrollado por Omar Palomares Velasco · Licencia GPL v3
