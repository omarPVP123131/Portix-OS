# T-222 — antes: código que no corre en la CI

Medido sobre `355ffa1` (v2.2.0-alpha.7) con `python3 scripts/codigo_vivo.py`, el comprobador nuevo de
RFC-0024 regla 11. Parte 1: cada `.rs` de cada crate tiene que colgar del árbol de `mod` (con
`#[path]` e `include!`) desde sus raíces de Cargo. Parte 2: cada guion (`.py .sh .ps1 .c .cpp .rs
.java .asm .gdb .s`) tiene que alcanzarse desde `.github/workflows/*`, siguiendo las rutas y nombres
que cita cada guion o configuración alcanzados (sin comentarios) y los `import` de `scripts/`. Un documento
que nombra un fichero no lo ejecuta, y los inventarios (`c_del_repo.py` y su prueba) tampoco: compilar
un `.c` para mirar sus avisos no lo hace correr. `legacy/`, `docs/` y `userland/linux-gui/` quedan fuera.

## Salida del comprobador (código 1, 152 líneas)

```
[FAIL] kernel/src/console/terminal/terminal.rs: ningún `mod` lo declara en el crate kernel (no se compila)
[FAIL] scripts/Diagnostico.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/backup_src.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/buf_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/build_ring3.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/conservar_evidencia_b203.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/cow_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/dbg_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/demo_showcase.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/devsuite_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/descargar_sdk_host.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/diag_cmake_autogen.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/diag_step.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/experimento_tcp_defecto7.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/inyectar_sdk.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/montar_imagen.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_clone_tid.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_epoll.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_fionbio.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_oom.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_pty.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_rwlock_fork.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_sendto.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_socketpair.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_sp_stdio.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_tuberia2.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/p_tuberia3.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/preparar_imagen.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/probe_repro_sh.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/prueba_tuberia.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/pth_diag.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/pth_run.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/pth_test.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/sig_test.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/sonda_comandos_full.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/t3.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/diag/test_diag_cmake_autogen.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/elf_link.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/flash_usb.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/forensia.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/forkexec_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/generate_golden_images.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/kernel.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/live_preview.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/portix_sdk.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/preparar_t006_drm_clients.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/preparar_t006_gtk4.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/preparar_t006_sondas.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/prof_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/pxe_deploy.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/repro_t045.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/resumen_suite.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/ring3-toolchain.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/ring3_build.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/run_pipeline.ps1: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/rust-setup.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/signal_probe.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_bios_b203.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_carrera_t027.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_carrera_t027b.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_dbus_bus.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_dbus_sesion.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_desalojo.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_exit_group_b203.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_fifo_t015.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_fs_imagen.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_futex_lider.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_paridad_t042.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_pila_t027.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_reloj_t028.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_spawn_cierre.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_sueno_t015.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_arranque_ab.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_drmflip.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_forkmask.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_gtk4.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_kmscube.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_modetest.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_mremap.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_select.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_shm.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sigaction.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sigaction_glibc.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sigmask.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sigwaiteintr.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sigwaitign.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sockeintr.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_sockign.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t006_socksig.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t009_ab.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t019_esperas.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t019_shell.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t022_lineas.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t026_ventanas.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t027_cierre.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t033_tlb_no_ack.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t033_tlb_reclaim.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_t046_validacion.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_teclas_otra_cpu.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_tlb_b203.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sonda_wakeup_repro.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/T027Rep.java: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/T027Sort.java: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/caza_fifo_t015.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/inyectar_kernel.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/solo_kernel.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/sonda_secuencia.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/sonda_smp4.sh: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/sonda_terminal.py: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_drm.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_drmflip.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_fdexec.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_fork_mask.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_mremap.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll_glibc.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll_ignarrival.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll_ignpend.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll_native.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_ppoll_readonly.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_select.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_shm.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigaction_glibc.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigaction_linux.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigmask.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigreset.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigsuspend.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigsuspend_glibc.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigsuspend_ignarrival.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigsuspend_ignpend.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigwait_eintr.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_sigwait_ignored.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_socket_eintr.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_socket_ignored.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_socket_signal.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_stdin.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t006_unix.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t019_esperas.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t026_mmapfixed.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_carrera.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_carrera2.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_carrera3.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_donde.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_madvise.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t027_pila_hilo.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t033_tlb.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t033_tlb_no_ack.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/sondas/t033_tlb_reclaim.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] scripts/test_exit_status.rs: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] userland/c_apps/calc_c.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] userland/c_apps/hello_c.c: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
[FAIL] userland/libc/src/crt0.s: nada de la CI lo ejecuta ni lo compila (bórralo, llévalo a la CI o ponlo en scripts/codigo_vivo_excepciones.txt con su motivo)
```

