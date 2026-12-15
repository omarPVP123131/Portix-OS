/* p_pty.c — sonda de la disciplina termios del PTY (ICANON/ECHO/VERASE/VEOF).
 * Abre /dev/ptmx, obtiene el slave, activa ICANON|ECHO con tcsetattr y comprueba:
 *   1. ECHO: lo tecleado vuelve al master.
 *   2. ICANON: el slave recibe la línea completa terminada en \n.
 *   3. VERASE: el borrado quita el último carácter de la línea.
 *   4. VEOF: publica lo acumulado sin \n y la lectura siguiente da EOF.
 */
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <termios.h>
#include <unistd.h>

#ifndef TIOCGPTN
#define TIOCGPTN 0x80045430
#endif

/* Lee hasta `esperado` bytes (o agota los intentos); NO sigue leyendo tras
 * recibirlos: una lectura de terminal no pide 256 bytes, pide la respuesta. */
static int leer_todo(int fd, char *buf, int esperado, int intentos) {
    int n = 0;
    while (n < esperado && intentos-- > 0) {
        int r = read(fd, buf + n, esperado - n);
        if (r > 0) { n += r; continue; }
        usleep(20000);
    }
    return n;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int m = open("/dev/ptmx", O_RDWR);
    if (m < 0) { printf("[PTY-FAIL] open ptmx\n"); return 1; }
    int num = -1;
    if (ioctl(m, TIOCGPTN, &num) != 0) { printf("[PTY-FAIL] TIOCGPTN\n"); return 1; }
    char ruta[32];
    snprintf(ruta, sizeof ruta, "/dev/pts/%d", num);
    int s = open(ruta, O_RDWR);
    if (s < 0) { printf("[PTY-FAIL] open %s\n", ruta); return 1; }

    struct termios t;
    if (ioctl(s, TCGETS, &t) != 0) { printf("[PTY-FAIL] TCGETS\n"); return 1; }
    t.c_lflag = ICANON | ECHO | ECHOE;   /* disciplina completa */
    t.c_iflag = 0;
    t.c_cc[VEOF] = 4;    /* ^D */
    t.c_cc[VERASE] = 8;  /* ^H */
    t.c_cc[VEOL] = 0;
    if (ioctl(s, TCSETS, &t) != 0) { printf("[PTY-FAIL] TCSETS\n"); return 1; }

    char buf[256];

    /* 1+2. ECHO + línea canónica */
    if (write(m, "hola\n", 5) != 5) { printf("[PTY-FAIL] write\n"); return 1; }
    int ne = leer_todo(m, buf, 5, 100);
    if (ne == 5 && memcmp(buf, "hola\n", 5) == 0) printf("[PTY-OK] echo\n");
    else { printf("[PTY-FAIL] echo n=%d\n", ne); return 1; }
    int nl = leer_todo(s, buf, 5, 100);
    if (nl == 5 && memcmp(buf, "hola\n", 5) == 0) printf("[PTY-OK] canon\n");
    else { printf("[PTY-FAIL] canon n=%d\n", nl); return 1; }

    /* 3. VERASE (^H borra la 'y') */
    if (write(m, "xy\010z\n", 5) != 5) { printf("[PTY-FAIL] write\n"); return 1; }   /* x y BS z NL */
    ne = leer_todo(m, buf, 7, 100); /* eco x y BS SP BS z NL (se descarta) */
    nl = leer_todo(s, buf, 3, 100); /* resultado: "xz\n" (VERASE borra 1) */
    if (nl == 3 && memcmp(buf, "xz\n", 3) == 0) printf("[PTY-OK] erase\n");
    else {
        printf("[PTY-FAIL] erase ne=%d nl=%d bytes=", ne, nl);
        for (int i = 0; i < nl && i < 8; i++) printf("%02x ", (unsigned char)buf[i]);
        printf("\n");
        return 1;
    }

    /* 4. VEOF: "ab" sin \n y luego EOF */
    if (write(m, "ab\004", 3) != 3) { printf("[PTY-FAIL] write\n"); return 1; }
    nl = leer_todo(s, buf, 2, 100); /* resultado: "ab" */
    if (nl == 2 && memcmp(buf, "ab", 2) == 0) printf("[PTY-OK] veof-line\n");
    else { printf("[PTY-FAIL] veof-line n=%d\n", nl); return 1; }
    if (write(m, "\004", 1) != 1) { printf("[PTY-FAIL] write\n"); return 1; }
    nl = read(s, buf, sizeof buf);   /* una sola lectura: 0 = EOF, no reintentar */
    if (nl == 0) printf("[PTY-OK] veof-eof\n");
    else { printf("[PTY-FAIL] veof-eof n=%d\n", nl); return 1; }

    printf("[PTY] disciplina termios verificada\n");
    return 0;
}
