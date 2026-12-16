# Réplica exacta de kernel/src/process/carga.rs (calc_load, FSHIFT 11, EXP[0] 1884) y de
# entero_y_centesimas: ¿con qué carga mostrada c (centésimas) y cuántas tareas ejecutables
# NO cambia lo que se ve en /proc/loadavg tras UNA muestra?
F=2048; E=1884
def calc(load, act):
    n = load*E + act*F*(F-E)
    if act*F >= load: n += F-1
    return n//F
def cent(x): return (x>>11)*100 + (((x&(F-1))*100)>>11)
import sys
for act in (2,):
    quietos = {}
    for x in range(0, 6*F):
        if cent(calc(x,act)) == cent(x):
            quietos.setdefault(cent(x), 0); quietos[cent(x)] += 1
    print(f"ejecutables={act}: cargas mostradas que una muestra puede dejar igual:",
          " ".join(f"{c/100:.2f}" for c in sorted(quietos)))
for c, act in ((202,2),(208,2),(202,5),(208,5)):
    xs=[x for x in range(0,6*F) if cent(x)==c]
    igual=sum(1 for x in xs if cent(calc(x,act))==c)
    print(f"carga {c/100:.2f}, {act} ejecutables: {igual}/{len(xs)} valores internos no cambian con una muestra")
