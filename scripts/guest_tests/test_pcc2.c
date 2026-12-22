/* PCC v1.1: struct, switch, #define, enum, inicializadores */
#include <stdio.h>
#define MAX_POINTS 4
#define GREETING "estructuras"
enum Color { RED, GREEN = 5, BLUE };

struct Point { int x; int y; char label; };
typedef struct Node { int value; struct Node *sig; } Node;

struct Point points[MAX_POINTS];
int table[] = {10, 20, 30, 40, 50};
char name[] = "Portix";

int dist2(struct Point *a, struct Point *b) {
    int dx = a->x - b->x, dy = a->y - b->y;
    return dx * dx + dy * dy;
}

char *color_to_text(int c) {
    switch (c) {
        case RED: return "rojo";
        case GREEN: return "verde";
        case BLUE: return "azul";
        default: return "desconocido";
    }
}

int main() {
    printf("== PCC v1.1: %s ==\n", GREETING);
    for (int i = 0; i < MAX_POINTS; i++) { points[i].x = i * 3; points[i].y = i * 4; points[i].label = 'A' + i; }
    struct Point *p = &points[3];
    printf("p=(%d,%d,'%c') dist2(p0,p3)=%d sizeof(struct Punto)=%d\n", p->x, p->y, p->label, dist2(&points[0], p), sizeof(struct Point));
    Node n3; n3.value = 3; n3.sig = 0;
    Node n2; n2.value = 2; n2.sig = &n3;
    Node n1; n1.value = 1; n1.sig = &n2;
    int sum = 0;
    for (Node *it = &n1; it; it = it->sig) sum += it->value;
    printf("lista enlazada: suma=%d\n", sum);
    int total = 0;
    for (int i = 0; i < 5; i++) total += table[i];
    printf("tabla[]: total=%d sizeof=%d nombre=\"%s\" (%d bytes)\n", total, sizeof(table), name, sizeof(name));
    printf("colores: %s %s %s %s (VERDE=%d)\n", color_to_text(RED), color_to_text(GREEN), color_to_text(BLUE), color_to_text(9), GREEN);
    int fallthroughs = 0;
    for (int k = 0; k < 4; k++) {
        switch (k) {
            case 0: fallthroughs += 1;
            case 1: fallthroughs += 10; break;
            case 2: fallthroughs += 100; break;
        }
    }
    printf("switch con caida: %d\n", fallthroughs);
    puts("[PCC11-PASS] struct/switch/define/enum verificados");
    return 0;
}
