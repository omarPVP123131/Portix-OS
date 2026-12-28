use core::arch::asm;

pub const SYS_EXIT:   u64 = 0;
/// [T-048] `exit_group` (ABI Linux x86-64: 231). `SYS_EXIT` termina SÓLO el hilo
/// llamador; éste termina todos los hilos del grupo. Un proceso que sale por
/// `SYS_EXIT` deja el resto del grupo vivo y su padre puede no recibir nunca el
/// cambio de estado que `waitpid` espera.
/// [T-207] Es el número de la ABI **Linux** y sólo vale por `syscall`: en la
/// tabla nativa (`int 0x80`) el 231 es `SYS_SHMAT`. `sys_exit_group` lo usaba
/// por `int 0x80`, la llamada volvía con error, caía en `hlt` y el proceso
/// moría con #GP (SIGSEGV) en vez de salir con su código.
/// [T-058, RFC-0005] Desde la personalidad por proceso un nativo sólo habla por
/// `int 0x80`: el núcleo da `exit_group` en la tabla nativa con el 354.
pub const SYS_EXIT_GROUP: u64 = 354;
/// [T-283, RFC-0005] Hilos y espera con rusage por `int 0x80` (las 56, 61 y 60 de Linux).
pub const SYS_CLONE: u64 = 355;
pub const SYS_WAIT4: u64 = 356;
pub const SYS_EXIT_THREAD: u64 = 357;
pub const SYS_WRITE:  u64 = 1;
pub const SYS_GETPID: u64 = 2;
pub const SYS_YIELD:  u64 = 3;
pub const SYS_SLEEP:  u64 = 4;
pub const SYS_READ:   u64 = 5;
pub const SYS_OPEN:   u64 = 6;
pub const SYS_CLOSE:  u64 = 7;
pub const SYS_BRK:    u64 = 8;
pub const SYS_MMAP:   u64 = 9;
pub const SYS_GETDIRENTS: u64 = 10;
pub const SYS_EXECVE: u64 = 11;
pub const SYS_DUP2:   u64 = 12;
pub const SYS_UPTIME: u64 = 13;
pub const SYS_SEND:   u64 = 14;
pub const SYS_RECV:   u64 = 15;
pub const SYS_REG_IRQ: u64 = 16;
pub const SYS_BLOCK_READ: u64 = 17;
pub const SYS_IOPORT: u64 = 18;
pub const SYS_IOREAD: u64 = 19;
pub const SYS_IOWRITE: u64 = 20;
pub const SYS_MMAP_DEVICE: u64 = 21;
pub const SYS_FORK:   u64 = 22;
pub const SYS_WAITPID: u64 = 23;
pub const SYS_LSEEK:  u64 = 24;
pub const SYS_STAT:   u64 = 25;
pub const SYS_FSTAT:  u64 = 26;
pub const SYS_KILL:   u64 = 27;
pub const SYS_GETCWD: u64 = 28;
pub const SYS_CHDIR:  u64 = 29;
pub const SYS_UNLINK: u64 = 30;
pub const SYS_PIPE:   u64 = 31;
pub const SYS_TIME:   u64 = 32;
pub const SYS_MKDIR:  u64 = 33;
pub const SYS_SOCKET: u64 = 34;
pub const SYS_BIND:   u64 = 35;
pub const SYS_SENDTO: u64 = 36;
pub const SYS_RECVFROM: u64 = 37;
pub const SYS_INIT_MODULE: u64 = 38;
pub const SYS_DELETE_MODULE: u64 = 39;
pub const SYS_QUERY_MODULE: u64 = 40;
pub const SYS_GET_MOUSE: u64 = 41;
pub const SYS_POLL_KEY:  u64 = 42;
pub const SYS_FB_INFO:   u64 = 353;
pub const SYS_GRANT_DEVICE: u64 = 358;
pub const SYS_REVOKE_DEVICE: u64 = 359;
pub const SYS_NET_DRIVER_UP: u64 = 360;
pub const SYS_NET_DRIVER_REPLACE: u64 = 361;
pub const SYS_GETUID:    u64 = 43;
pub const SYS_SETUID:    u64 = 44;
pub const SYS_GETGID:    u64 = 45;
pub const SYS_SETGID:    u64 = 46;
pub const SYS_MUNMAP:    u64 = 47;
pub const SYS_DUP:       u64 = 48;
pub const SYS_FCNTL:     u64 = 49;
pub const SYS_GETPPID:   u64 = 50;
pub const SYS_UNAME:     u64 = 51;
pub const SYS_FTRUNCATE: u64 = 52;
pub const SYS_TRUNCATE:  u64 = 53;
pub const SYS_GETEUID:   u64 = 54;
pub const SYS_GETEGID:   u64 = 55;
pub const SYS_RMDIR:     u64 = 56;
pub const SYS_ACCESS:    u64 = 57;
pub const SYS_RENAME:    u64 = 58;
pub const SYS_SETEUID:   u64 = 59;
pub const SYS_SETEGID:   u64 = 60;
pub const SYS_PIPE2:     u64 = 61;
pub const SYS_NANOSLEEP: u64 = 62;
pub const SYS_GETPGRP:   u64 = 63;
pub const SYS_SETPGID:   u64 = 64;
pub const SYS_GETPGID:   u64 = 65;
pub const SYS_SETSID:    u64 = 66;
pub const SYS_GETSID:    u64 = 67;
pub const SYS_UMASK:     u64 = 68;
pub const SYS_POLL:      u64 = 69;
pub const SYS_CLOCK_GETTIME: u64 = 70;
pub const SYS_CLOCK_GETRES:  u64 = 71;
pub const SYS_STATVFS:   u64 = 72;
pub const SYS_SIGACTION: u64 = 73;
pub const SYS_RT_SIGRETURN: u64 = 352; // [Señales] restauración de contexto
pub const SYS_SIGPROCMASK: u64 = 74;
pub const SYS_SIGPENDING: u64 = 75;
pub const SYS_GETRLIMIT: u64 = 76;
pub const SYS_SETRLIMIT: u64 = 77;
pub const SYS_GETPRIORITY: u64 = 78;
pub const SYS_SETPRIORITY: u64 = 79;
pub const SYS_READLINK:  u64 = 80;
pub const SYS_SYMLINK:   u64 = 81;
pub const SYS_LSTAT:     u64 = 82;
pub const SYS_TIMES:     u64 = 83;
pub const SYS_GETGROUPS: u64 = 84;
pub const SYS_SETGROUPS: u64 = 85;
pub const SYS_FSYNC:     u64 = 86;
pub const SYS_FDATASYNC:   u64 = 87;
pub const SYS_CHMOD:       u64 = 88;
pub const SYS_FCHMOD:      u64 = 89;
pub const SYS_CHOWN:       u64 = 90;
pub const SYS_FCHOWN:      u64 = 91;
pub const SYS_PAUSE:       u64 = 92;
pub const SYS_ALARM:       u64 = 93;
pub const SYS_SCHED_YIELD: u64 = 94;
pub const SYS_GETRESUID:   u64 = 95;
pub const SYS_SETRESUID:   u64 = 96;
pub const SYS_GETRESGID:   u64 = 97;
pub const SYS_SETRESGID:   u64 = 98;
pub const SYS_LINK:        u64 = 99;
pub const SYS_READV:       u64 = 100;
pub const SYS_WRITEV:      u64 = 101;
pub const SYS_PREAD64:     u64 = 102;
pub const SYS_PWRITE64:    u64 = 103;
pub const SYS_MPROTECT:    u64 = 104;
pub const SYS_SOCKETPAIR:  u64 = 105;
pub const SYS_GETTID:                 u64 = 106;
pub const SYS_SCHED_GETPARAM:         u64 = 107;
pub const SYS_SCHED_SETPARAM:         u64 = 108;
pub const SYS_SCHED_GETSCHEDULER:     u64 = 109;
pub const SYS_SCHED_SETSCHEDULER:     u64 = 110;
pub const SYS_PRCTL:                  u64 = 111;
pub const SYS_SYNC:                   u64 = 112;
pub const SYS_FSTATVFS:               u64 = 113;
pub const SYS_EVENTFD2:               u64 = 114;
pub const SYS_DUP3:                   u64 = 115;
pub const SYS_TGKILL:                 u64 = 116;
pub const SYS_SCHED_GET_PRIORITY_MAX: u64 = 117;
pub const SYS_SCHED_GET_PRIORITY_MIN: u64 = 118;
pub const SYS_FUTEX:                    u64 = 119;
pub const SYS_EPOLL_CREATE1:            u64 = 120;
pub const SYS_EPOLL_CTL:                u64 = 121;
pub const SYS_EPOLL_WAIT:               u64 = 122;
pub const SYS_SYSINFO:                  u64 = 123;
pub const SYS_GETRANDOM:                u64 = 124;
pub const SYS_OPENAT:                   u64 = 125;
pub const SYS_MKDIRAT:                  u64 = 126;
pub const SYS_UNLINKAT:                 u64 = 127;
pub const SYS_READLINKAT:               u64 = 128;
pub const SYS_FSTATAT:                  u64 = 129;
pub const SYS_IOCTL:                    u64 = 130;
pub const SYS_MEMFD_CREATE:             u64 = 131;
pub const SYS_SETSOCKOPT:               u64 = 132;
pub const SYS_GETSOCKOPT:               u64 = 133;
pub const SYS_SETHOSTNAME:              u64 = 134;
pub const SYS_GETHOSTNAME:              u64 = 135;
pub const SYS_GETTIMEOFDAY:             u64 = 136;
pub const SYS_GETITIMER:                u64 = 137;
pub const SYS_SETITIMER:                u64 = 138;
pub const SYS_MKNOD:                    u64 = 139;
pub const SYS_FCHDIR:                   u64 = 140;
pub const SYS_SYMLINKAT:                u64 = 141;
pub const SYS_LINKAT:                   u64 = 142;
pub const SYS_RENAMEAT:                 u64 = 143;
pub const SYS_FCHMODAT:                 u64 = 144;
pub const SYS_FCHOWNAT:                 u64 = 145;
pub const SYS_FACCESSAT:                u64 = 146;
pub const SYS_UTIMENSAT:                u64 = 147;
pub const SYS_GETRUSAGE:                u64 = 148;
pub const SYS_PRLIMIT64:                u64 = 149;
pub const SYS_CLOCK_NANOSLEEP:          u64 = 150;
pub const SYS_TIMERFD_CREATE:           u64 = 151;
pub const SYS_TIMERFD_SETTIME:          u64 = 152;
pub const SYS_TIMERFD_GETTIME:          u64 = 153;
pub const SYS_SIGNALFD4:                u64 = 154;
pub const SYS_POSIX_OPENPT:             u64 = 155;
pub const SYS_PTSNAME_R:                u64 = 156;
pub const SYS_FADVISE64:                u64 = 157;
pub const SYS_FALLOCATE:                u64 = 158;
pub const SYS_MEMBARRIER:               u64 = 159;
pub const SYS_COPY_FILE_RANGE:          u64 = 160;
pub const SYS_SPLICE:                   u64 = 161;
pub const SYS_TEE:                      u64 = 162;
pub const SYS_SYNCFS:                   u64 = 163;
pub const SYS_STATX:                    u64 = 164;
pub const SYS_CLOSE_RANGE:              u64 = 165;
pub const SYS_PIDFD_OPEN:               u64 = 166;
pub const SYS_PIDFD_SEND_SIGNAL:        u64 = 167;
pub const SYS_GETCPU:                   u64 = 168;
pub const SYS_MREMAP:                   u64 = 169;
pub const SYS_PPOLL:                    u64 = 170;
pub const SYS_FSTATFS:                  u64 = 171;
pub const SYS_READAHEAD:                u64 = 172;
pub const SYS_EPOLL_PWAIT:              u64 = 173;
pub const SYS_PREADV:                   u64 = 174;
pub const SYS_PWRITEV:                  u64 = 175;
pub const SYS_FACCESSAT2:               u64 = 176;
pub const SYS_MSYNC:                    u64 = 177;
pub const SYS_MINCORE:                  u64 = 178;
pub const SYS_MADVISE:                  u64 = 179;
pub const SYS_MLOCK:                    u64 = 180;
pub const SYS_MUNLOCK:                  u64 = 181;
pub const SYS_MLOCKALL:                 u64 = 182;
pub const SYS_MUNLOCKALL:               u64 = 183;
pub const SYS_RENAMEAT2:                u64 = 184;
pub const SYS_MEMFD_SECRET:             u64 = 185;
pub const SYS_EPOLL_PWAIT2:             u64 = 186;
pub const SYS_PROCESS_MADVISE:          u64 = 187;
pub const SYS_SCHED_YIELD_POSIX:        u64 = 188;
pub const SYS_SETTIMEOFDAY:             u64 = 189;
pub const SYS_SYNC_FILE_RANGE:          u64 = 190;
pub const SYS_VMSPLICE:                 u64 = 191;
pub const SYS_KCMP:                     u64 = 192;
pub const SYS_PERSONALITY:              u64 = 193;
pub const SYS_SETNS:                    u64 = 194;
pub const SYS_UNSHARE:                  u64 = 195;
pub const SYS_PIVOT_ROOT:               u64 = 196;
pub const SYS_LOOKUP_DCOOKIE:           u64 = 197;
pub const SYS_GETRANDOM2:               u64 = 198;
pub const SYS_SCHED_SETAFFINITY:        u64 = 199;
pub const SYS_SCHED_GETAFFINITY:        u64 = 200;
pub const SYS_CLOCK_SETTIME:            u64 = 201;
pub const SYS_GETDENTS64:               u64 = 202;
pub const SYS_PIDFD_GETFD:              u64 = 203;
pub const SYS_OPENAT2:                  u64 = 204;
pub const SYS_PROCESS_MRELEASE:         u64 = 205;
pub const SYS_SET_MEMPOLICY:            u64 = 206;
pub const SYS_GET_MEMPOLICY:            u64 = 207;
pub const SYS_IO_PGETEVENTS:            u64 = 208;
pub const SYS_FSMOUNT:                  u64 = 209;
pub const SYS_MOVE_MOUNT:               u64 = 210;
pub const SYS_CAPGET:                   u64 = 211;
pub const SYS_CAPSET:                   u64 = 212;
pub const SYS_SCHED_GETATTR:            u64 = 213;
pub const SYS_SCHED_SETATTR:            u64 = 214;
pub const SYS_FSOPEN:                   u64 = 215;
pub const SYS_FSPICK:                   u64 = 216;
pub const SYS_FSCONFIG:                 u64 = 217;
pub const SYS_QUOTACTL:                 u64 = 218;
pub const SYS_LANDLOCK_CREATE_RULESET:  u64 = 219;
pub const SYS_LANDLOCK_ADD_RULE:        u64 = 220;
pub const SYS_LANDLOCK_RESTRICT_SELF:   u64 = 221;
pub const SYS_SECCOMP:                  u64 = 222;
pub const SYS_STATMOUNT:                u64 = 223;
pub const SYS_LISTMOUNT:                u64 = 224;
pub const SYS_SHUTDOWN:                 u64 = 225;
pub const SYS_GETSOCKNAME:              u64 = 226;
pub const SYS_GETPEERNAME:              u64 = 227;
pub const SYS_SENDMSG:                  u64 = 228;
pub const SYS_RECVMSG:                  u64 = 229;
pub const SYS_SHMGET:                   u64 = 230;
pub const SYS_SHMAT:                    u64 = 231;
pub const SYS_SHMDT:                    u64 = 232;
pub const SYS_SHMCTL:                   u64 = 233;
pub const SYS_SEMGET:                   u64 = 234;
pub const SYS_SEMOP:                    u64 = 235;
pub const SYS_SEMCTL:                   u64 = 236;
pub const SYS_MSGGET:                   u64 = 237;
pub const SYS_MSGSND:                   u64 = 238;
pub const SYS_MSGRCV:                   u64 = 239;
pub const SYS_MSGCTL:                   u64 = 240;
pub const SYS_TIMER_CREATE:             u64 = 241;
pub const SYS_TIMER_SETTIME:            u64 = 242;
pub const SYS_TIMER_GETTIME:            u64 = 243;
pub const SYS_TIMER_GETOVERRUN:         u64 = 244;
pub const SYS_TIMER_DELETE:             u64 = 245;
pub const SYS_FUTEX_WAITV:              u64 = 246;
pub const SYS_MLOCK2:                   u64 = 247;
pub const SYS_IOPRIO_GET:               u64 = 248;
pub const SYS_IOPRIO_SET:               u64 = 249;
pub const SYS_SCHED_RR_GET_INTERVAL:    u64 = 250;
pub const SYS_GET_ROBUST_LIST:          u64 = 251;
pub const SYS_SET_ROBUST_LIST:          u64 = 252;
pub const SYS_RESTART_SYSCALL:          u64 = 253;
pub const SYS_KEXEC_LOAD:               u64 = 254;
pub const SYS_KEXEC_FILE_LOAD:          u64 = 255;
pub const SYS_PKEY_MPROTECT:            u64 = 256;
pub const SYS_PKEY_ALLOC:               u64 = 257;
pub const SYS_PKEY_FREE:                u64 = 258;
pub const SYS_RSEQ:                     u64 = 259;
pub const SYS_IO_URING_SETUP:           u64 = 260;
pub const SYS_IO_URING_ENTER:           u64 = 261;
pub const SYS_IO_URING_REGISTER:        u64 = 262;
pub const SYS_PREADV2:                  u64 = 263;
pub const SYS_PWRITEV2:                 u64 = 264;
pub const SYS_SETDOMAINNAME:            u64 = 265;
pub const SYS_SWAPON:                   u64 = 266;
pub const SYS_SWAPOFF:                  u64 = 267;
pub const SYS_IOPERM:                   u64 = 268;
pub const SYS_IOPL:                     u64 = 269;
pub const SYS_USERFAULTFD:              u64 = 270;
pub const SYS_MQ_OPEN:                  u64 = 271;
pub const SYS_MQ_UNLINK:                u64 = 272;
pub const SYS_MQ_TIMEDSEND:             u64 = 273;
pub const SYS_MQ_TIMEDRECEIVE:          u64 = 274;
pub const SYS_MQ_NOTIFY:                u64 = 275;
pub const SYS_MQ_GETSETATTR:            u64 = 276;
pub const SYS_SET_THREAD_AREA:          u64 = 277;
pub const SYS_GET_THREAD_AREA:          u64 = 278;
pub const SYS_SET_TID_ADDRESS:          u64 = 279;
pub const SYS_FANOTIFY_INIT:            u64 = 280;
pub const SYS_FANOTIFY_MARK:            u64 = 281;
pub const SYS_NAME_TO_HANDLE_AT:        u64 = 282;
pub const SYS_OPEN_BY_HANDLE_AT:        u64 = 283;
pub const SYS_FINIT_MODULE:             u64 = 284;
pub const SYS_REMAP_FILE_PAGES:         u64 = 285;
pub const SYS_SENDFILE:                 u64 = 286;
pub const SYS_CONNECT:                  u64 = 287;
pub const SYS_LISTEN:                   u64 = 288;
pub const SYS_ACCEPT:                   u64 = 289;
pub const SYS_ACCEPT4:                  u64 = 290;
pub const SYS_INOTIFY_INIT:             u64 = 291;
pub const SYS_INOTIFY_INIT1:            u64 = 292;
pub const SYS_INOTIFY_ADD_WATCH:        u64 = 293;
pub const SYS_INOTIFY_RM_WATCH:         u64 = 294;
pub const SYS_SETXATTR:                 u64 = 295;
pub const SYS_GETXATTR:                 u64 = 296;
pub const SYS_LISTXATTR:                u64 = 297;
pub const SYS_REMOVEXATTR:              u64 = 298;
pub const SYS_FSETXATTR:                u64 = 299;
pub const SYS_FGETXATTR:                u64 = 300;
pub const SYS_LSETXATTR:                u64 = 301;
pub const SYS_LGETXATTR:                u64 = 302;
pub const SYS_LLISTXATTR:               u64 = 303;
pub const SYS_LREMOVEXATTR:             u64 = 304;
pub const SYS_FLISTXATTR:               u64 = 305;
pub const SYS_FREMOVEXATTR:             u64 = 306;
pub const SYS_MKNODAT:                  u64 = 307;
pub const SYS_FUTIMESAT:                u64 = 308;
pub const SYS_SELECT:                   u64 = 309;
pub const SYS_PSELECT6:                 u64 = 310;
pub const SYS_ADJTIMEX:                 u64 = 311;
pub const SYS_CLOCK_ADJTIME:            u64 = 312;
pub const SYS_MIGRATE_PAGES:            u64 = 313;
pub const SYS_MOVE_PAGES:               u64 = 314;
pub const SYS_QUOTACTL_FD:              u64 = 315;
pub const SYS_EXECVEAT:                 u64 = 316;
pub const SYS_PERF_EVENT_OPEN:          u64 = 317;
pub const SYS_BPF:                      u64 = 318;
pub const SYS_MOUNT_SETATTR:            u64 = 319;
pub const SYS_SET_MEMPOLICY_HOME_NODE:  u64 = 320;
pub const SYS_CACHESTAT:                u64 = 321;
pub const SYS_SIGALTSTACK:              u64 = 322;
pub const SYS_RT_SIGSUSPEND:            u64 = 323;
pub const SYS_RT_SIGPENDING:            u64 = 324;
pub const SYS_RT_SIGQUEUEINFO:          u64 = 325;
pub const SYS_RT_SIGTIMEDWAIT:          u64 = 326;
pub const SYS_ARCH_PRCTL:               u64 = 327;
pub const SYS_FLOCK:                    u64 = 328;
pub const SYS_LCHOWN:                   u64 = 329;
pub const SYS_UTIMES:                   u64 = 330;
pub const SYS_CHROOT:                   u64 = 331;
pub const SYS_GETDOMAINNAME:            u64 = 332;
pub const SYS_EVENTFD:                  u64 = 333;
pub const SYS_RT_TGSIGQUEUEINFO:        u64 = 334;
pub const SYS_RECVMMSG:                 u64 = 335;
pub const SYS_SENDMMSG:                 u64 = 336;
pub const SYS_PROCESS_VM_READV:         u64 = 337;
pub const SYS_PROCESS_VM_WRITEV:        u64 = 338;
pub const SYS_SEMTIMEDOP:               u64 = 339;
pub const SYS_ACCT:                     u64 = 340;
pub const SYS_USTAT:                    u64 = 341;
pub const SYS_SYSLOG:                   u64 = 342;
pub const SYS_VHANGUP:                  u64 = 343;
pub const SYS_MODIFY_LDT:               u64 = 344;
pub const SYS_SETFSUID:                 u64 = 345;
pub const SYS_SETFSGID:                 u64 = 346;
pub const SYS_PTRACE:                   u64 = 347;
pub const SYS_MOUNT:                    u64 = 348;
pub const SYS_UMOUNT2:                  u64 = 349;
pub const SYS_SYMLINK_FULL:             u64 = 350;
pub const SYS_READLINK_FULL:            u64 = 351;
#[macro_export]
macro_rules! syscall {
    ($nr:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr, $a2:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            in("rsi") $a2 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            in("rsi") $a2 as u64,
            in("rdx") $a3 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            in("rsi") $a2 as u64,
            in("rdx") $a3 as u64,
            in("r10") $a4 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            in("rsi") $a2 as u64,
            in("rdx") $a3 as u64,
            in("r10") $a4 as u64,
            in("r8") $a5 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
    ($nr:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        core::arch::asm!(
            "int $0x80",
            inout("rax") $nr as u64 => r,
            in("rdi") $a1 as u64,
            in("rsi") $a2 as u64,
            in("rdx") $a3 as u64,
            in("r10") $a4 as u64,
            in("r8") $a5 as u64,
            in("r9") $a6 as u64,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack)
        );
        r
    }};
}

// Submódulos separados de este fichero (T-267); se reexportan enteros.
mod types;
mod core_calls;
mod posix_calls;
mod linux_calls;
mod thread_calls;
pub use types::*;
pub use core_calls::*;
pub use posix_calls::*;
pub use linux_calls::*;
pub use thread_calls::*;
