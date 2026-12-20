"""T-226: DOOM de Debian instalado dentro de Portix y lanzado desde portix-wm.

La sonda (scripts/sonda_doom.py) instala `chocolate-doom` y `freedoom` con `pkg deb-add` dentro
del invitado y necesita KVM y red: corre en la CI (`.github/workflows/sonda-gui.yml`, trabajo
`doom`). Estas pruebas vigilan, sin arrancar nada, que lo que la sonda mide siga existiendo:

- portix-wm emite cada marcador que espera la sonda ([WM-DOOM] ..., el menú de inicio);
- el icono que pulsa la sonda es el sexto de `draw_desktop_icons` y su zona de clic lo incluye;
- el timedemo usa los mismos argumentos que el icono (no se mide otra cosa que lo que se lanza);
- la orden de instalar que muestra el icono es la que ejecuta la sonda;
- la sesión no se cierra por inactividad con DOOM en marcha, y lo detiene al cerrarse;
- el resultado del timedemo de chocolate-doom se lee bien (fps);
- el workflow lanza la sonda con «[sonda doom]», a mano y cada semana, y sube las capturas.

    cd scripts && python3 -m unittest test_sonda_doom
"""
from __future__ import annotations

import os
from pathlib import Path
import re
import sys
import unittest

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(RAIZ / "scripts"))

WM = RAIZ / "userland" / "bin" / "portix-wm" / "src" / "main.rs"
# [T-268] main.rs se partió en submódulos (y `main()` en los pasos de main_loop.rs): se leen todos.
WM_MODULES = ("main", "main_loop", "calculator", "sessions", "help", "doom", "window", "draw", "args")
WL = RAIZ / "userland" / "bin" / "portix-wl" / "src" / "real.rs"
SONDA = RAIZ / "scripts" / "sonda_doom.py"
GUION = RAIZ / "scripts" / "ci_sonda_doom.sh"
FLUJO = RAIZ / ".github" / "workflows" / "sonda-gui.yml"


def wm() -> str:
    return "\n".join((WM.parent / f"{m}.rs").read_text(encoding="utf-8") for m in WM_MODULES)


def wl() -> str:
    """real.rs y sus submódulos de real/ (T-268)."""
    return "\n".join([WL.read_text(encoding="utf-8")] +
                     [f.read_text(encoding="utf-8") for f in sorted((WL.parent / "real").glob("*.rs"))])


def sonda():
    import sonda_doom
    return sonda_doom


