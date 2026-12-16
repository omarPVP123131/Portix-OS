# `legacy/`: archivo

Código que ya no forma parte de Portix y se guarda solo como referencia histórica (RFC-0024,
regla 11; T-222). Nada de aquí se compila, se ejecuta ni entra en la imagen, y las comprobaciones
del repositorio no lo miran: `scripts/codigo_vivo.py` (código que no corre en la CI) y
`scripts/c_del_repo.py` (C con `-Werror`) lo dejan fuera a propósito.

| Directorio | Qué es |
|---|---|
| [`c_archive/`](c_archive/README.md) | los prototipos en C de las primeras fases, antes de pasar a Rust |

Lo demás que dejó de usarse no se archiva aquí: se borra y git lo conserva. Lo que borró T-222
(sondas y diagnósticos de tickets cerrados, la libc y las apps C de antes de T-029, las cadenas de
compilación de Windows) está listado en [`docs/evidencias/t222/antes.md`](../docs/evidencias/t222/antes.md),
con la orden para recuperar cada pieza.
