# [T-015] El paso FIFO de T-001, repetido: es el que se colgó una vez en la
# pasada 72a (se detuvo tras `T001 fifo tipo:` y no imprimió `T001 fifo lee:`
# en 90 s). El patrón es: `cat fifo > out &`, escritura en la FIFO y `wait`.
# Aquí se repite N veces seguidas en el MISMO proceso del shell, de modo que un
# cuelgue de `wait`, de la lectura de la FIFO o del cierre del escritor aparece
# en la primera vuelta que no termina, con su número.
#
# Cada vuelta escribe una marca `[T015-FIFO] i=<n>` antes de empezar; si la
# sonda deja de ver marcas, el cuelgue está en esa vuelta y no en otra.
#
# [T-106] `[T015-FIFO-PASS]` sale SÓLO si las N vueltas leyeron el dato y
# `mkfifo` no falló en ninguna (antes salía siempre al acabar el bucle: un dato
# distinto o un mkfifo fallido seguían dando PASS). Si falla `mkfifo`, `echo >`
# crea un fichero normal y el dato podría coincidir: por eso cuenta aparte.
#
# [T-254] El segundo argumento lanza K huérfanos (`sleep 1` … `sleep K`, sin
# padre: los adopta init) que mueren durante el bucle, uno por segundo. Sus
# despertares y salidas dejan ticks pendientes justo cuando el shell vuelve a
# su `rt_sigsuspend` rebobinado: antes del arreglo, el SIGCHLD se entregaba en
# ese tick sobre la instrucción de syscall, la llamada se repetía sin la señal
# y el shell dormía para siempre con su hijo Zombie sin recoger (en el núcleo
# de f36d5cd colgaba en 2 de 2 arrancadas con 150 vueltas y 12 huérfanos).
B=/bin/busybox
N=${1:-20}
K=${2:-0}
$B rm -rf /var/t015; $B mkdir -p /var/t015 || exit 1
t=0
while [ "$t" -lt "$K" ]; do
    t=$((t + 1))
    $B sh -c "$B sleep $t &"
done
i=0
failures=0
while [ "$i" -lt "$N" ]; do
    i=$((i + 1))
    echo "[T015-FIFO] i=$i inicia"
    $B rm -f /var/t015/fifo /var/t015/fifo.out
    $B mkfifo /var/t015/fifo || { echo "[T015-FIFO] i=$i mkfifo FALLO"; failures=$((failures + 1)); }
    $B sh -c "$B cat /var/t015/fifo > /var/t015/fifo.out" &
    echo "por-la-fifo" > /var/t015/fifo
    wait
    leido=$($B cat /var/t015/fifo.out)
    if [ "$leido" = "por-la-fifo" ]; then
        echo "[T015-FIFO] i=$i ok leido=$leido"
    else
        echo "[T015-FIFO] i=$i DATO DISTINTO leido='$leido'"
        failures=$((failures + 1))
    fi
done
echo "[T015-FIFO-STATS] vueltas=$i fallos=$failures"
if [ "$failures" = 0 ] && [ "$i" = "$N" ]; then
    echo "[T015-FIFO-PASS] el paso FIFO de T-001 completo $i veces seguidas"
else
    echo "[T015-FIFO-FAIL] $failures de $i vueltas fallaron"
    exit 1
fi