class LanzadorDelEscritorio(unittest.TestCase):
    def test_portix_wm_emite_los_marcadores_de_la_sonda(self):
        fuente = SONDA.read_text(encoding="utf-8")
        esperados = set(re.findall(r'wait_for_pattern\("(\[[A-Z0-9-]+\][^"]*)"', fuente))
        self.assertTrue({"[WM-DOOM] no instalado", "[WM-DOOM] lanzado",
                         "[WM-DOOM] terminado"} <= esperados, esperados)
        t = wm()
        # Los de portix-wm; «[RUN] de vuelta en la consola» lo emite el núcleo.
        del_wm = {m for m in esperados if m.startswith(("[WM-", "[PORTIX-WM]", "[T006-WM-"))}
        self.assertGreaterEqual(len(del_wm), 5, del_wm)
        for marca in del_wm:
            self.assertTrue(marca in t, f"portix-wm ya no emite {marca!r}, que espera la sonda")

    def test_el_icono_que_pulsa_la_sonda_es_el_de_doom(self):
        t = wm()
        cuerpo = t.split("fn draw_desktop_icons", 1)[1].split("\nfn ", 1)[0]
        iconos = re.findall(r'\("([^"]+)",\s*"[^"]*",\s*0x[0-9a-f]+\)', cuerpo)
        self.assertEqual(len(iconos), 6, iconos)
        self.assertEqual(iconos[5].strip(), "DOOM")
        x, y = sonda().ICONO_DOOM
        self.assertTrue(24 <= x < 24 + 48 and 32 + 5 * 68 <= y < 32 + 5 * 68 + 44, (x, y))
        self.assertIn("my < 32 + 6 * 68", t, "la zona de clic de los iconos debe incluir el sexto")
        self.assertIn("icon_idx == 5", t)

    def test_el_timedemo_lanza_lo_mismo_que_el_icono(self):
        t = wm()
        cuerpo = t.split("fn doom_argumentos", 1)[1].split("\n}", 1)[0]
        args = re.findall(r'b"([^"]+)"', cuerpo)
        self.assertEqual(args[0], "-iwad")
        s = sonda()
        self.assertTrue(s.ARGS_TIMEDEMO.startswith(f"-iwad {s.IWAD} " + " ".join(args[1:])),
                        (s.ARGS_TIMEDEMO, args))
        self.assertTrue(s.ARGS_TIMEDEMO.endswith("-timedemo demo1"))
        self.assertIn(f'b"{s.DOOM_BIN}"', t)
        self.assertIn(f'b"{s.IWAD}"', t)

    def test_la_orden_de_instalar_es_la_que_mide_la_sonda(self):
        m = re.search(r'const DOOM_INSTALAR: &str = "([^"]+)";', wm())
        self.assertIsNotNone(m)
        self.assertEqual(m[1], f"pkg deb-add {sonda().PKGS_DOOM}")
        # Desde T-111 L2 el icono lo dice en la Terminal, que es bash: se teclea tal cual, sin `run`.
        self.assertIn('s.aviso(&alloc::format!("DOOM no esta instalado. Con red: {} && {}", DOOM_INSTALAR, DOOM_INSTALAR_GL));',
                      wm(), "lo que el icono dice que se teclee")

    def test_gl_de_mesa_exigido_e_instalado_como_dice_el_icono(self):
        # Sin EGL/GLES2, SDL2 por Wayland se cae en Wayland_DestroyWindow (run 49623144315).
        t, s = wm(), sonda()
        m = re.search(r'const DOOM_INSTALAR_GL: &str = "([^"]+)";', t)
        self.assertIsNotNone(m)
        self.assertEqual(m[1], f"pkg deb-add {s.PKGS_DOOM_GL}")
        self.assertIn("DOOM_INSTALAR, DOOM_INSTALAR_GL", t, "segunda orden que da el icono")
        self.assertNotIn("run pkg deb-add", t, "la Terminal es bash: `run` es de la consola del núcleo")
        libs = re.search(r"const DOOM_LIBS_GL: \[&\[u8\]; \d+\] = \[(.*?)\];", t, re.S)
        self.assertIsNotNone(libs)
        self.assertEqual(tuple(re.findall(r'b"([^"]+)"', libs[1])), s.LIBS_GL)
        self.assertIn("match doom_iwad().filter(|_| doom_falta_gl().is_none())", t,
                      "sin GL el icono no lanza: dice cómo instalarlo")

    def test_doom_pide_el_renderer_gles2_en_el_icono_y_en_la_sonda(self):
        t = wm()
        self.assertRegex(t, r'const DOOM_ENTORNO: \[&\[u8\]; 1\] = \[b"SDL_RENDER_DRIVER=opengles2\\0"\];')
        self.assertIn("server.launch_exec_env(DOOM_BIN, &args, entorno_de(DOOM_BIN))", t)
        # --wayland-exec (lo que usa el timedemo) pasa por entorno_de: mide lo mismo que el icono.
        self.assertIn("server.launch_exec_env(exec_cmd[0], &exec_cmd[..], entorno_de(exec_cmd[0]))", t)
        self.assertIn("server.launch_exec_env(grupo[0], &grupo[..], entorno_de(grupo[0]))", t)
        self.assertNotRegex(t, r"server\.launch_exec\(", "ningún cliente se lanza sin pasar por entorno_de")

    def test_el_entorno_extra_llega_al_execve(self):
        r = wl()
        cuerpo = r.split("fn spawn_wayland_process_env(", 1)[1].split("\n}\n", 1)[0]
        extra = cuerpo.index("for v in extra_env")
        self.assertLess(cuerpo.index('b"HOME=/root\\0"'), extra)
        self.assertLess(extra, cuerpo.index("envp.push(core::ptr::null());"), "antes del NULL final")
        self.assertIn("if v.last() == Some(&0)", cuerpo, "solo cadenas terminadas en NUL")
        self.assertIn("spawn_wayland_process_env(listener_fd, path, args, full_gui_env, debug_wl, gl, &[])", r)

    def test_la_sesion_no_se_cierra_con_doom_en_marcha_y_lo_detiene(self):
        t = wm()
        inactividad = [l for l in t.splitlines() if "idle_ticks >= 60" in l]
        self.assertEqual(len(inactividad), 1)
        self.assertIn("doom_pid <= 0", inactividad[0])
        self.assertRegex(t, r"sys_waitpid\(doom_pid, [^)]*, 1\)", "la recogida no debe bloquear el bucle (WNOHANG)")
        self.assertIn("wayland::stop_child(doom_pid)", t)
        self.assertIn("[WM-DOOM] detenido al cerrar la sesion", t)
        self.assertIn("[WM-DOOM] ya en marcha", t, "un segundo clic no lanza otro DOOM")


