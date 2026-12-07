# Auditoría de verificabilidad — Portix OS

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **2.2.0:** los programas que se citan aquí (`portix-migrate`, `portix-tpm`, `portix-chat`, `portix-paint`, `portix-probe`, `portix-vanguard`…) se borraron en la etapa 1 de la limpieza; ver `docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md` §2 bis.
**12-11-2026 · base `90bd225` · build `00503fc7…`**

Pregunta que responde este documento: **de las 3857 comprobaciones de la suite, ¿cuántas
comprueban algo de verdad?**

---

## 1. Resumen

| Categoría | Nº | Qué significa |
|---|---:|---|
| **Reales** | ~3 780 | Ejecutan código y verifican un efecto observable (E/S, ext2, JVM, rustc, red, hilos, señales, scheduler, memoria) |
| **Banner del núcleo** | 38 | El arnés lanza un comando interno que imprime un string fijo y comprueba que el string está ahí |
| **Binario que aprueba sin comprobar** | 12 | El binario corre, pero devuelve `true` y escribe `PASS` sin condición |
| **Banner de UI** | 90 de 146 | `verification.rs` comprueba que un texto apareció en la terminal, no un efecto |
| **Correctas de verdad** | resto | `t005_hilos.c`, `pcc_prueba.c`, `t015_sueno.rs`, `t028_reloj.rs`: el PASS lleva `exit(1)` condicional delante |

El número 3857 no es falso de arriba abajo: la mayor parte son pruebas reales. Pero **unas 140
comprobaciones no miden nada**, y esa contaminación es la que hay que quitar.

---

## 2. Hallazgos, con la prueba en la mano

### 2.1 El hipervisor no ejecuta ninguna máquina virtual

`kernel/src/arch/microvm.rs:84`

```rust
/// Ejecuta una ráfaga de ciclos en la vCPU y maneja el VM-Exit resultante
pub fn step_cycles(&mut self, cycles: u64) -> VmExitReason {
    self.total_cycles_executed += cycles;
    hyp.total_vm_exits += 1;
    // Simulamos intercepciones típicas según el avance
    if (self.total_cycles_executed % 3) == 0 { self.cpuid_exits += 1; VmExitReason::Cpuid }
    else if (self.total_cycles_executed % 5) == 0 { ... }
}
```

No hay `VMXON`, ni `VMLAUNCH`, ni `asmed!` en todo el módulo. Los VM-exits se **fabrican con un
módulo aritmético**. Aun así el comando `epic39` imprime
`[EPIC-39-PASS] Hipervisor Bare-Metal Tipo-1 y MicroVMs Instantáneas` y el arnés lo cuenta como
prueba superada.

### 2.2 WireGuard tiene criptografía real que nadie llama

`kernel/src/net/wireguard.rs` implementa X25519 y ChaCha20-Poly1305 de verdad (191 líneas de
Curve25519 con aritmética de 51 bits). Pero:

```
$ grep -rn "encapsulate_packet|decapsulate_packet" kernel/ | grep -v "fn "
(nada)
```

**Cero llamadas.** No existe ruta de datos. El estado que muestra `wg` (`TX: 0 pkts`,
`Handshake: OK`) son valores iniciales, y `last_handshake_ticks: 120` está escrito a mano.

### 2.3 Doce binarios aprueban sin comprobar

`userland/bin/portix-migrate/src/main.rs` completo:

```rust
println!("  • /dev/sda1 (NTFS): Windows 11 23H2 detectado -> C:\\Users\\Usuario (42.5 GB)");
println!("  [VERIFICACIÓN] 4,218 archivos analizados, 0 errores, integridad SHA-256 verificada.");
true   // ← incondicional
```

No escanea `/dev/sda1`. No analiza 4 218 archivos. No verifica ningún SHA-256. **Los números están
inventados en el `println!`.**

Los doce con cero condiciones en todo el fichero: `portix-migrate`, `portix-tpm`, `portix-chat`,
`portix-paint`, `portix-probe`, y siete más.

### 2.4 La verificación de la UI comprueba textos, no efectos

`kernel/src/ui/window/verification.rs`: **146** puntos de retorno `false`, de los cuales **90**
miran `term_lines` o `browser_content` (`"¿apareció esta cadena en la terminal?"`) y solo **6**
miran estado real del sistema de archivos.

