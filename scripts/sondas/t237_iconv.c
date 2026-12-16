/* scripts/sondas/t237_iconv.c — [T-237] iconv de la glibc de Debian dentro de Portix.
 *
 * Se compila en el anfitrión SIN -static: corre con la glibc y los conversores (`gconv`) de la
 * raíz de Portix, que es lo que se prueba.
 *
 *   t237 base      la raíz tal como la deja scripts/paquetes_base.py: UTF-8 a UTF-16 y a
 *                  ISO-8859-1 con los bytes exactos, EILSEQ con lo que ISO-8859-1 no tiene, y
 *                  IBM037 (uno de los módulos quitados) no está: iconv_open da EINVAL.
 *   t237 completo  después de reinstalar libc6 con `pkg deb-add`: lo mismo, e IBM037 vuelve a
 *                  convertir.
 *
 * El programa decide el resultado: imprime T237-n: ok|FALLO y al final [T237-PASS] o [T237-FAIL].
 */
#include <errno.h>
#include <iconv.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static int failure_count = 0;

/* Convierte `utf8_text` a `target_charset`. Devuelve 0 y deja los bytes en `out` (`*out_len`),
 * o el errno del fallo. */
static int convert_from_utf8(const char *target_charset, const char *utf8_text,
                             uint8_t *out, size_t out_capacity, size_t *out_len)
{
    iconv_t converter = iconv_open(target_charset, "UTF-8");
    if (converter == (iconv_t)-1)
        return errno;
    char *input = (char *)utf8_text;
    size_t input_left = strlen(utf8_text);
    char *output = (char *)out;
    size_t output_left = out_capacity;
    size_t result = iconv(converter, &input, &input_left, &output, &output_left);
    int saved_errno = errno;
    iconv_close(converter);
    if (result == (size_t)-1)
        return saved_errno;
    *out_len = out_capacity - output_left;
    return 0;
}

static void report_check(int number, const char *description, int passed)
{
    printf("T237-%d: %s (%s)\n", number, passed ? "ok" : "FALLO", description);
    if (!passed)
        failure_count++;
}

static int bytes_equal(const uint8_t *actual, size_t actual_len, const uint8_t *expected, size_t expected_len)
{
    return actual_len == expected_len && memcmp(actual, expected, actual_len) == 0;
}

/* «ñ€» (U+00F1, U+20AC) en UTF-8 y en UTF-16LE; «ñandú» en UTF-8 y en ISO-8859-1. */
static const char N_TILDE_EURO_UTF8[] = "\xc3\xb1\xe2\x82\xac";
static const uint8_t N_TILDE_EURO_UTF16LE[] = { 0xF1, 0x00, 0xAC, 0x20 };
static const char NANDU_UTF8[] = "\xc3\xb1" "and\xc3\xba";
static const uint8_t NANDU_LATIN1[] = { 0xF1, 0x61, 0x6E, 0x64, 0xFA };
static const char EURO_UTF8[] = "\xe2\x82\xac";
static const uint8_t EBCDIC_UPPER_A = 0xC1;

static int is_utf16_with_bom(const uint8_t *out, size_t len)
{
    if (len != 6)
        return 0;
    int little_endian = out[0] == 0xFF && out[1] == 0xFE && bytes_equal(out + 2, 4, N_TILDE_EURO_UTF16LE, 4);
    int big_endian = out[0] == 0xFE && out[1] == 0xFF && out[2] == 0x00 && out[3] == 0xF1;
    return little_endian || big_endian;
}

int main(int argc, char **argv)
{
    int libc6_reinstalled = argc > 1 && strcmp(argv[1], "completo") == 0;
    uint8_t out[64];
    size_t len = 0;
    int err;

    err = convert_from_utf8("UTF-16LE", N_TILDE_EURO_UTF8, out, sizeof out, &len);
    report_check(1, "UTF-8 a UTF-16LE con los bytes exactos",
                 err == 0 && bytes_equal(out, len, N_TILDE_EURO_UTF16LE, sizeof N_TILDE_EURO_UTF16LE));

    err = convert_from_utf8("UTF-16", N_TILDE_EURO_UTF8, out, sizeof out, &len);
    report_check(2, "UTF-8 a UTF-16 con BOM", err == 0 && is_utf16_with_bom(out, len));

    err = convert_from_utf8("ISO-8859-1", NANDU_UTF8, out, sizeof out, &len);
    report_check(3, "UTF-8 a ISO-8859-1 con los bytes exactos",
                 err == 0 && bytes_equal(out, len, NANDU_LATIN1, sizeof NANDU_LATIN1));

    /* El euro no existe en ISO-8859-1: EILSEQ, no un byte inventado. */
    err = convert_from_utf8("ISO-8859-1", EURO_UTF8, out, sizeof out, &len);
    report_check(4, "el euro a ISO-8859-1 da EILSEQ", err == EILSEQ);

    /* IBM037 (EBCDIC) solo está con el paquete libc6 entero. */
    err = convert_from_utf8("IBM037", "A", out, sizeof out, &len);
    if (libc6_reinstalled)
        report_check(5, "IBM037 convierte tras reinstalar libc6", err == 0 && len == 1 && out[0] == EBCDIC_UPPER_A);
    else
        report_check(5, "IBM037 no esta en la raiz (iconv_open da EINVAL)", err == EINVAL);

    if (failure_count == 0)
        printf("[T237-PASS] iconv %s: UTF-16, ISO-8859-1 e IBM037 como se espera\n",
               libc6_reinstalled ? "completo" : "base");
    else
        printf("[T237-FAIL] %d comprobaciones fallan\n", failure_count);
    return failure_count == 0 ? 0 : 1;
}
