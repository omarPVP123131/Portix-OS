# T-173 · salida ANTES del arreglo

Núcleo de `3d963e6` sin el arreglo, solo con las pruebas nuevas de `test_posix` (TEST 4967 de T-173 y 4966 de T-171, en la misma tanda; el resumen está en [`../t171/antes.md`](../t171/antes.md)). `headless_runner.py --solo posix`, 2026-11-28.

Montaje:
- un destino de root y otro de 1001/1001/1001, que esperan una orden y después cuentan los mensajes de su buzón;
- un emisor de 1001/1001/1001, que envía a los dos;
- root, que envía al de 1001.

Lo que muestra la prueba: el mensaje de uid 1001 al proceso de root se encoló (`SYS_SEND` devolvió 0 y el buzón de root tiene 1 mensaje). `SYS_SEND` no miraba credenciales.

Los envíos permitidos (1001 a un proceso propio y root a uno de 1001) ya llegaban: el buzón de 1001 tiene sus 2 mensajes.

```
[T4967-SONDA] SYS_SEND 1001->root=0 1001->1001=0 root->1001=0; buzon de root=1 buzon de 1001=2 (esperado -1, 0, 0; 0 y 2)
[TEST 4967] FAIL: fallos_sonda=0x3 (bits: 0 1001->root no dio EPERM, 1 el buzon de root recibio algo, 2 1001->1001 fallo, 3 root->1001 fallo, 4 el buzon de 1001 no tiene 2 mensajes, 5 sin montaje)
```
