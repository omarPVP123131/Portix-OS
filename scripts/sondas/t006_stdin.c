/* T-006: comprueba readiness y el primer byte realmente entregado en stdin. */
typedef unsigned long u64;
static long sc3(long n,long a,long b,long c){long r;__asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c):"rcx","r11","memory");return r;}
static long sc5(long n,long a,long b,long c,long d,long e){register long r10 __asm__("r10")=d;register long r8 __asm__("r8")=e;long r;__asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8):"rcx","r11","memory");return r;}
static void msg(const char *s){u64 n=0;while(s[n])n++;sc3(1,1,(long)s,n);}
__attribute__((noreturn)) void _start(void){
    u64 set=1; long tv[2]={0,0}; char c=0;
    long r=sc5(23,1,(long)&set,0,0,(long)tv);
    if(r==0 && set==0) {msg("[T006-STDIN] vacio\n");sc3(60,0,0,0);}
    if(r!=1 || set!=1) {msg("[T006-STDIN] select-error\n");sc3(60,2,0,0);}
    if(sc3(0,0,(long)&c,1)!=1) {msg("[T006-STDIN] read-error\n");sc3(60,3,0,0);}
    if(c=='\n') msg("[T006-STDIN] byte=LF\n");
    else if(c=='\r') msg("[T006-STDIN] byte=CR\n");
    else {msg("[T006-STDIN] byte=otro\n");}
    sc3(60,1,0,0); for(;;){}
}