class Compositor(unittest.TestCase):
    def test_un_frame_uniforme_se_compone_y_no_corta_al_cliente(self):
        # DOOM y SDL2 empiezan con un frame negro: antes portix-wl lo tomaba por error de
        # protocolo (rc=-22) y el cliente moría por SIGPIPE (run 49642763329).
        r = wl()
        self.assertNotIn("buffer uniforme: no se acepta", r)
        cuerpo = r.split("        if nonuniform {\n            self.valid_frames += 1;", 1)
        self.assertEqual(len(cuerpo), 2, "el frame no uniforme sigue siendo el que cuenta como ventana")
        rama = cuerpo[1].split("        Some(out)", 1)[0]
        self.assertIn("} else if self.frames <= 4 {", rama)
        self.assertIn("[T006-UNIFORME]", rama)
        self.assertNotIn("self.failed = true", rama, "un frame de un solo color no es un error")


class ConfiguracionInicial(unittest.TestCase):
    def test_sin_endoom_y_sin_pisar_la_del_usuario(self):
        t = wm()
        cuerpo = t.split("fn doom_preparar_config", 1)[1].split("\n}", 1)[0]
        self.assertIn("if existe(DOOM_CFG.as_bytes(), 0) { return; }", cuerpo,
                      "lo que el usuario cambie dentro del juego no se pisa")
        self.assertIn("show_endoom", cuerpo)
        self.assertRegex(t, r'const DOOM_CFG: &str = "/root/\.local/share/chocolate-doom/chocolate-doom\.cfg";')
        lanzador = t.split("Some(iwad) => {", 1)[1].split("doom_argumentos(iwad)", 1)[0]
        self.assertIn("doom_preparar_config();", lanzador, "la configuración va antes de lanzar")


class Capturas(unittest.TestCase):
    def test_region_y_cambios(self):
        import tempfile
        from test_sonda_gui_ci import png
        from captura_png import colores_distintos, pixeles_distintos
        with tempfile.TemporaryDirectory() as d:
            a, b, c = (Path(d) / n for n in ("a.png", "b.png", "c.png"))
            fondo = lambda x, y: (x * 7 % 256, y * 5 % 256, (x + y) % 256)  # noqa: E731
            a.write_bytes(png(40, 30, fondo))
            # b: igual salvo un cuadrado de 10x10 en (20, 10)
            b.write_bytes(png(40, 30, lambda x, y: (255, 0, 0) if 20 <= x < 30 and 10 <= y < 20 else fondo(x, y)))
            c.write_bytes(png(20, 30, fondo))
            self.assertEqual(pixeles_distintos(a, b, (0, 0, 40, 30)), 100)
            self.assertEqual(pixeles_distintos(a, b, (0, 0, 20, 30)), 0, "fuera de la caja no cuenta")
            self.assertEqual(pixeles_distintos(a, b, (25, 15, 100, 100)), 25, "la caja se recorta a la imagen")
            self.assertIsNone(pixeles_distintos(a, c, (0, 0, 10, 10)), "tamaños distintos")
            self.assertEqual(colores_distintos(b, caja=(20, 10, 10, 10)), 1)
            self.assertGreater(colores_distintos(b), 100)

    def test_ranura_del_primer_frame(self):
        s = sonda()
        t = ("[WM-SLOT] slot=1 ventana=12 x=620 y=210 w=644 h=512\n"
             "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=1\n"
             "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm slot=0\n")
        self.assertEqual(s.slot_de_frame(t), 1)
        self.assertIsNone(s.slot_de_frame("[WM-DOOM] lanzado pid=40"))


