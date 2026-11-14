/* Sonda T-006 sin libc: mremap, VMA perezosas y high-water de mmap. */
typedef unsigned long usize;

static long sc6(long n, long a1, long a2, long a3, long a4, long a5, long a6) {
    register long r10 __asm__("r10") = a4;
    register long r8 __asm__("r8") = a5;
    register long r9 __asm__("r9") = a6;
    long r;
    __asm__ volatile("syscall" : "=a"(r)
        : "a"(n), "D"(a1), "S"(a2), "d"(a3), "r"(r10), "r"(r8), "r"(r9)
        : "rcx", "r11", "memory");
    return r;
}

static void msg(const char *s) {
    usize n = 0;
    while (s[n]) n++;
    sc6(1, 2, (long)s, (long)n, 0, 0, 0);
}

static int error(int code, const char *s) {
    msg(s);
    return code;
}

static long map_page(void) {
    return sc6(9, 0, 4096, 3, 0x22, -1, 0); /* mmap RW PRIVATE|ANON */
}

static int probar_vecina(void) {
    const long pg = 4096;
    long a = map_page();
    long b = map_page();
    if ((usize)a >= (usize)-4095 || (usize)b >= (usize)-4095)
        return error(1, "[T006-MREMAP-FAIL] mmap inicial\n");
    if (b != a + pg)
        return error(2, "[T006-MREMAP-FAIL] VMA no adyacentes\n");

    *(volatile unsigned char *)a = 0x5a; /* solo a se materializa; b sigue perezosa */
    long r = sc6(25, a, pg, 2 * pg, 1, 0, 0); /* MREMAP_MAYMOVE */
    if ((usize)r >= (usize)-4095)
        return error(3, "[T006-MREMAP-FAIL] syscall mremap\n");
    if (r == a)
        return error(4, "[T006-MREMAP-FAIL] crecio sobre la VMA vecina perezosa\n");
    if (*(volatile unsigned char *)r != 0x5a)
        return error(5, "[T006-MREMAP-FAIL] payload no preservado\n");
    if (*(volatile unsigned char *)b != 0)
        return error(6, "[T006-MREMAP-FAIL] vecina no nace a cero\n");
    if (*(volatile unsigned char *)(r + pg) != 0)
        return error(7, "[T006-MREMAP-FAIL] expansion no nace a cero\n");

    *(volatile unsigned char *)b = 0xa5;
    *(volatile unsigned char *)(r + pg) = 0x3c;
    if (*(volatile unsigned char *)b != 0xa5 || *(volatile unsigned char *)(r + pg) != 0x3c)
        return error(8, "[T006-MREMAP-FAIL] VMA no independientes\n");

    sc6(11, r, 2 * pg, 0, 0, 0, 0);
    sc6(11, b, pg, 0, 0, 0, 0);
    msg("[T006-MREMAP-NEIGHBOR-PASS] lazy_neighbor=1\n");
    return 0;
}

static int probar_highwater(void) {
    const long pg = 4096;
    long a = map_page();
    if ((usize)a >= (usize)-4095)
        return error(9, "[T006-MREMAP-FAIL] mmap highwater\n");
    *(volatile unsigned char *)a = 0x6b;

    /* Sin vecina: puede crecer in-place. El siguiente mmap automático jamás
       debe caer dentro del nuevo rango, tanto si hubo movimiento como si no. */
    long r = sc6(25, a, pg, 2 * pg, 1, 0, 0);
    if ((usize)r >= (usize)-4095)
        return error(10, "[T006-MREMAP-FAIL] expansion highwater\n");
    long b = map_page();
    if ((usize)b >= (usize)-4095)
        return error(11, "[T006-MREMAP-FAIL] mmap posterior\n");
    if (b < r + 2 * pg && b + pg > r)
        return error(12, "[T006-MREMAP-FAIL] mmap_base reutilizo la expansion in-place\n");
    if (*(volatile unsigned char *)r != 0x6b)
        return error(13, "[T006-MREMAP-FAIL] payload highwater\n");

    *(volatile unsigned char *)(r + pg) = 0x3c;
    *(volatile unsigned char *)b = 0xa5;
    if (*(volatile unsigned char *)(r + pg) != 0x3c || *(volatile unsigned char *)b != 0xa5)
        return error(14, "[T006-MREMAP-FAIL] expansion y mmap posterior se solapan\n");

    sc6(11, r, 2 * pg, 0, 0, 0, 0);
    sc6(11, b, pg, 0, 0, 0, 0);
    return 0;
}