## Lo que se borra, por grupo

Son las 152 piezas de la salida menos las cinco que se quedan (abajo), y además los 15 ficheros que solo
servían a esas piezas: `userland/libc/src/libc.c` (el comprobador lo ve vivo solo porque lo nombra
`_compile_c_userland` de `build.py`, que nada llama desde T-029 y se borra con él), las cabeceras de
`userland/libc`, los binarios de `userland/bin_c` y los README de `scripts/diag/`.

| Grupo | Ficheros | Líneas (solo texto) |
|---|---:|---:|
| C propio anterior a T-029: `userland/libc`, `c_apps`, `bin_c` | 16 | 1046 |
| Cadenas de compilación viejas (Windows/COFF, cruzado x86_64-elf) | 6 | 857 |
| Herramientas sueltas que nada usa | 8 | 928 |
| Rust que ningún `mod` declara | 1 | 1388 |
| Sondas y reproductores sueltos de `scripts/` | 12 | 979 |
| `scripts/diag/`: diagnósticos a mano (todo el directorio) | 29 | 2977 |
| `scripts/sonda_*.py`: sondas de tickets cerrados | 43 | 4927 |
| `scripts/sondas/`: fuentes de sondas que no compila ni lanza nada vivo | 47 | 4923 |
| **Total** | **162** | **18025** |

Cinco piezas de la salida **no** se borran:

- `scripts/test_exit_status.rs`: son pruebas del anfitrión de `kernel/src/process/exit_status.rs` que nadie
  corría; las lanza ahora `scripts/test_t222_codigo_vivo.py` (en `check_repo.py`).
- `scripts/portix_sdk.py`: la guía del SDK lo documenta para el usuario; una prueba de humo lo ejecuta (`new`).
- `scripts/sonda_spawn_cierre.py`: es el criterio de aceptación de T-092, que sigue abierto; va a las
  excepciones hasta que se cierre.
- `scripts/flash_usb.py` y `scripts/forensia.py`: herramientas a mano documentadas (guía bare-metal,
  metodología de depuración) que necesitan un USB o un QEMU vivo; van a
  `scripts/codigo_vivo_excepciones.txt` con su motivo.

## Lista completa y cómo recuperar una pieza

Todo lo de abajo se borra en T-222. Cualquiera se recupera de git: `git show 355ffa1:<ruta>`.

### C propio anterior a T-029: `userland/libc`, `c_apps`, `bin_c`

- `userland/bin_c/calc_c`
- `userland/bin_c/hello_c`
- `userland/c_apps/calc_c.c`
- `userland/c_apps/hello_c.c`
- `userland/libc/include/errno.h`
- `userland/libc/include/fcntl.h`
- `userland/libc/include/stdio.h`
- `userland/libc/include/stdlib.h`
- `userland/libc/include/string.h`
- `userland/libc/include/sys/mman.h`
- `userland/libc/include/sys/stat.h`
- `userland/libc/include/sys/types.h`
- `userland/libc/include/unistd.h`
- `userland/libc/src/crt0.s`
- `userland/libc/src/libc.c`
- `userland/libc/src/syscall.h`

### Cadenas de compilación viejas (Windows/COFF, cruzado x86_64-elf)

