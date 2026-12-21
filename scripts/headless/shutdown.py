"""El cierre ordenado (QEMU, servidores, copia de la imagen) y el arranque con la raíz en NVMe que
termina en el apagado ACPI S5 (T-272).
"""
import os
import subprocess
import threading
import time

from .common import GREEN, RED, RESET, PROJECT_ROOT, SHUTDOWN_S5_LABEL, conservar_exclusivo


class ShutdownMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def close(self):
        # run_tests también cierra antes de las pruebas negativas; permite que
        # el manejador de interrupciones invoque close sin borrar dos veces.
        if getattr(self, "_closed", False):
            return
        self.stop_thread = True
        # Nunca copiar ni borrar el disco privado mientras QEMU siga vivo.
        finished = True
        if self.proc:
            try:
                if self.proc.poll() is None:
                    self.proc.terminate()
                self.proc.wait(timeout=2)
            except Exception:
                try:
                    self.proc.kill()
                    self.proc.wait(timeout=2)
                except Exception as e:
                    finished = False
                    self.results["T-030: QEMU detenido antes de retirar imagen"] = False
                    print(f"[ERROR] QEMU no se detuvo; se conserva el disco privado: {e}")
        # [b190] Log serie completo para diagnóstico posterior.
        try:
            with self.log_lock:
                _all = self.log
            with open(os.path.join(PROJECT_ROOT, "build", "headless_serial.log"), "a", encoding="utf-8", errors="replace") as _fh:
                _fh.write(f"\n===== pasada pid={os.getpid()} img={self.img_path} =====\n")
                _fh.write(_all)
        except Exception:
            pass
        t090_disk = getattr(self, "_t090_disk", None)
        if t090_disk and finished:
            try:
                os.unlink(t090_disk)
                self._t090_disk = None
            except OSError:
                pass
        t209_disk = getattr(self, "_t209_disk", None)
        if t209_disk and finished:
            try:
                os.unlink(t209_disk)
                self._t209_disk = None
            except OSError:
                pass
        gpt_disk = getattr(self, "_gpt_disk", None)
        if gpt_disk and finished:
            try:
                os.unlink(gpt_disk)
                self._gpt_disk = None
            except OSError:
                pass
        copy = getattr(self, "_img_copy", None)
        remove = finished
        if copy and finished and self.keep and os.environ.get("PORTIX_KEEP_IMG"):
            destination = os.environ["PORTIX_KEEP_IMG"]
            try:
                conservar_exclusivo(copy, destination)
                print(f"[T-030] Imagen conservada en {destination}")
            except (OSError, ValueError) as e:
                # No sobrescribir ni perder la imagen si no pudo conservarse.
                print(f"[ERROR] No se pudo conservar la imagen ({e}); copia disponible en {copy}")
                self.results["T-030: imagen conservada correctamente"] = False
                remove = False
        if copy and remove:
            try:
                os.unlink(copy)
                self._img_copy = None
            except OSError as e:
                self.results["T-030: limpieza de copia privada"] = False
                print(f"[ERROR] No se pudo retirar {copy}: {e}")
        # Sólo servicios iniciados por este objeto; no matar procesos ajenos.
        servers = [getattr(self, "tls_echo", None), *getattr(self, "mtls_servers", [])]
        for server in servers:
            if server is not None and server.poll() is None:
                try:
                    server.terminate()
                    server.wait(timeout=3)
                except Exception:
                    try:
                        server.kill()
                        server.wait(timeout=3)
                    except Exception as e:
                        self.results["T-030: cierre de servidores de prueba"] = False
                        print(f"[ERROR] No se pudo detener servidor propio: {e}")
        for server in [self.httpd, *getattr(self, "httpsds", [])]:
            if server is not None:
                errors = []
                def power_off(server=server, errors=errors):
                    try: server.shutdown()
                    except Exception as exc: errors.append(exc)
                thread = threading.Thread(target=power_off, daemon=True)
                thread.start()
                thread.join(timeout=3)
                try: server.server_close()
                except Exception as exc: errors.append(exc)
                if thread.is_alive() or errors:
                    self.results["T-030: cierre de servidores de prueba"] = False
                    print(f"[ERROR] Servidor propio no cerró en 3 s: {errors}")
        dns = getattr(self, "dns6", None)
        if dns is not None and dns.poll() is None:
            try:
                # Fue creado con start_new_session=True: su PID es el grupo
                # exclusivo. sudo es necesario porque el DNS escucha en :53.
                subprocess.run(["sudo", "-n", "kill", "-TERM", "--", f"-{dns.pid}"],
                               check=True, capture_output=True, timeout=3)
                dns.wait(timeout=3)
            except Exception as e:
                self.results["T-030: cierre de DNS de prueba"] = False
                print(f"[ERROR] No se pudo detener el DNS propio (pid={dns.pid}): {e}")
        # Si QEMU no terminó, puede volverse a intentar el cierre y se mantiene
        # intacta la copia. Los demás casos son idempotentes.
        self._closed = finished

    def _stop_tls_echo(self):
        p = getattr(self, "tls_echo", None)
        if p and p.poll() is None:
            try: p.kill()
            except Exception: pass

    def _try_nvme_root(self):
        """[T-209] Arranque con portix.img sólo en un NVMe: raíz ext2 desde
        nvme0n1p3, PID 1 desde ella y la consola viva (ver la llamada)."""
        label = "T-209 raiz en NVMe: portix.img solo en un NVMe -> ext2 de /dev/nvme0n1p3 en /, su FAT en /boot, PID 1 y consola viva"
        print(f"\n[*] Arranque con la raiz en NVMe (portix.img solo en un NVMe, sin IDE):")
        ok = False
        nv = None
        try:
            from .runner import PortixHeadlessRunner  # [T-272] runner.py importa esta parte
            nv = PortixHeadlessRunner(self._img_original, is_iso=False, timeout=self.timeout, verbose=False, silicon=False, keep=False)
            nv.nvme_root = True
            nv.start_qemu()
            t_lim = time.monotonic() + 180.0
            while time.monotonic() < t_lim:
                with nv.log_lock:
                    log_nv = nv.log
                if "[MODO DEGRADADO]" in log_nv or "PID=1 registered" in log_nv:
                    break
                time.sleep(0.5)
            time.sleep(2.0)
            with nv.log_lock:
                idx = len(nv.log)
            nv.send_command("echo RAIZ-NVME-VIVA")
            alive, _ = nv.wait_for_pattern("RAIZ-NVME-VIVA", start_idx=idx, timeout=15.0, ignore_echo="echo RAIZ-NVME-VIVA")
            # [T-105, lote 5] Apagado ACPI S5 (antes marcador PENDIENTE 3249): `poweroff`
            # escribe SLP_EN en PM1a y QEMU sale por si solo con codigo 0. Esta maquina
            # no lleva -no-reboot: un triple fallo la reiniciaria y QEMU seguiria vivo.
            powered_off, shutdown_reason = False, "la consola no respondio antes del apagado"
            if alive:
                with nv.log_lock:
                    idx = len(nv.log)
                nv.send_command("poweroff")
                shutdown_deadline = time.monotonic() + 20.0
                while nv.proc.poll() is None and time.monotonic() < shutdown_deadline:
                    time.sleep(0.2)
                qemu_rc = nv.proc.poll()
                with nv.log_lock:
                    announced = "Apagando el sistema..." in nv.log[idx:]
                powered_off = qemu_rc == 0 and announced
                shutdown_reason = f"codigo de QEMU {qemu_rc}, aviso={announced}"
            self.results[SHUTDOWN_S5_LABEL] = powered_off
            print(f"  {GREEN}✓{RESET} {SHUTDOWN_S5_LABEL} [PASS]" if powered_off else
                  f"  {RED}✗{RESET} {SHUTDOWN_S5_LABEL} [FAIL]  ({shutdown_reason})")
            with nv.log_lock:
                log_nv = nv.log
            nv.close()
            # QEMU pone por defecto un lector de CD (sr0, el disco 0): el NVMe
            # no tiene por qué ser el 0; se exige su nombre y el origen.
            registered = " nombre=nvme0n1 " in log_nv and "[NVME] namespace registrado como device=" in log_nv
            root = "[EXT2] montado en / (raiz): device=" in log_nv and " origen=/dev/nvme0n1p3" in log_nv
            boot = "FAT de arranque montada en /boot" in log_nv
            pid1 = "PID=1 registered" in log_nv
            degraded = "[MODO DEGRADADO]" in log_nv
            ok = registered and root and boot and pid1 and alive and not degraded
            if not ok:
                print(f"    [DEBUG FAIL LOG]: registrado={registered} raiz={root} boot={boot} pid1={pid1} viva={alive} degradado={degraded} cola={log_nv[-1500:]!r}")
        except Exception as exc:
            print(f"    --> excepcion en el arranque con la raiz en NVMe: {exc}")
            ok = False
        finally:
            if nv is not None:
                nv.close()
        if nv is not None and any(v is False for v in nv.results.values()):
            ok = False
        print(f"  {GREEN}✓{RESET} {label} [PASS]" if ok else f"  {RED}✗{RESET} {label} [FAIL]")
        self.results[label] = ok
