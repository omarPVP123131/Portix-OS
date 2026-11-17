# Toolchain para compilar dentro de Portix OS.
# Portix ejecuta binarios Linux x86_64 sin modificar, pero su `uname -s`
# devuelve "Portix" y CMake no tiene fichero Platform/Portix: sin esto,
# CMAKE_SYSTEM_NAME queda desconocido y la deteccion de arquitectura
# multiarch (y con ella find_package en modo config) no recorre
# /usr/lib/x86_64-linux-gnu. Es el mecanismo estandar de CMake para
# describir el sistema destino; no altera el codigo compilado.
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_LIBRARY_ARCHITECTURE x86_64-linux-gnu)
set(CMAKE_C_COMPILER /usr/bin/x86_64-linux-gnu-gcc-14)
set(CMAKE_CXX_COMPILER /usr/bin/x86_64-linux-gnu-g++-14)
set(Qt6_DIR /usr/lib/x86_64-linux-gnu/cmake/Qt6)
