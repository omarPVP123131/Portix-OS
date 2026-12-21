#!/usr/bin/env python3
"""Predicados exactos de T-035: cada control debe detectar su omisión concreta."""
import re

NOMBRE = "/usr/local/t035mem"
MODOS = ("control-munmap", "munmap", "control-fixed", "fixed", "control-fork", "fork",
         "control-madvise", "madvise", "control-madvise-ro", "madvise-ro",
         "control-madvise-rw", "madvise-rw", "control-user", "user", "user-read",
         "control-pipe", "pipe-invalid", "control-socket", "socket-invalid",
         "control-pipe-partial", "pipe-partial", "control-socket-partial", "socket-partial",
         "control-lazy-accessible", "control-lazy-unmapped", "lazy",
         "control-stack-accessible", "guarded-stack", "growing-stack",
         "guarded-materialized")


def lineas_esperadas(modo):
    if modo not in MODOS:
        raise ValueError("modo inválido")
    p = f"[T035] modo={modo} "
    e = f"[T035-ERROR] modo={modo} "
    intermedias = {
        "control-munmap": [e + "fase=desmapeada esperado=rc:-1,errno:12 observado=rc:0,errno:0"],
        "munmap": [p + "fase=desmapeada rc=-1 errno=12", p + "fase=remapeada inicial=0 nueva=42"],
        "control-fixed": [e + "fase=map-fixed esperado=valor:0 observado=valor:77"],
        "fixed": [p + "fase=map-fixed inicial=0 nueva=99", p + "fase=limpieza rc=-1 errno=12"],
        "control-fork": [e + "fase=aislamiento esperado=valor:77 observado=valor:99"],
        "fork": [p + "fase=hijo estado=0", p + "fase=aislamiento padre=77 hijo=99"],
        "control-madvise": [e + "fase=descarte esperado=valor:0 observado=valor:77"],
        "madvise": [p + "fase=descarte valor=0"],
        "control-madvise-ro": [e + "fase=descarte esperado=valor:0 observado=valor:77"],
        "madvise-ro": [p + "fase=descarte valor=0"],
        "control-madvise-rw": [e + "fase=descarte esperado=valor:0 observado=valor:77"],
        "madvise-rw": [p + "fase=descarte valor=0"],
        "control-pipe": [e + "fase=write-invalida esperado=rc:-1,errno:14 observado=rc:1,errno:0"],
        "pipe-invalid": [p + "fase=write-invalida rc=-1 errno=14 receptor-vacio=si"],
        "control-socket": [e + "fase=write-invalida esperado=rc:-1,errno:14 observado=rc:1,errno:0"],
        "socket-invalid": [p + "fase=write-invalida rc=-1 errno=14 receptor-vacio=si"],
        "control-pipe-partial": [e + "fase=write-invalida esperado=rc:-1,errno:14 observado=rc:256,errno:0"],
        "pipe-partial": [p + "fase=write-invalida rc=-1 errno=14 receptor-vacio=si"],
        "control-socket-partial": [e + "fase=write-invalida esperado=rc:-1,errno:14 observado=rc:256,errno:0"],
        "socket-partial": [p + "fase=write-invalida rc=-1 errno=14 receptor-vacio=si"],
        "control-lazy-accessible": [e + "fase=lectura esperado=senal:11,codigo:2,faltas:1 observado=valor:0,codigo:0,faltas:0"],
        "control-lazy-unmapped": [e + "fase=lectura esperado=senal:11,codigo:2,faltas:1 observado=valor:256,codigo:1,faltas:1"],
        "lazy": [p + "fase=lectura senal=11 codigo=2 faltas=1 direccion=correcta", p + "fase=restauracion inicial=0 nueva=77"],
        "control-stack-accessible": [e + "fase=lectura esperado=senal:11,codigo:2,faltas:1 observado=valor:0,codigo:0,faltas:0"],
        "guarded-stack": [p + "fase=lectura senal=11 codigo=2 faltas=1 direccion=correcta", p + "fase=restauracion inicial=0 nueva=77"],
        "growing-stack": [p + "fase=crecimiento inicial=0 nueva=77"],
        "guarded-materialized": [p + "fase=materializada valor=77",
                                    p + "fase=lectura-prohibida senal=11 codigo=2 faltas=1 direccion=correcta",
                                    p + "fase=lectura-permitida valor=77",
                                    p + "fase=escritura-prohibida senal=11 codigo=2 faltas=1 direccion=correcta",
                                    p + "fase=restauracion inicial=77 nueva=88"],
        "control-user": [e + "fase=write esperado=rc:-1,errno:14 observado=rc:1,errno:0"],
        "user": [p + "fase=write rc=-1 errno=14"],
        "user-read": [p + "fase=write rc=1 valor=77"],
    }[modo]
    resultado = [p + "inicio", *intermedias, p + "fin"]
    if not modo.startswith("control-"):
        resultado.append(f"[T035] PASS modo={modo}")
    return resultado


def evaluar_cuerpo(texto, modo, codigo):
    """Acepta sólo salida, orden y código exactos; no trata un error genérico como control."""
    esperado = lineas_esperadas(modo)
    codigo_esperado = 1 if modo.startswith("control-") else 0
    if codigo != codigo_esperado:
        return False, f"salida {codigo}, esperada {codigo_esperado}"
    observadas = [l for l in texto.replace("\r", "").splitlines()
                  if l.startswith("[T035]") or l.startswith("[T035-ERROR]")]
    if observadas != esperado:
        return False, f"etapas distintas: observadas={observadas!r}; esperadas={esperado!r}"
    return True, "código y etapas exactos"


def resultado_vm(texto, modo):
    """(aprobado, terminado, detalle); una salida de hijo no sustituye al PID líder."""
    texto = texto.replace("\r", "")
    nombre = re.escape(NOMBRE)
    entradas = list(re.finditer(r"(?m)^\[R3\] enter PID=(\d+) name='" + nombre + r"'(?:\s|$)", texto))
    if len(entradas) != 1:
        return False, False, "sin entrada Ring 3 inequívoca"
    entrada = entradas[0]
    pid = entrada.group(1)
    patron = r"(?m)^PROC: exit PID=" + re.escape(pid) + r" name='" + nombre + r"' code=(-?\d+)(?:\s|$)"
    salidas = list(re.finditer(patron, texto[entrada.end():]))
    if not salidas:
        return False, False, f"PID líder {pid} no terminó"
    if len(salidas) != 1:
        return False, True, f"salida ambigua del PID {pid}"
    salida = salidas[0]
    cuerpo = texto[entrada.end():entrada.end() + salida.start()]
    codigo = int(salida.group(1))
    ok, detalle = evaluar_cuerpo(cuerpo, modo, codigo)
    return ok, True, f"PID {pid}: {detalle}"