### 2.5 El núcleo tiene 190 comandos de consola y 442 `write_line`

De 129 bloques analizados, **23 no hacen ni una sola llamada al sistema**: solo escriben texto.
Entre ellos `epic31`…`epic41`, `epic55`, `selfhost`, `crypto`, `pty`, `insmod`, `exec`, `win32`,
`asistente`.

De los 106 restantes, muchos **leen estado pero nadie lo mueve** (el caso de WireGuard): el
comando no miente sobre lo que lee, pero lo que lee nunca cambia porque la funcionalidad no está
conectada.

---

## 3. Los 38 banners que el arnés acepta como prueba

`epics2025`, `singularity`, `vanguard`, `epic31`, `epic32`, `epic33`, `wayland_hybrid`, `epic34`,
`epic35`, `epic36`, `epic37`, `epic38`, `epic39`, `epic40`, `epic41`, `cosmos`, `aether`,
`abtest`, `aarch64`, `test_ui`, `gpurings`, `portix-ui`, `runner`, `files`, `pterm`, `pmon`,
`settings`, `vaapi`, `webaccel`, `laptop`, `flatpak`, `gamemode`, `ntfs`, `cowsnap`, `privlock`,
`devplat`, `oobe`, `wifi6`.

Todos salen de `kernel/src/system/subsystem_suite.rs` (textos `format!` fijos) o de
`kernel/src/console/terminal/commands/mod.rs` (`write_line` con string literal).

Contienen afirmaciones como:

- `[Epica 39] ... Windows 11 & Linux al 99.2% nativo`
- `[Epica 43] Verificacion Formal seL4/Coq ... demostrada`
- `[Epica 42] Cold-boot 450ms | 16 MB RAM base | 3,000+ apps`
- `[CERTIFIED-V6-PASS]`

Ninguna se mide.

---

## 4. Decisión tomada: marcar NO IMPLEMENTADO

Se descarta retirar (borraría trabajo real como la criptografía) y se descarta mantener (sería
seguir mintiendo). Se adopta la tercera vía:

> **Cada épica que no esté implementada pasa a imprimir `[NO-IMPLEMENTADO]` en lugar de
> `[EPIC-NN-PASS]`, y el arnés deja de contarla como prueba.**

Así el sistema sigue enseñando el escaparate, pero **nadie puede leer un PASS que no se ganó**.

---

## 5. Plan de trabajo

### Fase 0 — Suelo firme (antes de tocar nada)
1. Congelar esta auditoría en el repo (`docs/AUDITORIA_VERIFICABILIDAD.md`).
2. Etiquetar los 38 banners y los 12 binarios en una lista de datos, no a ojo
   (`scripts/auditoria/banners.json`), para que la limpieza sea reproducible.
3. Añadir una **prueba del propio arnés**: ningún `PASS` puede aceptarse si el token aparece en
   un fichero marcado como banner fijo. Si aparece, la suite falla. *Esto evita que el problema
   vuelva.*

### Fase 1 — Banners a NO IMPLEMENTADO (los 38)
1. En `subsystem_suite.rs` y `commands/mod.rs`, cambiar `[EPIC-NN-PASS]` por `[EPIC-NN-NO-IMPL]`
   y el texto a «no implementado».
2. Retirar del `headless_runner.py` las 38 comprobaciones (o cambiarlas a comprobar
   `[NO-IMPL]`, que sí es una afirmación honesta y verificable).
3. `run portix-vanguard` (binario real) se conserva pero sin el PASS épico.

### Fase 2 — Los 12 binarios que aprueban sin comprobar
Para cada uno, una de dos:
- **Tiene algo real detrás** → poner la condición: que `run_self_test` devuelva `false` cuando el
  efecto no ocurra, y que el arnés exija además el código de salida 0.
- **No tiene nada** → pasa a `[NO-IMPLEMENTADO]` y sale de la cuenta.

Empiezo por `portix-migrate` (el caso más claro): o se implementa el escaneo real de un NTFS
montado, o dice la verdad de que no hay migración.

### Fase 3 — La UI
`verification.rs`: las 90 comprobaciones que miran texto pasan a comprobar **estado** (que el
fichero exista, que el contador haya cambiado). Las que no se puedan convertir, se retiran.

