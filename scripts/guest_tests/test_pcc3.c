/* Prueba real de PCC v1.2: union, static local y asignacion de struct por valor.
 * Compilada y ejecutada DENTRO de Portix por /bin/portix-cc. Cada linea impresa
 * la comprueba la suite headless; si el compilador falla, la suite falla. */
struct Vec3 { int x; int y; int z; };

union Cell {
    int integer;
    char letters[8];
    struct Vec3 *ptr;
};

int counter(void) {
    static int times = 100;   /* se inicializa una sola vez */
    times += 1;
    return times;
}

int next_id(void) {
    static int id;            /* sin inicializador: cero */
    return ++id;
}

struct Vec3 origin = { 1, 2, 3 };

int main(int argc, char **argv) {
    union Cell c;
    c.integer = 0x41424344;    /* "DCBA" en little endian */
    printf("union: sizeof=%d entero=%x letras[0]='%c' letras[3]='%c'\n", sizeof(union Cell), c.integer, c.letters[0], c.letters[3]);
    c.letters[0] = 'Z';
    printf("union solapada: entero=%x\n", c.integer);

    int a = counter(); int b = counter(); int d = counter();
    int i1 = next_id(); int i2 = next_id(); int i3 = next_id();
    printf("static local: %d %d %d ids=%d,%d,%d\n", a, b, d, i1, i2, i3);

    struct Vec3 v;
    v = origin;               /* copia por valor (rep movsb) */
    v.x = 10;
    struct Vec3 w = v;        /* inicializacion por copia */
    w.z = 30;
    printf("struct por valor: origen=(%d,%d,%d) v=(%d,%d,%d) w=(%d,%d,%d)\n", origin.x, origin.y, origin.z, v.x, v.y, v.z, w.x, w.y, w.z);

    struct Vec3 arr[3];
    arr[0] = w; arr[1] = v; arr[2] = origin;
    int sum = 0;
    for (int i = 0; i < 3; i++) sum += arr[i].x + arr[i].y + arr[i].z;
    printf("arreglo de structs copiados: suma=%d\n", sum);
    puts("[PCC12-PASS] union/static/struct-por-valor verificados");
    return 0;
}
