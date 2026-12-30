# T-294 — Instalación a disco permanente de principio a fin: evidencia

Criterio (TICKETS.md): en la CI, instalar en un disco vacío, reiniciar la VM
en ese disco y comprobar que el sistema arranca, los paquetes de `pkg`
siguen y `/home` conserva un fichero creado antes; reinstalar sin petición
expresa no destruye `/home`.

## Qué faltaba

La instalación a disco ya funcionaba y la CI la probaba desde T-238
(`install N confirm` desde la ISO a un disco vacío; ese disco arranca en
BIOS y en UEFI, casos `inst-bios`/`inst-uefi` de `scripts/ci_boot.py`). Lo
que no estaba probado ni garantizado:

- que tras el primer reinicio en el disco siguieran los paquetes instalados
  con `pkg` y un fichero de `/home`;
- qué pasaba con `/home` al reinstalar: el instalador copiaba bloque a
  bloque la raíz en uso sobre el disco, así que el `/home` de la instalación
  anterior quedaba pisado por el de la raíz que se estuviera usando (en la
  ISO, el de la imagen: vacío de archivos del usuario).

## Cambio (`50c6797`)

`kernel/src/drivers/storage/installer.rs`:

- Antes de tocar el destino, si el disco ya tiene ext2 en la partición de la
  imagen (instalación anterior), se monta en sólo lectura en
  `/tmp/.portix-inst-destino` y su `/home` se copia a la raíz en uso
  (`/.portix-home-stage/home`), con permisos y dueños en lo posible,
  enlaces recreados y presupuesto de conservación (256 MiB y 8192 ficheros:
  la raíz en uso puede ser la RAM de la ISO). Si no se puede montar, leer o
  guardar, `install` aborta **antes** de escribir nada en el disco y dice
  cómo seguir.
- Tras copiar la raíz (la copia de bloques arrastra el stage al disco), el
  destino se monta en escritura y el `/home` guardado se restaura **sin
  pisar** lo que la raíz recién instalada ya tenga en `/home`; el stage se
  borra del disco y de la raíz en uso. Un fallo aquí es error de `install`
  (la copia terminó pero el /home no se pudo restaurar).
- `install N confirm fresco` es la petición expresa de no conservar: no
  guarda nada. El aviso previo de `install N` dice si el disco ya tiene una
  instalación cuyo `/home` se conservará.

Prueba (`scripts/install_persist_check.py`, caso `inst-persist` de
`ci_boot.py`, tras `inst-uefi`): servidor HTTPS local con el repo del build
en 10.0.2.2:8443; sesión desde el origen con `pkg update` + `pkg install
busybox-static` y dos ficheros de `/home` (`/home/portix-t294.txt` y
`/home/alice-t294/nota.txt`, creados antes de instalar para que viajen con
la copia de la raíz), `install N confirm`; reinicio en el disco (PID 1,
`run busybox` corre, ambos ficheros intactos); segunda sesión desde el
origen con `install N confirm` a secas sobre el disco ya instalado (debe
anunciar la restauración); segundo reinicio y comprobación del `/home`. En
el anfitrión se exige además la zona de arranque byte a byte igual a la de
`portix.img` (`install_check.boot_zone_mismatch`). El apagado entre
sesiones es `poweroff` por la consola (ACPI), con `terminate` de reserva.

La carpeta de prueba se crea con `run busybox mkdir`: el `mkdir` de la
consola del núcleo no usa el contrato VFS para la ext2 raíz (crea la
carpeta en la FAT de arranque y dice «[OK]»), así que el subdirectorio
nunca existía en la ext2. Es un defecto previo de la consola, ajeno a este
ticket; se deja anotado aquí.

## Verificación en el sandbox (sin xorriso)

Sin `xorriso` no hay ISO local; la comprobación usa `portix.img` como
origen con `snapshot=on` sólo en ese disco (las escrituras del destino sí
persisten; la imagen del anfitrión no se toca). El núcleo no distingue el
origen a la hora de instalar: es el mismo ejercicio menos el arranque desde
CD.

- Corrida completa en 102 s: las cuatro sesiones en verde. En la
  reinstalación, el stage guardó 6 ficheros (2 KiB) del `/home` del disco y
  se restauraron 2 (los marcadores); los otros 4 ya existían en el `/home`
  de la raíz recién instalada y manda el de la raíz instalada (merge sin
  pisar), como se diseñó. Log: «/home restaurado: 2 ficheros» y, en serie,
  `[INSTALL] home restaurado=2`; el disco arrancó y ambos marcadores
  conservaban su texto tras el segundo reinicio.
- Sonda aparte de `fresco`: `install N confirm fresco` instaló sin anunciar
  restauración, el marcador desapareció tras reiniciar y no quedó resto de
  `/.portix-home-stage` en el disco.

## Verificación en la CI (con la ISO)

Run **52827168459** (`50c6797`), workflow «Imágenes y release»: **verde
entero en 7 m 47 s**. El job «Construir imágenes» (7 m 11 s; en el run
anterior sin este caso duró 5 m 32 s) ejecutó `scripts/ci_boot.py` con
todos los casos, incluido `inst-persist` contra `portix.iso` con KVM: es
la confirmación que el sandbox no podía dar. En esa misma corrida la suite
rápida ISO también pasó (la intermitente 4058 no disparó; ver T-277).

## Notas

- T-121 («`instalar`, `persistencia`, `dmesg`, `depuracion` desde bash»)
  sigue abierto: su criterio es otro (desde bash) y no se ha verificado
  aquí.
- El presupuesto de conservación protege la raíz en uso cuando es la RAM
  de la ISO; un `/home` que no cabe aborta la instalación sin tocar el
  disco (con el mensaje que explica `fresco`), en vez de perderlo en
  silencio.
