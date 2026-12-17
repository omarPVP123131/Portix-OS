# T-226 · DESPUÉS: DOOM se juega dentro de `portix-wm`

Commit `13075b3`, sonda gráfica run
[49651514872](https://github.com/omarPVP123131/Portix-OS/actions/runs/49651514872), job `doom`
(QEMU con KVM), 2026-12-15. Antes: [`antes.md`](antes.md). Intentos fallidos:
[primero](primer-intento.md) (SDL2 sin GL) y [segundo](segundo-intento.md) (el compositor cortaba
el primer frame negro).

## Sonda (anotaciones del job, tal cual)

```
[MEDICION 1] icono_sin_doom=True
[MEDICION 2] instalado_dentro=True (156s)
[MEDICION 3] timedemo=True frame=True captura=True gametics=7117 realtics=2736 fps=91.0
[SCREENSHOT] DOOM-TIMEDEMO.png ok=True bytes=110598 colores=2313 (minimo 16) qmp=b'{"return": {}}\n'
[MEDICION 4a] icono_lanza_y_pinta=True frame=True colores=1310 pixeles_cambiados=64341
[SCREENSHOT] DOOM-ESCRITORIO.png ok=True bytes=127706 colores=2167 (minimo 16) qmp=b'{"return": {}}\n'
[SCREENSHOT] DOOM-ESCRITORIO-2.png ok=True bytes=110496 colores=2043 (minimo 16) qmp=b'{"return": {}}\n'
[RESUMEN DOOM] 1_icono_sin_doom=True 2_instalado_dentro=True 3_timedemo=True 4a_icono_lanza_y_pinta=True 4b_teclas_y_salida_limpia=True fps=91.0 (rc=0)
```

Qué mide cada línea (`scripts/sonda_doom.py`):

1. **Icono sin DOOM:** con DOOM sin instalar, el icono explica cómo hacerlo en vez de fallar.
2. **Instalado dentro:** `pkg deb-add chocolate-doom freedoom` y `pkg deb-add libegl1 libgles2
   libopengl0` dentro de Portix, desde Debian trixie. Después, `ls` del binario, las dos IWAD y las
   tres bibliotecas de GL.
3. **Timedemo de DEMO1:** 7117 gametics en 2736 realtics = 91 fps con llvmpipe, con su captura.
4. **a.** El icono lanza el juego y dos capturas de su ventana, separadas 3 s, difieren (64341
   píxeles cambiados, 1310 colores en la región). **b.** Solo con teclas que entrega el compositor
   (clic, `q`, `q`, Enter, `y`), se sale por «Quit Game» y el proceso termina con estado 0.

## Suite

**3175/3175/0** en la run
[49655567467](https://github.com/omarPVP123131/Portix-OS/actions/runs/49655567467) (`e74b754`,
el mismo árbol que `13075b3`). La run 49651514776 de `13075b3` dio 3174/3175: `[T-011] bench del
nucleo` falló una vez en el trozo ring3 y pasó en la repetición (anotado en T-221). En local no hay KVM: la suite rápida dio 2810/2811 con el
arreglo del compositor (el fallo, TEST 2772, solo sale en local y va a T-233).

## Lo que queda

- Sin sonido hasta T-184/T-117 (`-nosound`).
- T-234: el primer `configure` de `portix-wl` impone 250x250 a todos los clientes. En el segundo
  intento, el primer frame de DOOM llegó a 320x250 en vez de 640x480. Se juega igual; el tamaño va
  con el pulido del escritorio.