- `scripts/build_ring3.py`
- `scripts/elf_link.py`
- `scripts/ring3-toolchain.sh`
- `scripts/ring3_build.py`
- `scripts/run_pipeline.ps1`
- `scripts/rust-setup.sh`

### Herramientas sueltas que nada usa

- `scripts/Diagnostico.py`
- `scripts/backup_src.py`
- `scripts/demo_showcase.py`
- `scripts/generate_golden_images.py`
- `scripts/kernel.py`
- `scripts/live_preview.py`
- `scripts/pxe_deploy.py`
- `scripts/resumen_suite.py`

### Rust que ningún `mod` declara

- `kernel/src/console/terminal/terminal.rs`

### Sondas y reproductores sueltos de `scripts/`

- `scripts/buf_probe.py`
- `scripts/conservar_evidencia_b203.py`
- `scripts/cow_probe.py`
- `scripts/dbg_probe.py`
- `scripts/devsuite_probe.py`
- `scripts/forkexec_probe.py`
- `scripts/preparar_t006_drm_clients.sh`
- `scripts/preparar_t006_gtk4.sh`
- `scripts/preparar_t006_sondas.sh`
- `scripts/prof_probe.py`
- `scripts/repro_t045.py`
- `scripts/signal_probe.py`

### `scripts/diag/`: diagnósticos a mano (todo el directorio)

- `scripts/diag/README.md`
- `scripts/diag/README_PRUEBAS.md`
- `scripts/diag/descargar_sdk_host.sh`
- `scripts/diag/diag_cmake_autogen.py`
- `scripts/diag/diag_step.sh`
- `scripts/diag/experimento_tcp_defecto7.py`
- `scripts/diag/inyectar_sdk.py`
- `scripts/diag/montar_imagen.py`
- `scripts/diag/p_clone_tid.c`
- `scripts/diag/p_epoll.c`
- `scripts/diag/p_fionbio.c`
- `scripts/diag/p_oom.c`
- `scripts/diag/p_pty.c`
- `scripts/diag/p_rwlock_fork.c`
- `scripts/diag/p_sendto.c`
- `scripts/diag/p_socketpair.c`
- `scripts/diag/p_sp_stdio.c`
- `scripts/diag/p_tuberia2.c`
- `scripts/diag/p_tuberia3.c`
- `scripts/diag/preparar_imagen.sh`
- `scripts/diag/probe_repro_sh.py`
- `scripts/diag/prueba_tuberia.py`
- `scripts/diag/pth_diag.py`
- `scripts/diag/pth_run.sh`
- `scripts/diag/pth_test.c`
- `scripts/diag/sig_test.c`
- `scripts/diag/sonda_comandos_full.py`
- `scripts/diag/t3.sh`
- `scripts/diag/test_diag_cmake_autogen.py`

### `scripts/sonda_*.py`: sondas de tickets cerrados