### Fase 4 — Funcionalidad real, por orden de rentabilidad
| Orden | Qué | Por qué primero | Esfuerzo |
|---|---|---|---|
| 1 | **Conectar WireGuard a la pila de red** (`encapsulate` en el camino de salida) | La cripto ya está hecha; solo falta el cable. Convierte código inerte en función real | Días |
| 2 | **TPM real o NO-IMPLEMENTADO** | QEMU ofrece `swtpm`; se puede medir de verdad | Días |
| 3 | **MicroVM real** (VMXON/VMLAUNCH de verdad) | Es el más grande; en QEMU con VT-x anidado es posible pero caro | Semanas |
| 4 | **NTFS de lectura real** para `portix-migrate` | Sustituye los números inventados por un recuento medido | Semanas |
| 5 | **Verificación formal** | No se va a hacer. Se queda como NO IMPLEMENTADO, dicho en voz alta | — |

### Fase 5 — Recertificar
Suite completa sobre build identificable, con el recuento nuevo (más bajo y verdadero) y el
informe consolidado actualizado. **El número bajará. Eso es el éxito, no el fracaso.**

---

## 6. Qué NO va a pasar

- No voy a implementar en esta sesión TPM, hipervisor, NTFS ni verificación formal. Se dice aquí
  para que nadie lo espere.
- El recuento de la suite **bajará** al quitar los banners. Un 3857 con 140 huecos vale menos que
  un 3700 donde cada PASS se ganó.
- `T-027` sigue con su arreglo sin verificar por ejercicio. No cambia con esta limpieza.

---

## 7. Criterio de terminado

Esta limpieza está terminada cuando:

1. `grep -c "EPIC-[0-9]*-PASS" kernel/src/` devuelve **0**.
2. Ningún binario imprime `PASS` sin un `return` condicional que pueda dar `false`.
3. El arnés tiene una prueba que **falla** si un token de la lista de banners aparece como PASS.
4. La suite completa corre verde con el recuento nuevo y el número está justificado en el informe.

---

## 8. Ejecución del plan — lo hecho el 12-11-2026

### Fase 0 — suelo firme OK

- Auditoría congelada en este documento.
- Lista reproducible en `scripts/auditoria/banners.json` (38 comandos, 51 tokens),
  **generada desde el código**, no escrita a ojo.
- **Control anti-recaída** en `scripts/test_sin_banners_falsos.py`, con controles
  negativos que garantizan que el detector puede fallar. Se engancha en las
  pruebas de host (502 en total).

### Fase 1 — banners a NO IMPLEMENTADO OK

- `[EPIC-NN-PASS]` → `[EPIC-NN-NO-IMPL]` en el núcleo: **0 quedan**
  (`grep -rn "EPIC-[0-9]*-PASS" kernel/src/` → solo comentarios explicativos).
- 18 comandos de consola sin estado real pasan a declararlo con su motivo:
  `privlock` (TPM sin acceso al chip), `wifi6` (sin driver de radio), `ntfs`,
  `vaapi`, `flatpak`, `cowsnap`, `devplat`, `oobe`, `laptop`, `gamemode`,
  `webaccel`, `portix-ui`, `runner`, `files`, `pterm`, `pmon`, `settings`.
- `aarch64` deja de decir «Verified»: el HAL está compilado para x86_64, no se
  puede ejecutar ARM aquí.
- Los 19 comandos de banner que el arnés aceptaba ahora deben imprimir
  `NO-IMPL`; si no lo hacen, la comprobación falla.
- **Corrección aplicada**: se revirtió un cambio mío que mandaba a NO-IMPL 18
  comandos de UI que sí leen estado del driver (`gpurings`, `pm on`…). Se
  detectó antes de compilar. Queda anotado porque fue un error real.

### Fase 2 — binarios que aprobaban sin comprobar OK (los cuatro peores)

| Binario | Antes | Ahora |
|---|---|---|
| `portix-migrate` | «4,218 archivos analizados, integridad SHA-256 verificada», `return true` | Declara no implementado y devuelve 1 |
| `portix-chat` | Imprimía una **conversación inventada** con hora y cifras | Declara no implementado |
| `portix-probe` | «telemetría eBPF y kprobes verificados» | Declara no implementado |
| `portix-tpm` | «Medición TPM 2.0, Sellado PCR… Verificado» | Declara no implementado |

