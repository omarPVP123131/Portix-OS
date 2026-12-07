# RFC-0007 · Protecciones de seguridad por defecto

- **Estado:** Aprobada (2026-11-28: CSPRNG en la etapa A; mitigaciones siempre activas donde la CPU es vulnerable, sin interruptor)
- **Etapa:** A (generador aleatorio) y C (el resto)
- **Depende de:** RFC-0006 (SMAP exige que todo acceso a usuario pase por las copias)
- **Tickets:** T-059, T-067 … T-072
- **Sustituye / absorbe:** `DISENO_NUCLEO.md` §2.2 y principio 6

## Problema

| Protección | Linux | Portix hoy |
|---|---|---|
| NX | sí | sí |
| SMEP / SMAP / UMIP | sí | no |
| KPTI, Spectre, MDS | según CPU | no |
| ASLR (pila, `mmap`, PIE, vDSO) | sí | no: pila en `0x7F00_0000_0000`, `mmap` en `0x3000_0000_0000` |
| `getrandom` | CSPRNG | xorshift sembrado con `rdtsc` |
| `AT_RANDOM` (canario de pila y *pointer guard* de glibc) | aleatorio | **predecible** (contador del PIT) |
| Guardas en las pilas del núcleo | sí | no |
| W^X del núcleo | sí | sin verificar |

Parte de la ventaja medida frente a Alpine (`stat` ×0,28, `open` ×0,30, `fork` ×0,60) es
trabajo que Portix no hace.

## Propuesta

1. **Etapa A:** CSPRNG (RDSEED/RDRAND + jitter de TSC, expandido con ChaCha20) para
   `getrandom`, `/dev/urandom` y `AT_RANDOM`.
2. **Etapa C:** SMEP y UMIP (casi gratis); SMAP con `stac`/`clac` solo dentro de las copias
   de RFC-0006; W^X del núcleo con una prueba que recorre sus tablas; páginas de guarda en
   las pilas del núcleo; ASLR con la entropía de (1); índice de syscalls con
   `array_index_nospec`; KPTI y `verw` **solo en las CPU vulnerables** (se lee de CPUID/MSR).
3. **Línea base rehecha con todo activo**; hasta entonces no se publica «más rápido que Linux».

## Lo que NO se copia de Linux

Las mitigaciones de Linux son opciones de arranque que se pueden apagar. Aquí son el
estado por defecto, y apagarlas exige un perfil explícito y marcado.

## Preguntas para el usuario

1. ¿Las mitigaciones se pueden apagar (como `mitigations=off` en Linux) o nunca?
2. KPTI cuesta mucho en las CPU vulnerables (Intel antiguas). ¿Siempre en esas CPU, o solo en el perfil servidor?
3. ¿El generador aleatorio en la etapa A (antes que todo lo demás) te parece bien?

## Decisiones

- **2026-11-28 · Pregunta 3 → sí:** el generador aleatorio seguro (`getrandom`, `/dev/urandom`, `AT_RANDOM`) va en la etapa A (T-059).
- **2026-11-28 · Preguntas 1 y 2 → mitigaciones siempre activas donde la CPU es vulnerable, y no se
  pueden apagar.** Cada mitigación (KPTI, MDS, Spectre v1/v2…) se activa según lo que la CPU
  declare (CPUID y `IA32_ARCH_CAPABILITIES`), sin parámetro de arranque para apagarlas. En una CPU que
  no es vulnerable no se paga nada. La línea base (T-072) se mide con ellas activas.

## Criterio de aceptación

Prueba que lee CR4/EFER y verifica cada bit; dos arranques con direcciones distintas;
`AT_RANDOM` distinto en cada `execve`; línea base KVM publicada con todo activo.
