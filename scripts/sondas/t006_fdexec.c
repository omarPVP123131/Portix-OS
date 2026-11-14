/* Destino de exec real para verificar FD_CLOEXEC y la apertura superviviente. */
static long sc3(long n,long a,long b,long c) {
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { unsigned long n=0;while(s[n])n++;sc3(1,2,(long)s,n); }
__attribute__((noreturn)) void _start(void) {
    int ok=sc3(72,10,1,0)==-9 && sc3(72,11,1,0)==0 && (sc3(72,11,3,0)&0x800)!=0;
    if(ok) msg("[T006-FLIP-EXEC-PASS] cloexec=1 inherited=1 nonblock=1\n");
    else msg("[T006-FLIP-EXEC-FAIL] cloexec o fd heredado\n");
    sc3(60,ok?0:93,0,0);for(;;){}
}
