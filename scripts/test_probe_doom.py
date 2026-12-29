"""T-226: DOOM de Debian instalado dentro de Portix y lanzado desde portix-wm.

La sonda (scripts/probe_doom.py) instala `chocolate-doom` y `freedoom` con `pkg deb-add` dentro
del invitado y necesita KVM y red: corre en la CI (`.github/workflows/gui-probe.yml`, trabajo
`doom`). Estas pruebas vigilan, sin arrancar nada, que lo que la sonda mide siga existiendo:

- portix-wm emite cada marcador que espera la sonda ([WM-DOOM] ..., el menú de inicio);
- el icono que pulsa la sonda es el sexto de `draw_desktop_icons` y su zona de clic lo incluye;
- el timedemo usa los mismos argumentos que el icono (no se mide otra cosa que lo que se lanza);
- la orden de instalar que muestra el icono es la que ejecuta la sonda;
- la sesión no se cierra por inactividad con DOOM en marcha, y lo detiene al cerrarse;
- el resultado del timedemo de chocolate-doom se lee bien (fps);
- el workflow lanza la sonda con «[doom probe]», a mano y cada semana, y sube las capturas.

    cd scripts && python3 -m unittest test_probe_doom
"""
from __future__ import annotations

import os
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

WM = ROOT / "userland" / "bin" / "portix-wm" / "src" / "main.rs"
# [T-268] main.rs se partió en submódulos (y `main()` en los pasos de main_loop.rs): se leen todos.
WM_MODULES = ("main", "main_loop", "calculator", "sessions", "help", "doom", "window", "draw", "args")
WL = ROOT / "userland" / "bin" / "portix-wl" / "src" / "real.rs"
PROBE = ROOT / "scripts" / "probe_doom.py"
SCRIPT = ROOT / "scripts" / "ci_doom_probe.sh"
FLOW = ROOT / ".github" / "workflows" / "gui-probe.yml"


def wm() -> str:
    return "\n".join((WM.parent / f"{m}.rs").read_text(encoding="utf-8") for m in WM_MODULES)


def wl() -> str:
    """real.rs y sus submódulos de real/ (T-268)."""
    return "\n".join([WL.read_text(encoding="utf-8")] +
                     [f.read_text(encoding="utf-8") for f in sorted((WL.parent / "real").glob("*.rs"))])


def probe():
    import probe_doom
    return probe_doom


