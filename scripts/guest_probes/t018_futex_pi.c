/* T-018: FUTEX_WAKE_OP y mutex con herencia de prioridad (FUTEX_LOCK_PI /
 * FUTEX_UNLOCK_PI / FUTEX_TRYLOCK_PI) tal como los usa la glibc del anfitrion.
 *
 *  T018-1  mutex PTHREAD_PRIO_INHERIT: 8 hilos x 5000 secciones criticas con
 *          trabajo dentro (contencion real: el nucleo debe bloquear en LOCK_PI
 *          y TRASPASAR la propiedad en UNLOCK_PI). Contador == 40000.
 *  T018-2  pthread_mutex_trylock sobre un mutex PI que tiene otro hilo -> EBUSY
 *          (FUTEX_TRYLOCK_PI devuelve EAGAIN al nucleo; glibc lo traduce).
 *  T018-3  volver a tomar un mutex PI que ya tenemos (PTHREAD_MUTEX_ERRORCHECK)
 *          -> EDEADLK.
 *  T018-4  FUTEX_WAKE_OP directo: 4 hilos esperan en A y 2 en B; una sola
 *          llamada hace *B += 1 (de 0 a 1), despierta a los de A y, como el
 *          valor anterior de B era 0 (CMP_EQ 0), tambien a los de B: devuelve 6.
 *  T018-5  segunda WAKE_OP con la misma condicion sobre B (ahora 1): la
 *          comparacion no se cumple y solo despierta a los de A (4).
 *  T018-6  pthread_cond_broadcast con 8 esperadores: los 8 salen.
 *  T018-7  traspaso DETERMINISTA: main tiene un mutex PI, otro hilo se bloquea
 *          en FUTEX_LOCK_PI (bit FUTEX_WAITERS en la palabra) y main lo suelta:
 *          al volver de unlock la palabra ya lleva el tid del esperador (el
 *          nucleo traspaso la propiedad; sin traspaso valdria 0). T018-1 no lo
 *          garantiza: si los 8 hilos no llegan a coincidir no hay traspaso.
 *
 * Compilado con el gcc del ANFITRION: gcc -O1 -static -pthread (glibc sin modificar).
 */
#define _GNU_SOURCE
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <errno.h>
#include <limits.h>
#include <linux/futex.h>
#include <sys/syscall.h>
#include <time.h>

