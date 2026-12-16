# T-233 · ANTES del cambio

Árbol de `87e7f6e`, 2026-11-28.

## TEST 2772 fallaba sin decir por qué

La suite rápida local fallaba siempre en TEST 2772 (2810/2811, `/var/tmp/log_t220.txt`), con
`wr=false, rd=false` y ninguna traza del núcleo. La CI tampoco se libraba: la «Suite rápida — ring3»
falló en los 18 push consultados, desde `4b26155` hasta `00ed405` (run 49678288888). Siempre con
2686/2685/1, y el fallo era TEST 2772. No era intermitente. La suite completa la pasaba porque en
sus trozos `test_posix` no comparte arranque con `pvi --test`.

## El errno

Con la prueba escribiendo el error de cada llamada (y el modo de `/tmp`), la suite rápida local:

```
[TEST 2772] editor persistence failed: wr=false, rd=false (write=Some(-13), read=None, /tmp modo=41777)
```

`write` → `-13` (EACCES). `read` no falla (`None`), pero lee otro contenido: el fichero ya existía.

## La causa

- La sección del cargador ELF de la suite rápida (`scripts/headless_runner.py`) lanza
  `run pvi --test` como root antes de `test_posix`, en el mismo arranque (`RAPIDA_TROZOS["ring3"]`).
  `pvi` escribe `/tmp/pvi_out.txt` con `portix_rt::fs::write` (`userland/bin/pvi/src/main.rs:61`),
  y el fichero queda `0644` y de root.
- TEST 2298 deja el proceso principal de `test_posix` como 1001 (`sys_setresuid(1001, 1001, 1001)`),
  y TEST 2772 viene después.
- Desde T-189 el núcleo aplica los permisos: abrir para escribir un `0644` ajeno da EACCES, como en
  Linux. Y en `/tmp` (1777, con el bit pegajoso) 1001 tampoco puede borrarlo.

La prueba dependía de quién hubiera pasado antes por `/tmp`. El núcleo hacía lo correcto.