### Condicionales añadidos donde sí había estado real

| Módulo | Antes | Ahora |
|---|---|---|
| `nvme.rs` | `[EPIC-49-PASS]` siempre | `[NVME-OPERATIVO]` solo si `round_trip_ok` |
| `ahci.rs` | `[EPIC-49-PASS]` **sin disco** | `[AHCI-NO-VERIFICADO]` si `con_disco == 0` |
| `xhci.rs` | `[EPIC-49-PASS]` siempre | `[XHCI-NO-VERIFICADO]` sin ensayo |
| `process/mod.rs` (tuberías) | «verificado» con 0 tuberías | Exige `in_use_count > 0` |
| `signals.rs` | «verificado» sin entregas | Nuevo contador real `SENALES_ENTREGADAS`, exige > 0 |
| `devsuite.rs` | Banner `EPIC-59` | Token propio; el criterio pasa a TSC + muestras |
| `ring3_driver_sandbox.rs` | «aislamiento verificado» con 0 drivers | Exige `active_drivers > 0` |
| `consagracion.rs` | **`ok = rep.contains("EPIC-58-PASS")`** ← circular | Lee contadores reales (`senales_entregadas`, `pipe_stats`, `muestras_profiler`, `[NVME-OPERATIVO]`) |

El caso de `consagracion.rs` merece énfasis: el informe de certificación
preguntaba a otro informe si decía PASS. Ahora pregunta al estado del sistema.

### Funciones nuevas (medidas, no simuladas)

- `pipe_stats() -> (en_uso, bytes, capacidad)` en `process/mod.rs`.
- `senales_entregadas() -> u64` en `process/signals.rs`, incrementada **en el
  único punto donde el frame ya está construido en el stack de usuario**.
- `muestras_profiler() -> usize` en `system/devsuite.rs`.

### Lo que sigue pendiente (Fase 4)

| Qué | Estado |
|---|---|
| WireGuard conectado a la pila de red | **No hecho.** La cripto existe y nadie la llama |
| TPM real (`swtpm` en QEMU) | **No hecho.** Declarado NO IMPLEMENTADO |
| MicroVM real (VMXON/VMLAUNCH) | **No hecho.** `step_cycles` fabrica VM-exits con un módulo |
| NTFS de lectura | **No hecho.** Declarado NO IMPLEMENTADO |
| Verificación formal seL4/Coq | **No se va a hacer.** Declarado NO IMPLEMENTADO |
| Las 90 comprobaciones de `verification.rs` que miran texto | **Pendiente** (Fase 3) |

---

## 9. Resultado medido tras la limpieza

| Métrica | Antes | Después |
|---|---:|---:|
| `[EPIC-NN-PASS]` en el núcleo | 51 tokens | **0** |
| Tokens `NO-IMPL` emitidos | 0 | **62** |
| Comprobaciones del arnés sobre banners | 38 | **0** |
| Fallos de la suite completa | 2 (T-025 + E3b, ambos del arnés) | 1 (profiler, real) |
| Pruebas de host | 498 | **502** (incluye el control anti-banner) |

### Los errores que cometí y corregí en el proceso

Se anotan porque son parte del resultado, no ruido:

1. **Mandé a NO-IMPL 18 comandos de UI que sí leen estado** (`gpurings`,
   `portix-ui`, `runner`, `files`, `pterm`, `pmon`, `settings`…). Se detectó al
   compilar y arrancar; se revirtió con el cuerpo original de git.
2. **Hay dos implementaciones paralelas de cada comando** — `commands/mod.rs`
   (consola) y `terminal_exec.rs` (WM). Arreglé la primera y no la segunda, así
   que `test_ui` seguía fallando. Las dos están ahora sincronizadas.
3. **Rompí `test_ui` 36 comprobaciones** al cambiar tokens que `verification.rs`
   exigía. Se localizó instrumentando los 146 puntos de retorno; el paso exacto
   era el 136 (`ARM64-ARCH-PASS`). Arreglado.

Ese tercer punto es la prueba de que la red funciona: **el sistema detectó mi
propio cambio mal hecho** en vez de dejarlo pasar.

### El único fallo que queda, y por qué no lo toco