static int failures = 0;
#define OK(cond, num, msg, ...) do { if (cond) printf("T018-" #num ": ok (" msg ")\n", ##__VA_ARGS__); \
    else { printf("T018-" #num ": FALLO (" msg ")\n", ##__VA_ARGS__); failures++; } } while (0)

/* ---------- T018-1/2/3: mutex PI ---------- */
static pthread_mutex_t mpi;
static volatile long counter = 0;
static volatile long work = 0;

static void *pi_thread(void *a) {
    (void)a;
    for (int i = 0; i < 5000; i++) {
        pthread_mutex_lock(&mpi);
        long c = counter;
        for (int k = 0; k < 50; k++) work += k;   /* seccion critica con trabajo */
        counter = c + 1;
        pthread_mutex_unlock(&mpi);
    }
    return NULL;
}

static pthread_mutex_t m_busy;
static volatile int busy_ready = 0;
static void *busy_thread(void *a) {
    (void)a;
    pthread_mutex_lock(&m_busy);
    __sync_synchronize();
    busy_ready = 1;
    struct timespec ts = { 0, 200 * 1000 * 1000 };
    nanosleep(&ts, NULL);
    pthread_mutex_unlock(&m_busy);
    return NULL;
}

/* ---------- T018-7: traspaso determinista ---------- */
static pthread_mutex_t m_after;
static volatile int tid_esperador = 0, after_acquired = 0;
static void *after_thread(void *a) {
    (void)a;
    tid_esperador = (int)syscall(SYS_gettid);
    __sync_synchronize();
    pthread_mutex_lock(&m_after);           /* main lo tiene: FUTEX_LOCK_PI bloquea */
    after_acquired = 1;
    pthread_mutex_unlock(&m_after);
    return NULL;
}

/* ---------- T018-4/5: FUTEX_WAKE_OP ---------- */
static int fa = 0, fb = 0;
static volatile int woken_a = 0, woken_b = 0, waiting = 0;

static void *wait_on(void *p) {
    int *w = (int *)p;
    __sync_fetch_and_add(&waiting, 1);
    for (;;) {
        long r = syscall(SYS_futex, w, FUTEX_WAIT_PRIVATE, 0, NULL, NULL, 0);
        if (r == 0) break;                 /* despertado de verdad */
        if (errno == EAGAIN) break;        /* el valor ya cambio (B) */
        /* EINTR u otro: reintentar */
    }
    if (w == &fa) __sync_fetch_and_add(&woken_a, 1); else __sync_fetch_and_add(&woken_b, 1);
    return NULL;
}

static void wait_enrolled(int n) {
    /* Los esperadores deben estar DENTRO del futex antes del WAKE_OP; se da
     * tiempo despues de verlos entrar en la funcion. */
    while (waiting < n) sched_yield();
    struct timespec ts = { 0, 300 * 1000 * 1000 };
    nanosleep(&ts, NULL);
}

/* ---------- T018-6: cond broadcast ---------- */
static pthread_mutex_t mc = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cv = PTHREAD_COND_INITIALIZER;
static int cond_ready = 0, cond_waiting = 0, cond_exited = 0;
static void *cond_thread(void *a) {
    (void)a;
    pthread_mutex_lock(&mc);
    cond_waiting++;
    while (!cond_ready) pthread_cond_wait(&cv, &mc);
    cond_exited++;
    pthread_mutex_unlock(&mc);
    return NULL;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    pthread_mutexattr_t at;
    pthread_mutexattr_init(&at);
    int rp = pthread_mutexattr_setprotocol(&at, PTHREAD_PRIO_INHERIT);
    pthread_mutexattr_settype(&at, PTHREAD_MUTEX_ERRORCHECK);
    pthread_mutex_init(&mpi, &at);
    pthread_mutex_init(&m_busy, &at);
    printf("T018-0: setprotocol(PRIO_INHERIT)=%d, nproc=%ld\n", rp, sysconf(_SC_NPROCESSORS_ONLN));

    /* 1 */
    pthread_t h[8];
    for (int i = 0; i < 8; i++) pthread_create(&h[i], NULL, pi_thread, NULL);
    for (int i = 0; i < 8; i++) pthread_join(h[i], NULL);
    OK(counter == 40000, 1, "8 hilos x 5000 con mutex PI: contador=%ld", counter);

    /* 2 */
    pthread_t hb;
    pthread_create(&hb, NULL, busy_thread, NULL);
    while (!busy_ready) sched_yield();
    int rt = pthread_mutex_trylock(&m_busy);
    OK(rt == EBUSY, 2, "trylock de un mutex PI ajeno = %d (EBUSY=%d)", rt, EBUSY);
    pthread_join(hb, NULL);

    /* 3 */
    pthread_mutex_lock(&mpi);
    int rd = pthread_mutex_lock(&mpi);
    OK(rd == EDEADLK, 3, "relock del propio mutex PI errorcheck = %d (EDEADLK=%d)", rd, EDEADLK);
    pthread_mutex_unlock(&mpi);

    /* 4 */
    pthread_t wa[4], wb[2];
    for (int i = 0; i < 4; i++) pthread_create(&wa[i], NULL, wait_on, &fa);
    for (int i = 0; i < 2; i++) pthread_create(&wb[i], NULL, wait_on, &fb);
    wait_enrolled(6);
    long r4 = syscall(SYS_futex, &fa, FUTEX_WAKE_OP_PRIVATE, INT_MAX, (void *)(long)INT_MAX, &fb,
                      FUTEX_OP(FUTEX_OP_ADD, 1, FUTEX_OP_CMP_EQ, 0));
    for (int i = 0; i < 4; i++) pthread_join(wa[i], NULL);
    for (int i = 0; i < 2; i++) pthread_join(wb[i], NULL);
    OK(r4 == 6 && fb == 1 && woken_a == 4 && woken_b == 2, 4,
       "WAKE_OP devuelve %ld (esperado 6), B=%d, despiertos A=%d B=%d", r4, fb, woken_a, woken_b);

    /* 5 */
    waiting = 0; woken_a = 0; woken_b = 0;
    for (int i = 0; i < 4; i++) pthread_create(&wa[i], NULL, wait_on, &fa);
    wait_enrolled(4);
    long r5 = syscall(SYS_futex, &fa, FUTEX_WAKE_OP_PRIVATE, INT_MAX, (void *)(long)INT_MAX, &fb,
                      FUTEX_OP(FUTEX_OP_ADD, 1, FUTEX_OP_CMP_EQ, 0));
    for (int i = 0; i < 4; i++) pthread_join(wa[i], NULL);
    OK(r5 == 4 && fb == 2 && woken_a == 4, 5, "WAKE_OP con CMP_EQ fallido devuelve %ld (esperado 4), B=%d", r5, fb);

    /* 6 */
    pthread_t hc[8];
    for (int i = 0; i < 8; i++) pthread_create(&hc[i], NULL, cond_thread, NULL);
    for (;;) { pthread_mutex_lock(&mc); int e = cond_waiting; pthread_mutex_unlock(&mc); if (e == 8) break; sched_yield(); }
    struct timespec ts = { 0, 100 * 1000 * 1000 }; nanosleep(&ts, NULL);
    pthread_mutex_lock(&mc); cond_ready = 1; pthread_cond_broadcast(&cv); pthread_mutex_unlock(&mc);
    for (int i = 0; i < 8; i++) pthread_join(hc[i], NULL);
    OK(cond_exited == 8, 6, "pthread_cond_broadcast despierta a los 8 (%d)", cond_exited);

    /* 7 */
    pthread_mutex_init(&m_after, &at);
    pthread_mutex_lock(&m_after);
    pthread_t ht;
    pthread_create(&ht, NULL, after_thread, NULL);
    int bit_seen = 0;
    for (int i = 0; i < 500 && !bit_seen; i++) {   /* hasta 5 s */
        if (__atomic_load_n(&m_after.__data.__lock, __ATOMIC_SEQ_CST) & FUTEX_WAITERS) bit_seen = 1;
        else { struct timespec t1 = { 0, 10 * 1000 * 1000 }; nanosleep(&t1, NULL); }
    }
    /* el bit se pone antes de encolarse en el nucleo: margen para que duerma */
    struct timespec t2 = { 0, 300 * 1000 * 1000 }; nanosleep(&t2, NULL);
    pthread_mutex_unlock(&m_after);
    int word = __atomic_load_n(&m_after.__data.__lock, __ATOMIC_SEQ_CST);
    pthread_join(ht, NULL);
    OK(bit_seen && (word & FUTEX_TID_MASK) == tid_esperador && after_acquired, 7,
       "traspaso en UNLOCK_PI: FUTEX_WAITERS=%d, palabra tras unlock=0x%x, tid esperador=%d",
       bit_seen, word, tid_esperador);

    if (failures == 0) printf("[T018-PASS] FUTEX_WAKE_OP y mutex PI (LOCK/UNLOCK/TRYLOCK_PI con traspaso) correctos\n");
    else printf("[T018-FAIL] %d comprobaciones fallidas\n", failures);
    return failures ? 1 : 0;
}