class DesktopLauncher(unittest.TestCase):
    def test_portix_wm_emits_markers_of_probe(self):
        source = PROBE.read_text(encoding="utf-8")
        expected = set(re.findall(r'wait_for_pattern\("(\[[A-Z0-9-]+\][^"]*)"', source))
        self.assertTrue({"[WM-DOOM] no instalado", "[WM-DOOM] lanzado",
                         "[WM-DOOM] terminado"} <= expected, expected)
        t = wm()
        # Los de portix-wm; «[RUN] de vuelta en la consola» lo emite el núcleo.
        of_wm = {m for m in expected if m.startswith(("[WM-", "[PORTIX-WM]", "[T006-WM-"))}
        self.assertGreaterEqual(len(of_wm), 5, of_wm)
        for mark in of_wm:
            self.assertTrue(mark in t, f"portix-wm ya no emite {mark!r}, que espera la sonda")

    def test_icon_that_presses_probe_is_of_doom(self):
        t = wm()
        body = t.split("fn draw_desktop_icons", 1)[1].split("\nfn ", 1)[0]
        # [T-297] pictogramas dibujados: la tabla es (etiqueta, color), sin glifo de texto.
        icons = re.findall(r'\("([^"]+)",\s*0x[0-9a-f]+\)', body)
        self.assertEqual(len(icons), 6, icons)
        self.assertEqual(icons[5].strip(), "DOOM")
        x, y = probe().ICON_DOOM
        self.assertTrue(24 <= x < 24 + 48 and 32 + 5 * 68 <= y < 32 + 5 * 68 + 44, (x, y))
        self.assertIn("my < 32 + 6 * 68", t, "la zona de clic de los iconos debe incluir el sexto")
        self.assertIn("icon_idx == 5", t)

    def test_timedemo_launches_same_that_icon(self):
        t = wm()
        body = t.split("fn doom_args", 1)[1].split("\n}", 1)[0]
        args = re.findall(r'b"([^"]+)"', body)
        self.assertEqual(args[0], "-iwad")
        s = probe()
        self.assertTrue(s.ARGS_TIMEDEMO.startswith(f"-iwad {s.IWAD} " + " ".join(args[1:])),
                        (s.ARGS_TIMEDEMO, args))
        self.assertTrue(s.ARGS_TIMEDEMO.endswith("-timedemo demo1"))
        self.assertIn(f'b"{s.DOOM_BIN}"', t)
        self.assertIn(f'b"{s.IWAD}"', t)

    def test_command_of_install_is_that_measures_probe(self):
        m = re.search(r'const DOOM_INSTALL: &str = "([^"]+)";', wm())
        self.assertIsNotNone(m)
        self.assertEqual(m[1], f"pkg deb-add {probe().PKGS_DOOM}")
        # Desde T-111 L2 el icono lo dice en la Terminal, que es bash: se teclea tal cual, sin `run`.
        self.assertIn('s.notice(&alloc::format!("DOOM no esta instalado. Con red: {} && {}", DOOM_INSTALL, DOOM_INSTALL_GL));',
                      wm(), "lo que el icono dice que se teclee")

    def test_gl_of_table_required_and_installed_as_says_icon(self):
        # Sin EGL/GLES2, SDL2 por Wayland se cae en Wayland_DestroyWindow (run 49623144315).
        t, s = wm(), probe()
        m = re.search(r'const DOOM_INSTALL_GL: &str = "([^"]+)";', t)
        self.assertIsNotNone(m)
        self.assertEqual(m[1], f"pkg deb-add {s.PKGS_DOOM_GL}")
        self.assertIn("DOOM_INSTALL, DOOM_INSTALL_GL", t, "segunda orden que da el icono")
        self.assertNotIn("run pkg deb-add", t, "la Terminal es bash: `run` es de la consola del núcleo")
        libs = re.search(r"const DOOM_LIBS_GL: \[&\[u8\]; \d+\] = \[(.*?)\];", t, re.S)
        self.assertIsNotNone(libs)
        self.assertEqual(tuple(re.findall(r'b"([^"]+)"', libs[1])), s.LIBS_GL)
        self.assertIn("match doom_iwad().filter(|_| doom_missing_gl().is_none())", t,
                      "sin GL el icono no lanza: dice cómo instalarlo")

    def test_doom_asks_renderer_gles2_in_icon_and_in_probe(self):
        t = wm()
        self.assertRegex(t, r'const DOOM_ENV: \[&\[u8\]; 1\] = \[b"SDL_RENDER_DRIVER=opengles2\\0"\];')
        self.assertIn("server.launch_exec_env(DOOM_BIN, &args, env_for(DOOM_BIN))", t)
        # --wayland-exec (lo que usa el timedemo) pasa por env_for: mide lo mismo que el icono.
        self.assertIn("server.launch_exec_env(exec_cmd[0], &exec_cmd[..], env_for(exec_cmd[0]))", t)
        self.assertIn("server.launch_exec_env(group[0], &group[..], env_for(group[0]))", t)
        self.assertNotRegex(t, r"server\.launch_exec\(", "ningún cliente se lanza sin pasar por env_for")

    def test_environment_extra_arrives_to_execve(self):
        r = wl()
        body = r.split("fn spawn_wayland_process_env(", 1)[1].split("\n}\n", 1)[0]
        extra = body.index("for v in extra_env")
        self.assertLess(body.index('b"HOME=/root\\0"'), extra)
        self.assertLess(extra, body.index("envp.push(core::ptr::null());"), "antes del NULL final")
        self.assertIn("if v.last() == Some(&0)", body, "solo cadenas terminadas en NUL")
        self.assertIn("spawn_wayland_process_env(listener_fd, path, args, full_gui_env, debug_wl, gl, &[])", r)

    def test_session_no_closes_with_doom_in_running_and_stops(self):
        t = wm()
        idleness = [l for l in t.splitlines() if "idle_ticks >= 60" in l]
        self.assertEqual(len(idleness), 1)
        self.assertIn("doom_pid <= 0", idleness[0])
        self.assertRegex(t, r"sys_waitpid\(doom_pid, [^)]*, 1\)", "la recogida no debe bloquear el bucle (WNOHANG)")
        self.assertIn("wayland::stop_child(doom_pid)", t)
        self.assertIn("[WM-DOOM] detenido al cerrar la sesion", t)
        self.assertIn("[WM-DOOM] ya en marcha", t, "un segundo clic no lanza otro DOOM")


class Compositor(unittest.TestCase):
    def test_frame_uniform_composes_and_no_short_to_client(self):
        # DOOM y SDL2 empiezan con un frame negro: antes portix-wl lo tomaba por error de
        # protocolo (rc=-22) y el cliente moría por SIGPIPE (run 49642763329).
        r = wl()
        self.assertNotIn("buffer uniforme: no se acepta", r)
        body = r.split("        if nonuniform {\n            self.valid_frames += 1;", 1)
        self.assertEqual(len(body), 2, "el frame no uniforme sigue siendo el que cuenta como ventana")
        branch = body[1].split("        Some(out)", 1)[0]
        self.assertIn("} else if self.frames <= 4 {", branch)
        self.assertIn("[T006-UNIFORM]", branch)
        self.assertNotIn("self.failed = true", branch, "un frame de un solo color no es un error")


class InitialConfiguration(unittest.TestCase):
    def test_without_endoom_and_without_overwrite_of_user(self):
        t = wm()
        body = t.split("fn doom_prepare_config", 1)[1].split("\n}", 1)[0]
        self.assertIn("if exists(DOOM_CFG.as_bytes(), 0) { return; }", body,
                      "lo que el usuario cambie dentro del juego no se pisa")
        self.assertIn("show_endoom", body)
        self.assertRegex(t, r'const DOOM_CFG: &str = "/root/\.local/share/chocolate-doom/chocolate-doom\.cfg";')
        launcher = t.split("Some(iwad) => {", 1)[1].split("doom_args(iwad)", 1)[0]
        self.assertIn("doom_prepare_config();", launcher, "la configuración va antes de lanzar")


