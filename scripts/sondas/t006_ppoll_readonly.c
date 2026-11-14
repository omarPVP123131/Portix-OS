/* Linux raw ppoll: timespec legible pero no escribible (sticky timeout).
 * Comprobar resultado, entrega de señal, máscara y bytes; no asumir que una
 * copia fallida del tiempo restante convierte la syscall en EFAULT. */
typedef unsigned long u64;
struct ts { long sec,nsec; };struct action {u64 handler,flags,restorer,mask;};
#define USR1 (1UL<<9)
#define USR2 (1UL<<11)
#define TERM (1UL<<14)
#define HI (1UL<<63)
static long sc(long n,long a,long b,long c,long d,long e,long f){register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;long r;__asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");return r;}
static void msg(const char *s){u64 n=0;while(s[n])n++;sc(1,1,(long)s,n,0,0,0);}
static int same(const char *a,const char *b){while(*a && *a==*b){a++;b++;}return *a==*b;}
__attribute__((noreturn))static void done(int c){sc(60,c,0,0,0,0,0);for(;;){}}
__attribute__((naked,noinline,used))static void restorer(void){__asm__ volatile("mov $15,%rax; syscall; ud2");}
static volatile int seen;static volatile u64 inside;
static void handler(int s){u64 m=0;sc(14,2,0,(long)&m,8,0,0);inside=m;seen=s;}
#define CHECK(c,n,m) do{if(!(c)){msg(m "\n");return n;}}while(0)
static struct ts *readonly(void){long p=sc(9,0,4096,3,0x22,-1,0);if(p<0)return 0;struct ts *t=(struct ts*)p;t->sec=0;t->nsec=80000000;if(sc(10,p,4096,1,0,0,0)!=0)return 0;return t;}
static long now(void){struct ts t={0,0};return sc(228,1,(long)&t,0,0,0,0)?-1:t.sec*1000000000L+t.nsec;}
static int timeout_case(void){struct ts *t=readonly();CHECK(t,85,"[T006-PPOLL-RO-TIME-FAIL] mmap/mprotect");long a=now(),r=sc(271,0,0,(long)t,0,8,0),b=now();
    if(r==-14){msg("[T006-PPOLL-RO-TIME-OLD] copia fallida reemplazo retorno\n");return 85;}
    CHECK(r==0 && t->sec==0 && t->nsec==80000000 && a>=0 && b-a>=30000000 && b-a<3000000000L,85,"[T006-PPOLL-RO-TIME-FAIL] resultado/espera/bytes");
    sc(11,(long)t,4096,0,0,0,0);msg("[T006-PPOLL-RO-TIME-PASS] timeout=1 solo_lectura=1 bytes=1\n");return 0;}
static int eintr_case(void){u64 old=0,initial=USR1|TERM|HI,temp=USR2|HI,after=0;struct action act={(u64)handler,0x04000000UL,(u64)restorer,0};
    struct ts *t=readonly();CHECK(t && sc(13,10,(long)&act,0,8,0,0)==0 && sc(14,2,(long)&initial,(long)&old,8,0,0)==0 &&
      sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,86,"[T006-PPOLL-RO-EINTR-FAIL] setup");
    seen=0;inside=0;long r=sc(271,0,0,(long)t,(long)&temp,8,0);
    if(r==-14 && seen==0){msg("[T006-PPOLL-RO-EINTR-OLD] copia fallida impidio EINTR y handler\n");return 86;}
    CHECK(r==-4 && seen==10 && (inside&(USR1|USR2|HI))==(USR1|USR2|HI) && !(inside&TERM) &&
      t->sec==0 && t->nsec==80000000 && sc(14,2,0,(long)&after,8,0,0)==0 && after==initial &&
      sc(14,2,(long)&old,0,8,0,0)==0,86,"[T006-PPOLL-RO-EINTR-FAIL] handler/mascara/bytes");
    sc(11,(long)t,4096,0,0,0,0);msg("[T006-PPOLL-RO-EINTR-PASS] eintr=1 handler=1 solo_lectura=1 restore=1\n");return 0;}
__attribute__((noreturn,used))void c_start(u64 *sp){const char *a=sp[0]>1?(const char*)sp[2]:"all";int r;
    if(same(a,"time"))r=timeout_case();else if(same(a,"eintr"))r=eintr_case();
    else if(same(a,"all")){if(!(r=timeout_case()) && !(r=eintr_case()))msg("[T006-PPOLL-RO-PASS] time=1 eintr=1\n");}
    else{msg("[T006-PPOLL-RO-FAIL] argumento\n");r=64;}done(r);}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
