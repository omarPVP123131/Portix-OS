/* Reproducción del patrón de libuv: adquirir rwlock de escritura, fork,
 * soltarla en el padre y volver a adquirirla. Verifica el TID de la TCB
 * de glibc (x86_64, fs:0x2d0) contra gettid real; muestra los campos de
 * diagnóstico del rwlock y nunca hace una segunda adquisición bloqueante.
 * Se compila dinámico para ejecutar la misma glibc que CMake en el invitado.
 */
#define _GNU_SOURCE
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

static int tid_tcb(void) {
    int v;
    __asm__ volatile("movl %%fs:0x2d0,%0" : "=r"(v));
    return v;
}

static void estado(const char *fase, pthread_rwlock_t *l) {
    char b[256];
    int n=snprintf(b,sizeof b,
        "[T-RWL] %s gettid=%ld tcb=%d readers=%u wrphase=%u writers_futex=%u owner=%d\n",
        fase,syscall(SYS_gettid),tid_tcb(),l->__data.__readers,
        l->__data.__wrphase_futex,l->__data.__writers_futex,l->__data.__cur_writer);
    if(n>0 && write(1,b,(size_t)n<sizeof b?(size_t)n:sizeof b-1)<0) { /* stdout cerrado: no hay a quién avisar */ }
}

static void decir(const char *s) { if(write(1,s,strlen(s))<0) { /* stdout cerrado: no hay a quién avisar */ } }

int main(void) {
    pthread_rwlock_t l=PTHREAD_RWLOCK_INITIALIZER;
    int mal=0;
    long tid=syscall(SYS_gettid);
    int rc=pthread_rwlock_wrlock(&l);
    estado("antes fork",&l);
    if(rc || tid_tcb()!=tid || l.__data.__cur_writer!=tid) mal=1;
    pid_t hijo=fork();
    if(hijo<0) { decir("[T-RWL] fork FAIL\n"); return 1; }
    if(hijo==0) {
        estado("hijo",&l);
        _exit(tid_tcb()==syscall(SYS_gettid) ? 0 : 3);
    }
    int st=-1;
    if(waitpid(hijo,&st,0)!=hijo || !WIFEXITED(st) || WEXITSTATUS(st)!=0) mal=1;
    estado("padre tras fork",&l);
    if(tid_tcb()!=tid || syscall(SYS_gettid)!=tid || l.__data.__cur_writer!=tid) mal=1;
    rc=pthread_rwlock_unlock(&l);
    estado("padre tras unlock",&l);
    if(rc || l.__data.__cur_writer!=0) mal=1;
    rc=pthread_rwlock_trywrlock(&l);
    if(rc) mal=1;
    else if(pthread_rwlock_unlock(&l)) mal=1;
    if(mal) { decir("[T-RWL] FAIL\n"); return 1; }
    decir("[T-RWL] PASS\n");
    return 0;
}
