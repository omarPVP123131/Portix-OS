# Defectos colaterales encontrados durante la Fase C

Registro de fallos que no son el cuelgue de CMake pero que estorban al
diagnóstico (y que en un ecosistema real también estorban al usuario). Se
anotan aquí para no perderlos; cada uno lleva el sitio del código y la línea.

## 1. `mkdir` ignora las opciones y toma el primer argumento como ruta

`userland/bin/mkdir/src/main.rs:7-24` sólo lee `argv[1]` y no interpreta
opciones. `mkdir -p /root/mini` crea un directorio llamado **`-p`** en el
directorio actual y no crea `/root/mini`; el comando sale con código 0, así que
el fallo pasa inadvertido.

Efecto en el diagnóstico: el proyecto de prueba quedó sin directorio y CMake
respondió `The source directory "/root/mini" does not exist`, que parece un
fallo de CMake y no del `mkdir`.

Arreglo propuesto: recorrer `argv` como cualquier implementación POSIX
(`-p`, `-m MODO`, `--`), llamar a `mkdir` por cada ruta y no considerar éxito
si alguna falla.

## 2. `curl -o` no crea el directorio destino y pierde el errno

`[CURL-FAIL] no se pudo escribir '/root/mini/CMakeLists.txt' (errno 2)` — es
ENOENT y es correcto en POSIX (el padre no existe), pero el mensaje dice "no se
pudo escribir" y no "no existe el directorio". Además el proceso sigue con
código 1 sin indicar el camino que sí funcionaría.

No es un fallo del núcleo; es un mensaje que induce a error al diagnosticar.

## 3. `/tmp` no admite `mkdir` en el invitado

`/tmp` existe en la imagen (devfs) pero `mkdir /tmp/mini` no crea nada utilizable
para CMake. Todos los proyectos de prueba deben vivir fuera de `/tmp`
(`/root/...`), y las herramientas de diagnóstico no deben asumir lo contrario.

## 4. `pkg deb-add` falla al despachar `g++-14` si falta space en el disco de trabajo

Durante la primera pasada, `[DEB-T] g++-14: 22 KB … (5 ficheros)` y a
continuación `[DEB] cache sin .deb`: el paquete se marcó como despachado sin
extraer. Con el disco de pruebas de 2 GiB y 64 MB de FAT de arranque la
instalación completa (cmake + ninja + g++) sí cabe; la diferencia es que el
primero corría con la imagen de 72 MB del build por defecto.

## 5. Matar QEMU corrompe la imagen de trabajo

Si se mata QEMU mientras el invitado escribe (paquetes, ext2), la copia privada
queda incoherente y ya no arranca (`boot PID1: False`). **Nunca matar QEMU**: el
runner debe cerrar con `close()` y la sonda debe hacer `sync` dentro del invitado
antes. Se comprobó dos veces.

## 6. `PortixHeadlessRunner` no libera el puerto 18443 al ser matado

Un proceso abandonado impide arrancar la siguiente pasada
(`Could not set up host forwarding rule`). Antes de lanzar una sonda hay que
comprobar que no queda ningún `qemu-system` ni `diag_cmake_autogen.py`.