class Timedemo(unittest.TestCase):
    def test_lee_el_resultado_de_chocolate_doom(self):
        s = sonda()
        # Formato de G_CheckDemoStatus en chocolate-doom 3.1.0 (va por I_Error a stderr).
        game, real, fps = s.fps_de("ruido\ntimed 2134 gametics in 1067 realtics (70.000000 fps)\n\n")
        self.assertEqual((game, real), (2134, 1067))
        self.assertAlmostEqual(fps, 70.0)
        # Sin los fps entre paréntesis (versiones viejas) se calculan: 35 tics por segundo.
        self.assertAlmostEqual(s.fps_de("timed 700 gametics in 350 realtics")[2], 70.0)
        self.assertEqual(s.fps_de("timed 1 gametics in 2 realtics\ntimed 9 gametics in 3 realtics")[:2], (9, 3))
        self.assertIsNone(s.fps_de("I_InitGraphics: 640x480"))


class Workflow(unittest.TestCase):
    def test_trabajo_doom(self):
        # Sin PyYAML (no está en todos los entornos de check_repo): el bloque del job `doom`
        # es lo que va desde «  doom:» hasta el siguiente job de dos espacios o el final.
        t = FLUJO.read_text(encoding="utf-8")
        m = re.search(r"^  doom:\n(.*?)(?=^  [A-Za-z0-9_-]+:\n|\Z)", t, re.M | re.S)
        self.assertIsNotNone(m, "falta el job doom")
        trabajo = m[1]
        cond = re.search(r"^    if: (.*(?:\n      .*)*)", trabajo, re.M)
        self.assertIsNotNone(cond)
        for clave in ("[sonda doom]", "workflow_dispatch", "schedule"):
            self.assertIn(clave, cond[1])
        self.assertRegex(trabajo, r"cancel-in-progress: false")
        self.assertIn("uses: ./.github/actions/preparar", trabajo, "la imagen se construye como en la suite")
        self.assertIn("scripts/ci_sonda_doom.sh", trabajo)
        subidas = re.findall(r"uses: actions/upload-artifact@\S+(.*?)(?=\n      - |\Z)", trabajo, re.S)
        self.assertEqual(len(subidas), 1)
        self.assertIn("path: build/sonda-doom/", subidas[0])
        self.assertRegex(trabajo, r"if: always\(\)\n\s+uses: actions/upload-artifact|uses: actions/upload-artifact@\S+\n(?:\s+.*\n)*?\s+if: always\(\)")

    def test_guion(self):
        self.assertTrue(os.access(GUION, os.X_OK), "ci_sonda_doom.sh debe ser ejecutable")
        t = GUION.read_text(encoding="utf-8")
        self.assertIn("scripts/sonda_doom.py", t)
        self.assertIn("--cache-local", t)
        self.assertIn('--evidencias "$salida"', t)
        self.assertIn("salida=build/sonda-doom", t)
        for captura in re.findall(r'evid / "([^"]+\.png)"', SONDA.read_text(encoding="utf-8")):
            self.assertIn(captura, t, f"el guion no comprueba la captura {captura}")


if __name__ == "__main__":
    unittest.main()
