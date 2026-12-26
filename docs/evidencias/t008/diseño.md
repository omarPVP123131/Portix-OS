# T-008 · Drivers reiniciables en caliente en Ring 3 — Diseño

## Estado
Implementación en curso (L1: red e1000 → Ring 3, con proxy en kernel y supervisor).

## Criterio de aceptación (del histórico T-008)
`kill` del proceso del driver de red con una descarga en curso → el supervisor lo
relanza y `curl` vuelve a funcionar **sin reiniciar**; el núcleo no registra ningún fallo.

## Modelo: arquitectura híbrida (RFC-0002)
El driver de red NO se mueve entero a Ring 3. Lo que se delega:
- **Acceso al hardware** (registros MMIO del NIC, descriptores, IRQ): al proceso
  driver en Ring 3, por concesión (T-139) — `GRANT_DEVICE` (MMIO + IRQ), `MMAP_DEVICE`
  para mapear la región compartida y los registros.
- **Pila de red** (TCP/UDP/socket, estado de conexión): se queda en el kernel,
  igual que hoy (`net/tcp`, `net/socket`). Así las conexiones sobreviven a la muerte
  del driver: el estado vive en el kernel, no en el proceso.

## Diseño L1 (e1000)
### 1. Anillos compartidos en memoria física
- El kernel reserva una región **física contigua** para los descriptores y buffers
  del e1000 (los anillos actuales viven en `E1000` del kernel: `rx_descs`,
  `rx_buffers`, `tx_descs`, `tx_buffers`).
- Esa región se mapea:
  - en el **espacio kernel** (como hoy, para que la pila kernel ya pueda leerla), y
  - en el **espacio del proceso driver** (Ring 3), a un vaddr fijo, via
    `SYS_MMAP_DEVICE` sobre la región física. El MMIO del NIC también se mapea al
    driver por `SYS_MMAP_DEVICE`.
- Los descriptores son físicos (lo que el NIC necesita por DMA). El kernel y el
  driver comparten la misma región física; cada lado ve el otro por la memoria
  compartida (sin copia).

### 2. Proxy en el kernel (`drivers/net/proxy.rs`)
La pila kernel sigue hablando con `nic::send_packet` / `nic::poll_packet` (API
invariante). El proxy determina si hay un **driver Ring 3 activo**:
- **`send_packet(buf)`**: si hay driver activo, envía el paquete al anillo de TX
  compartido y avisa al driver por IPC (tipo `MSG_TX_PENDING`, "hay TX pendiente,
  ring the doorbell"). El driver escribe el descriptor + TDT en el NIC.
- **`poll_packet(buf)`**: si hay driver activo, el driver ya ha rellenado el buffer
  RX en la región comparida; el proxy lo lee de la región comparida (sin copia del
  driver). Alternativamente el proxy puede leer directamente los descriptores
  compartidos (el driver es quien actualiza el RDT).
- **Sin driver Ring 3**: comportamiento actual (kernel hace el polling del NIC,
  como hoy). Así el kernel arranca y funciona **sin** el driver Ring 3.

### 3. Proceso driver Ring 3 (`userland/bin/netdrv`)
1. `SYS_GRANT_DEVICE` al supervisor (root) para MMIO + IRQ del NIC.
2. `SYS_MMAP_DEVICE` de la región comparida (descriptores+buffers) y del MMIO.
3. `SYS_REG_IRQ` para rutar la IRQ del NIC a sí mismo (el ISR kernel llama a
   `notify_irq`, que encola un aviso en su buzón).
4. IPC al kernel: `MSG_DRIVER_UP` ("estoy vivo, actived el proxy").
5. Bucle:
   - `recv` IPC: `MSG_TX_PENDING` → rellenar descriptor TX, write TDT (doorbell).
   - aviso de IRQ → limpiar ISR (leer ICR), rellenar descriptores RX ya recibidos,
     avisar al kernel.
6. Si se muere, el supervisor lo relanza.

### 4. Supervisor en el kernel
Un mecanismo en el kernel (dentro de `net::`) que:
- Lanza el proceso driver (`elf_load_from_path_and_create_args("/bin/netdrv")`).
- Monitorea su muerte: cuando el pid del driver termina, **relanza** el proceso
  (el NIC queda donde el driver lo dejó; el nuevo driver re-inicializa su estado
  de software sobre la región comparida — el kernel no toca el hardware).
- Así `kill -9` del driver → el supervisor nota la muerte → relanza → el proxy
  vuelve a entregar paquetes y `curl` sigue.

### 5. IRQ
Hoy el e1000 es **polling** (`poll_packet`). Para L1 se añade:
- Configurar IMS/IMC del e1000 en el init kernel (para que la IRQ actived).
- ISR del NIC: leer ICR, y si la IRQ está rutada a un driver Ring 3, `notify_irq`.
- El driver Ring 3 limpia y gestiona. Sin driver, el kernel hace polling (como hoy),
  así no se depende de la IRQ para que la red funcione sin el driver.

## Envoltorios de Ring 3 existentes (no hay que escribir syscalls nuevas)
- `SYS_GRANT_DEVICE` (358), `SYS_REG_IRQ` (16), `SYS_MMAP_DEVICE` (21),
  `SYS_SEND` (14), `SYS_RECV` (15) — ya en `portix-rt`.
- Concesiones de T-139: `grant_covers` por proceso/dispositivo.

## Files afectados (esquema)
- `kernel/src/drivers/net/mod.rs` — registrar el driver/supervisor en init.
- `kernel/src/drivers/net/proxy.rs` — **nuevo**: proxy kernel, región comparida.
- `kernel/src/drivers/net/e1000.rs` — levantar la región comparida; init IRQ; sin driver, polling.
- `kernel/src/ipc.rs` — tipos de mensaje (opcional, usar constantes en proxy).
- `userland/bin/netdrv/` — **nuevo**: proceso driver Ring 3 (Cargo.toml + main.rs).
- `userland/Cargo.toml` — añadir `bin/netdrv` al workspace.
- `scripts/test_posix/src/suite/...` — TEST: kill driver con descarga, curl vuelve.

## Prueba (TEST de la suite, CI con KVM)
1. Arrancar con el driver Ring 3 activo (supervisor lo lanza).
2. Descarga en curso (`curl` a un servidor local o HTTP loopback).
3. `kill` (o SIGKILL) el pid del driver.
4. Ver que el supervisor relanza (un nuevo pid del netdrv) y que `curl` **vuelve
   a funcionar** sin reiniciar, sin fallos en el kernel.