class Captures(unittest.TestCase):
    def test_region_and_changes(self):
        import tempfile
        from test_probe_gui_ci import png
        from capture_png import different_colors, different_pixels
        with tempfile.TemporaryDirectory() as d:
            a, b, c = (Path(d) / n for n in ("a.png", "b.png", "c.png"))
            background = lambda x, y: (x * 7 % 256, y * 5 % 256, (x + y) % 256)  # noqa: E731
            a.write_bytes(png(40, 30, background))
            # b: igual salvo un cuadrado de 10x10 en (20, 10)
            b.write_bytes(png(40, 30, lambda x, y: (255, 0, 0) if 20 <= x < 30 and 10 <= y < 20 else background(x, y)))
            c.write_bytes(png(20, 30, background))
            self.assertEqual(different_pixels(a, b, (0, 0, 40, 30)), 100)
            self.assertEqual(different_pixels(a, b, (0, 0, 20, 30)), 0, "fuera de la caja no cuenta")
            self.assertEqual(different_pixels(a, b, (25, 15, 100, 100)), 25, "la caja se recorta a la imagen")
            self.assertIsNone(different_pixels(a, c, (0, 0, 10, 10)), "tamaños distintos")
            self.assertEqual(different_colors(b, box=(20, 10, 10, 10)), 1)
            self.assertGreater(different_colors(b), 100)

    def test_slot_of_first_frame(self):
        s = probe()
        t = ("[WM-SLOT] slot=1 ventana=12 x=620 y=210 w=644 h=512\n"
             "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=1\n"
             "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=0\n")
        self.assertEqual(s.slot_of_frame(t), 1)
        self.assertIsNone(s.slot_of_frame("[WM-DOOM] lanzado pid=40"))


class Timedemo(unittest.TestCase):
    def test_reads_result_of_chocolate_doom(self):
        s = probe()
        # Formato de G_CheckDemoStatus en chocolate-doom 3.1.0 (va por I_Error a stderr).
        game, real, fps = s.fps_of("ruido\ntimed 2134 gametics in 1067 realtics (70.000000 fps)\n\n")
        self.assertEqual((game, real), (2134, 1067))
        self.assertAlmostEqual(fps, 70.0)
        # Sin los fps entre paréntesis (versiones viejas) se calculan: 35 tics por segundo.
        self.assertAlmostEqual(s.fps_of("timed 700 gametics in 350 realtics")[2], 70.0)
        self.assertEqual(s.fps_of("timed 1 gametics in 2 realtics\ntimed 9 gametics in 3 realtics")[:2], (9, 3))
        self.assertIsNone(s.fps_of("I_InitGraphics: 640x480"))


class Workflow(unittest.TestCase):
    def test_job_doom(self):
        # Sin PyYAML (no está en todos los entornos de check_repo): el bloque del job `doom`
        # es lo que va desde «  doom:» hasta el siguiente job de dos espacios o el final.
        t = FLOW.read_text(encoding="utf-8")
        m = re.search(r"^  doom:\n(.*?)(?=^  [A-Za-z0-9_-]+:\n|\Z)", t, re.M | re.S)
        self.assertIsNotNone(m, "falta el job doom")
        job = m[1]
        cond = re.search(r"^    if: (.*(?:\n      .*)*)", job, re.M)
        self.assertIsNotNone(cond)
        for key in ("[doom probe]", "workflow_dispatch", "schedule"):
            self.assertIn(key, cond[1])
        self.assertRegex(job, r"cancel-in-progress: false")
        self.assertIn("uses: ./.github/actions/setup", job, "la imagen se construye como en la suite")
        self.assertIn("scripts/ci_doom_probe.sh", job)
        uploads = re.findall(r"uses: actions/upload-artifact@\S+(.*?)(?=\n      - |\Z)", job, re.S)
        self.assertEqual(len(uploads), 1)
        self.assertIn("path: build/sonda-doom/", uploads[0])
        self.assertRegex(job, r"if: always\(\)\n\s+uses: actions/upload-artifact|uses: actions/upload-artifact@\S+\n(?:\s+.*\n)*?\s+if: always\(\)")

    def test_script(self):
        self.assertTrue(os.access(SCRIPT, os.X_OK), "ci_doom_probe.sh debe ser ejecutable")
        t = SCRIPT.read_text(encoding="utf-8")
        self.assertIn("scripts/probe_doom.py", t)
        self.assertIn("--cache-local", t)
        self.assertIn('--evidence "$out_dir"', t)
        self.assertIn("out_dir=build/sonda-doom", t)
        for capture in re.findall(r'evid / "([^"]+\.png)"', PROBE.read_text(encoding="utf-8")):
            self.assertIn(capture, t, f"el guion no comprueba la captura {capture}")


if __name__ == "__main__":
    unittest.main()
