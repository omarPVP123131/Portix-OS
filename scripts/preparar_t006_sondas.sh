#!/usr/bin/env bash
# Regenera los fixtures T-006 bajo build/ (excluido del snapshot del workspace).
# Los clientes Debian oficiales se preparan aparte con preparar_t006_*.sh.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/build/packages"
SRC="$ROOT/scripts/sondas"
CC=${CC:-gcc}
mkdir -p "$OUT"
# [T-216] RFC-0024, regla 9: todo el C del repo con -Wall -Wextra -Werror (scripts/c_del_repo.py).
raw=(-O2 -static -nostdlib -no-pie -ffreestanding -fno-builtin -fno-stack-protector -Wall -Wextra -Werror)
compile_raw() {
    local file=$1 name=$2; shift 2
    echo "[CC] $file -> $name $*"
    "$CC" "${raw[@]}" "$@" -o "$OUT/$name" "$SRC/$file.c"
}
compile_raw t006_sigaction_linux t006-sigaction-linux
compile_raw t006_sigreset t006-sigreset
compile_raw t006_sigsuspend t006-sigsuspend
compile_raw t006_sigsuspend_ignpend t006-sigsuspend-ignpend
compile_raw t006_sigsuspend_ignarrival t006-sigsuspend-ignarrival
compile_raw t006_sigmask t006-sigmask
compile_raw t006_ppoll t006-ppoll
compile_raw t006_ppoll_native t006-ppoll-native
compile_raw t006_ppoll_ignarrival t006-ppoll-ignarrival
compile_raw t006_ppoll_ignpend t006-ppoll-ignpend
compile_raw t006_ppoll_readonly t006-ppoll-readonly
compile_raw t006_select t006-select
compile_raw t006_socket_signal t006-socksig
for pair in 't006_socket_eintr t006-sockeintr' 't006_socket_ignored t006-sockign' \
            't006_sigwait_ignored t006-sigwaitign' 't006_sigwait_eintr t006-sigwaiteintr'; do
    read -r source name <<< "$pair"
    compile_raw "$source" "$name-host"
    compile_raw "$source" "$name-portix" -DPORTIX_NATIVE_ACTION
 done
# Las siguientes entradas son funciones C _start directamente; el arranque ELF
# no tiene dirección de retorno. Evitar SSE impide depender de la alineación de
# pila que GCC presupone para una función llamada por ABI C.
compile_raw t006_drm t006-drm -mno-sse -mno-sse2
compile_raw t006_drmflip t006-drmflip -mno-sse -mno-sse2
compile_raw t006_mremap t006-mremap -mno-sse -mno-sse2
compile_raw t006_fdexec t006-fdexec -mno-sse -mno-sse2
for pair in 't006_fork_mask t006-forkmask' 't006_shm t006_shm' \
            't006_unix t006_unix' 't006_sigaction_glibc t006-sigaction-glibc' \
            't006_sigsuspend_glibc t006-sigsuspend-glibc' 't006_ppoll_glibc t006-ppoll-glibc'; do
    read -r source name <<< "$pair"
    echo "[CC glibc] $source -> $name"
    "$CC" -O2 -Wall -Wextra -Werror -o "$OUT/$name" "$SRC/$source.c"
done
(
  cd "$ROOT"
  sha256sum build/packages/t006-sigaction-linux build/packages/t006-sigreset build/packages/t006-sigsuspend build/packages/t006-sigsuspend-ignpend build/packages/t006-sigsuspend-ignarrival build/packages/t006-sigmask \
    build/packages/t006-select build/packages/t006-ppoll build/packages/t006-ppoll-native build/packages/t006-ppoll-{ignarrival,ignpend,readonly} build/packages/t006-socksig \
    build/packages/t006-sockeintr-{host,portix} build/packages/t006-sockign-{host,portix} \
    build/packages/t006-sigwaitign-{host,portix} build/packages/t006-sigwaiteintr-{host,portix} \
    build/packages/t006-drm build/packages/t006-drmflip build/packages/t006-mremap \
    build/packages/t006-fdexec build/packages/t006-forkmask build/packages/t006_shm \
    build/packages/t006_unix build/packages/t006-sigaction-glibc build/packages/t006-sigsuspend-glibc build/packages/t006-ppoll-glibc
) > "$OUT/t006-sondas-sha256.txt"
echo "[OK] $(wc -l < "$OUT/t006-sondas-sha256.txt") fixtures; SHA-256 en build/packages/t006-sondas-sha256.txt"