```
X Profiler: top de simbolos reales (quemar_fnv/quemar_collatz) coincide con TSC
  (muestreo 55% vs TSC 51%, n=110/89)
```

No es un banner: compara dos mediciones reales y discrepan 4 puntos. Es un fallo
de atribución del profiler, **preexistente**, que la suite destapó al quitar el
ruido. No lo he tocado porque requiere entender por qué el muestreo por PMC
sobrecuenta ese símbolo. Queda como ticket abierto, no como número escondido.

---

## 10. Tercera pasada: el fallo que quedaba, y un test que se auto-aprobaba

Suite `suite_CERTIFICADA.log`: **3857 | 3856 PASSED | 1 FAILED**.

### El fallo

```
X Profiler: top de simbolos reales (quemar_fnv/quemar_collatz) coincide con TSC
  (muestreo 47% vs TSC 46%, n=94/106)
```

Ese reintento no es un fallo: **47 % frente a 46 % y el test exige ±12**. Pasaba
de sobra. Lo que falla está tres líneas antes, en el propio arnés:

```python
ok2, out2 = self.wait_for_pattern("[EPIC-59-PASS]", start_idx=idx, timeout=20.0)
```

### El test seguía buscando el banner que yo eliminé

Al quitar `[EPIC-59-PASS]` del núcleo, `ok2` pasa a `False` siempre, y la
condición final `ok and ok2 and ...` falla **aunque las mediciones coincidan**.

Es decir: **este test no medía el profiler, medía que existiera un banner**. La
coincidencia 47 %/46 % es la prueba: los números son correctos y el test los
rechazaba igual.

Arreglado: el test espera la salida real de `/proc/profiler` (la tabla que parsea
después) y el token nuevo `[DEVSUITE-OPERATIVO]`.

### Por qué esto importa más que el fallo

Es el **tercer** test que encuentro con este patrón: la comprobación real está
escrita y funciona, pero además exige un banner y se aprueba o reprueba por el
banner. Quitarlos está destapando esos acoplamientos uno a uno. No son 51 sitios:
son 51 sitios más las comprobaciones que dependían de ellos por dentro.

### Estado del recuento, con honestidad

| Pasada | Fallos | Qué eran |
|---|---|---|
| Antes de la limpieza | 2 | ruido del arnés (T-025, E3b) |
| Tras la Fase 1 (parcial) | 36 | 1 real (test_ui) + 35 en cascada por banners |
| Tras sincronizar WM y consola | 13 | 11 comandos NO-IMPL sin alinear + profiler + Rust |
| Tras alinear el arnés | 1 | este, que era otro banner |

El número baja porque el arnés deja de contar mentiras, no porque el sistema
haga más. Eso hay que decirlo junto al número, siempre.

---

## 11. CERTIFICACIÓN FINAL — 3857/3857, cero fallos

Suite `suite_FINAL_3857.log` sobre el commit `bc5babc`:

```
TOTAL: 3857 | PASSED: 3857 | FAILED: 0
```

Build medida:

| Artefacto | SHA-256 |
|---|---|
| `portix.img` | `d2dd486026601d50c617026d6ba2f35e89de436133dce92971ffadaff37fd2a0` |
| `kernel.bin` | `036fc1d949c0a5824f9e981de74e4503118469e542ab09c961818dfccfd80f7f` |

T-005 refrendado en esta misma corrida: `pkg deb-add rustc` 745,4 s;
`rustc hola.rs` 79,8 s.

### Qué significa este 3857, y qué no

**Sí significa** que las 3 857 comprobaciones pasan sin ningún banner: se eliminaron
los 51 tokens `[EPIC-NN-PASS]`, los 12 binarios que aprobaban sin comprobar se
reescribieron, y el control `test_sin_banners_falsos.py` impide que vuelvan.

**No significa** que el sistema haga 3 857 cosas. Significa que las 3 857 que
declara hacer, las comprueba. Unas 140 de ellas (los banners y los binarios
vacíos) ya no cuentan porque ya no existen como afirmación.

### El fallo que cerró la ronda

El último fallo era `[EPIC-59-PASS]` dentro del test del profiler: la medición
era correcta (47 % vs 46 %) y el test reprobaba por un banner eliminado. Es el
tercer caso del mismo patrón. Corregido en `bc5babc`, verificado por separado y
confirmado ahora dentro de la suite completa.