- `scripts/sonda_bios_b203.py`
- `scripts/sonda_carrera_t027.py`
- `scripts/sonda_carrera_t027b.py`
- `scripts/sonda_dbus_bus.py`
- `scripts/sonda_dbus_sesion.py`
- `scripts/sonda_desalojo.py`
- `scripts/sonda_exit_group_b203.py`
- `scripts/sonda_fifo_t015.py`
- `scripts/sonda_fs_imagen.py`
- `scripts/sonda_futex_lider.py`
- `scripts/sonda_paridad_t042.py`
- `scripts/sonda_pila_t027.py`
- `scripts/sonda_reloj_t028.py`
- `scripts/sonda_sueno_t015.py`
- `scripts/sonda_t006_arranque_ab.py`
- `scripts/sonda_t006_drmflip.py`
- `scripts/sonda_t006_forkmask.py`
- `scripts/sonda_t006_gtk4.py`
- `scripts/sonda_t006_kmscube.py`
- `scripts/sonda_t006_modetest.py`
- `scripts/sonda_t006_mremap.py`
- `scripts/sonda_t006_select.py`
- `scripts/sonda_t006_shm.py`
- `scripts/sonda_t006_sigaction.py`
- `scripts/sonda_t006_sigaction_glibc.py`
- `scripts/sonda_t006_sigmask.py`
- `scripts/sonda_t006_sigwaiteintr.py`
- `scripts/sonda_t006_sigwaitign.py`
- `scripts/sonda_t006_sockeintr.py`
- `scripts/sonda_t006_sockign.py`
- `scripts/sonda_t006_socksig.py`
- `scripts/sonda_t009_ab.py`
- `scripts/sonda_t019_esperas.py`
- `scripts/sonda_t019_shell.py`
- `scripts/sonda_t022_lineas.py`
- `scripts/sonda_t026_ventanas.py`
- `scripts/sonda_t027_cierre.py`
- `scripts/sonda_t033_tlb_no_ack.py`
- `scripts/sonda_t033_tlb_reclaim.py`
- `scripts/sonda_t046_validacion.py`
- `scripts/sonda_teclas_otra_cpu.py`
- `scripts/sonda_tlb_b203.py`
- `scripts/sonda_wakeup_repro.py`

### `scripts/sondas/`: fuentes de sondas que no compila ni lanza nada vivo

- `scripts/sondas/T027Rep.java`
- `scripts/sondas/T027Sort.java`
- `scripts/sondas/caza_fifo_t015.sh`
- `scripts/sondas/inyectar_kernel.sh`
- `scripts/sondas/solo_kernel.py`
- `scripts/sondas/sonda_secuencia.py`
- `scripts/sondas/sonda_smp4.sh`
- `scripts/sondas/sonda_terminal.py`
- `scripts/sondas/t006_drm.c`
- `scripts/sondas/t006_drmflip.c`
- `scripts/sondas/t006_fdexec.c`
- `scripts/sondas/t006_fork_mask.c`
- `scripts/sondas/t006_mremap.c`
- `scripts/sondas/t006_ppoll.c`
- `scripts/sondas/t006_ppoll_glibc.c`
- `scripts/sondas/t006_ppoll_ignarrival.c`
- `scripts/sondas/t006_ppoll_ignpend.c`
- `scripts/sondas/t006_ppoll_native.c`
- `scripts/sondas/t006_ppoll_readonly.c`
- `scripts/sondas/t006_select.c`
- `scripts/sondas/t006_shm.c`
- `scripts/sondas/t006_sigaction_glibc.c`
- `scripts/sondas/t006_sigaction_linux.c`
- `scripts/sondas/t006_sigmask.c`
- `scripts/sondas/t006_sigreset.c`
- `scripts/sondas/t006_sigsuspend.c`
- `scripts/sondas/t006_sigsuspend_glibc.c`
- `scripts/sondas/t006_sigsuspend_ignarrival.c`
- `scripts/sondas/t006_sigsuspend_ignpend.c`
- `scripts/sondas/t006_sigwait_eintr.c`
- `scripts/sondas/t006_sigwait_ignored.c`
- `scripts/sondas/t006_socket_eintr.c`
- `scripts/sondas/t006_socket_ignored.c`
- `scripts/sondas/t006_socket_signal.c`
- `scripts/sondas/t006_stdin.c`
- `scripts/sondas/t006_unix.c`
- `scripts/sondas/t019_esperas.c`
- `scripts/sondas/t026_mmapfixed.rs`
- `scripts/sondas/t027_carrera.rs`
- `scripts/sondas/t027_carrera2.rs`
- `scripts/sondas/t027_carrera3.rs`
- `scripts/sondas/t027_donde.rs`
- `scripts/sondas/t027_madvise.rs`
- `scripts/sondas/t027_pila_hilo.rs`
- `scripts/sondas/t033_tlb.rs`
- `scripts/sondas/t033_tlb_no_ack.rs`
- `scripts/sondas/t033_tlb_reclaim.rs`