static int probar_pistas(void) {
    const long pg = 4096;
    long a = map_page();
    if ((usize)a >= (usize)-4095)
        return error(15, "[T006-MREMAP-FAIL] mmap base para pistas\n");

    /* La pista libre coincide con el high-water actual. Debe consumirlo para
       que una segunda pista ocupada o un mmap(0) no sustituyan este mapping. */
    long hint = a + pg;
    long h = sc6(9, hint, pg, 3, 0x22, -1, 0);
    if (h != hint)
        return error(16, "[T006-MREMAP-FAIL] pista libre no respetada\n");
    *(volatile unsigned char *)h = 0x6b;

    long b = sc6(9, hint, pg, 3, 0x22, -1, 0);
    if ((usize)b >= (usize)-4095)
        return error(17, "[T006-MREMAP-FAIL] pista ocupada sin fallback\n");
    if (b == hint || (b < hint + pg && b + pg > hint))
        return error(18, "[T006-MREMAP-FAIL] pista ocupada sustituyo el mapping\n");
    if (*(volatile unsigned char *)h != 0x6b)
        return error(19, "[T006-MREMAP-FAIL] payload de pista no preservado\n");

    long c = map_page();
    if ((usize)c >= (usize)-4095)
        return error(20, "[T006-MREMAP-FAIL] mmap(0) posterior a pistas\n");
    if ((c < h + pg && c + pg > h) || (c < b + pg && c + pg > b))
        return error(21, "[T006-MREMAP-FAIL] mmap(0) solapa una pista\n");

    *(volatile unsigned char *)b = 0xa5;
    *(volatile unsigned char *)c = 0x3c;
    if (*(volatile unsigned char *)h != 0x6b ||
        *(volatile unsigned char *)b != 0xa5 ||
        *(volatile unsigned char *)c != 0x3c)
        return error(22, "[T006-MREMAP-FAIL] mappings de pistas no independientes\n");

    sc6(11, a, pg, 0, 0, 0, 0);
    sc6(11, h, pg, 0, 0, 0, 0);
    sc6(11, b, pg, 0, 0, 0, 0);
    sc6(11, c, pg, 0, 0, 0, 0);

    /* Una pista libre por encima de la base también debe proteger una reserva
       que todavía es perezosa frente a mmap(0), sin una pista ocupada entre
       ambas operaciones. El rango automático de tres páginas alcanzaría h2
       si la base no avanzase. */
    long d = map_page();
    if ((usize)d >= (usize)-4095)
        return error(23, "[T006-MREMAP-FAIL] mmap base para pista alta\n");
    *(volatile unsigned char *)d = 0x4d;
    long h2 = d + 3 * pg;
    long h2r = sc6(9, h2, 2 * pg, 3, 0x22, -1, 0);
    if (h2r != h2)
        return error(24, "[T006-MREMAP-FAIL] pista alta libre no respetada\n");
    long e = sc6(9, 0, 3 * pg, 3, 0x22, -1, 0);
    if ((usize)e >= (usize)-4095)
        return error(25, "[T006-MREMAP-FAIL] mmap(0) tras pista perezosa\n");
    if (e < h2 + 2 * pg && e + 3 * pg > h2)
        return error(26, "[T006-MREMAP-FAIL] mmap(0) sustituyo pista perezosa\n");
    *(volatile unsigned char *)h2 = 0x7a;
    *(volatile unsigned char *)(h2 + pg) = 0x7b;
    *(volatile unsigned char *)e = 0x8a;

    /* Una pista libre por debajo de la base no debe hacer retrocederla. */
    long low = sc6(9, a, pg, 3, 0x22, -1, 0);
    if (low != a)
        return error(27, "[T006-MREMAP-FAIL] pista baja libre no respetada\n");
    *(volatile unsigned char *)low = 0x2d;
    long f = sc6(9, 0, 8 * pg, 3, 0x22, -1, 0);
    if ((usize)f >= (usize)-4095)
        return error(28, "[T006-MREMAP-FAIL] mmap(0) tras pista baja\n");
    if ((f < d + pg && f + 8 * pg > d) ||
        (f < h2 + 2 * pg && f + 8 * pg > h2) ||
        (f < e + 3 * pg && f + 8 * pg > e) ||
        (f < low + pg && f + 8 * pg > low))
        return error(29, "[T006-MREMAP-FAIL] pista baja hizo retroceder la base\n");
    if (*(volatile unsigned char *)d != 0x4d ||
        *(volatile unsigned char *)h2 != 0x7a ||
        *(volatile unsigned char *)(h2 + pg) != 0x7b ||
        *(volatile unsigned char *)e != 0x8a ||
        *(volatile unsigned char *)low != 0x2d)
        return error(30, "[T006-MREMAP-FAIL] payload tras pista alta/baja\n");

    sc6(11, d, pg, 0, 0, 0, 0);
    sc6(11, h2, 2 * pg, 0, 0, 0, 0);
    sc6(11, e, 3 * pg, 0, 0, 0, 0);
    sc6(11, low, pg, 0, 0, 0, 0);
    sc6(11, f, 8 * pg, 0, 0, 0, 0);
    msg("[T006-MMAP-HINTS-PASS] occupied=1 lazy=1 low=1\n");
    return 0;
}

__attribute__((noreturn)) void _start(void) {
    long rc = probar_vecina();
    if (!rc) rc = probar_highwater();
    if (!rc) rc = probar_pistas();
    if (!rc) msg("[T006-MREMAP-PASS] lazy_neighbor=1 highwater=1 hints=1 payload=1 independent=1\n");
    sc6(60, rc, 0, 0, 0, 0, 0);
    __builtin_unreachable();
}
