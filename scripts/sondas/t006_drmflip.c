/* T-006: presentación y eventos DRM sobre VBE, mediante syscalls Linux directas.
 * Las capturas de los dos BO las comprueba aparte el anfitrión por QMP.
 * No exige sincronización vertical real: comprueba la finalización de la copia. */
typedef unsigned int u32;
typedef unsigned long long u64;
typedef unsigned long usize;

struct drm_modeinfo {
    u32 clock;
    unsigned short hdisplay, hsync_start, hsync_end, htotal, hskew;
    unsigned short vdisplay, vsync_start, vsync_end, vtotal, vscan;
    u32 vrefresh, flags, type;
    char name[32];
};
struct drm_connector {
    u64 encoders_ptr, modes_ptr, props_ptr, prop_values_ptr;
    u32 count_modes, count_props, count_encoders;
    u32 encoder_id, connector_id, connector_type, connector_type_id;
    u32 connection, mm_width, mm_height, subpixel, pad;
};
struct drm_crtc {
    u64 connectors_ptr;
    u32 count_connectors, crtc_id, fb_id, x, y, gamma_size, mode_valid;
    struct drm_modeinfo mode;
};
struct drm_fb { u32 fb_id, width, height, pitch, bpp, depth, handle; };
struct drm_create_dumb { u32 height, width, bpp, flags, handle, pitch; u64 size; };
struct drm_map_dumb { u32 handle, pad; u64 offset; };
struct drm_destroy_dumb { u32 handle; };
struct drm_page_flip { u32 crtc_id, fb_id, flags, reserved; u64 user_data; };
struct drm_event_vblank {
    u32 type, length;
    u64 user_data;
    u32 tv_sec, tv_usec, sequence, crtc_id;
};
struct pollfd { int fd; short events, revents; };
struct timepair { long sec, subsec; };
struct buffer { struct drm_create_dumb bo; struct drm_fb fb; long map; };

_Static_assert(sizeof(struct drm_page_flip) == 24, "page flip ABI");
_Static_assert(sizeof(struct drm_event_vblank) == 32, "event ABI");
_Static_assert(sizeof(struct pollfd) == 8, "pollfd ABI");
#define DRM_GETCONNECTOR 0xc05064a7UL
#define DRM_GETCRTC      0xc06864a1UL
#define DRM_SETCRTC      0xc06864a2UL
#define DRM_ADDFB        0xc01c64aeUL
#define DRM_RMFB         0xc00464afUL
#define DRM_PAGE_FLIP    0xc01864b0UL
#define DRM_CREATE_DUMB  0xc02064b2UL
#define DRM_MAP_DUMB     0xc01064b3UL
#define DRM_DESTROY_DUMB 0xc00464b4UL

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
static long sc3(long n, long a1, long a2, long a3) { return sc6(n, a1, a2, a3, 0, 0, 0); }
static int failed(long r) { return (usize)r >= (usize)-4095; }
static void zero(void *p, usize n) { volatile unsigned char *q = p; while (n--) *q++ = 0; }
static void msg(const char *s) { usize n = 0; while (s[n]) n++; sc3(1, 2, (long)s, n); }
static int error(int code, const char *s) { msg(s); return code; }
static long xioctl(int fd, unsigned long req, void *arg) { return sc3(16, fd, req, (long)arg); }

static int make_buffer(int fd, struct buffer *b, u32 w, u32 h, int second) {
    zero(b, sizeof(*b));
    b->bo.width = w; b->bo.height = h; b->bo.bpp = 32;
    if (failed(xioctl(fd, DRM_CREATE_DUMB, &b->bo))) return 0;
    struct drm_map_dumb m; zero(&m, sizeof(m)); m.handle = b->bo.handle;
    if (failed(xioctl(fd, DRM_MAP_DUMB, &m))) return 0;
    b->map = sc6(9, 0, b->bo.size, 3, 1, fd, m.offset);
    if (failed(b->map)) return 0;
    volatile u32 *pixels = (volatile u32 *)b->map;
    for (u32 y = 0; y < h; y++) for (u32 x = 0; x < w; x++) {
        u32 color;
        if (!second)
            color = y < h/2 ? (x < w/2 ? 0xff0000U : 0x00ff00U)
                            : (x < w/2 ? 0x0000ffU : 0xffffffU);
        else
            color = y < h/2 ? (x < w/2 ? 0xffff00U : 0x00ffffU)
                            : (x < w/2 ? 0xff00ffU : 0x000000U);
        pixels[(u64)y * b->bo.pitch / 4 + x] = color;
    }
    b->fb.width = w; b->fb.height = h; b->fb.pitch = b->bo.pitch;
    b->fb.bpp = 32; b->fb.depth = 24; b->fb.handle = b->bo.handle;
    return !failed(xioctl(fd, DRM_ADDFB, &b->fb)) && b->fb.fb_id != 0;
}

static long poll_one(int fd) {
    struct pollfd p = {fd, 1, 0};
    long r = sc3(7, (long)&p, 1, 0);
    return r == 1 && p.revents == 1 ? 1 : r == 0 && p.revents == 0 ? 0 : -1;
}

__attribute__((noreturn)) void _start(void) {
    int rc = 0;
    int fd = (int)sc3(2, (long)"/dev/dri/card0", 0x802, 0); /* O_RDWR|O_NONBLOCK */
    int peer = (int)sc3(2, (long)"/dev/dri/card0", 0x802, 0);
    int dupfd = (int)sc3(32, fd, 0, 0);
    if (fd < 0 || peer < 0 || dupfd < 0 || fd == peer || fd == dupfd) {
        rc = error(1, "[T006-FLIP-FAIL] open/dup\n"); goto out;
    }
    struct drm_connector conn; zero(&conn, sizeof(conn)); conn.connector_id = 1;
    if (failed(xioctl(fd, DRM_GETCONNECTOR, &conn)) || conn.count_modes != 1) {
        rc = error(2, "[T006-FLIP-FAIL] connector count\n"); goto out;
    }
    struct drm_modeinfo mode; zero(&mode, sizeof(mode)); conn.modes_ptr = (u64)&mode;
    u32 encoder_id = 0; conn.encoders_ptr = (u64)&encoder_id;
    if (failed(xioctl(fd, DRM_GETCONNECTOR, &conn)) || !mode.hdisplay || !mode.vdisplay || encoder_id != 1) {
        rc = error(3, "[T006-FLIP-FAIL] connector mode\n"); goto out;
    }
    struct buffer a, b;
    if (!make_buffer(fd, &a, mode.hdisplay, mode.vdisplay, 0) ||
        !make_buffer(fd, &b, mode.hdisplay, mode.vdisplay, 1)) {
        rc = error(4, "[T006-FLIP-FAIL] buffers\n"); goto out;
    }
    u32 connector_id = 1;
    struct drm_crtc set; zero(&set, sizeof(set));
    set.connectors_ptr = (u64)&connector_id; set.count_connectors = 1;
    set.crtc_id = 1; set.fb_id = a.fb.fb_id; set.mode_valid = 1; set.mode = mode;
    if (failed(xioctl(fd, DRM_SETCRTC, &set))) {
        rc = error(5, "[T006-FLIP-FAIL] SETCRTC\n"); goto out;
    }
    struct drm_page_flip flip = {1, b.fb.fb_id, 2, 0, 0};
    if (xioctl(fd, DRM_PAGE_FLIP, &flip) != -22) {
        rc = error(6, "[T006-FLIP-FAIL] flag async no admitido\n"); goto out;
    }
    flip.flags = 1; flip.reserved = 1;
    if (xioctl(fd, DRM_PAGE_FLIP, &flip) != -22) {
        rc = error(7, "[T006-FLIP-FAIL] reserved\n"); goto out;
    }
    flip.reserved = 0; flip.crtc_id = 2;
    if (xioctl(fd, DRM_PAGE_FLIP, &flip) != -22) {
        rc = error(8, "[T006-FLIP-FAIL] CRTC invalido\n"); goto out;
    }
    flip.crtc_id = 1; flip.flags = 0; flip.fb_id = a.fb.fb_id;
    if (xioctl(fd, DRM_PAGE_FLIP, &flip) != 0) {
        rc = error(9, "[T006-FLIP-FAIL] PAGE_FLIP valido sin evento\n"); goto out;
    }
    if (poll_one(fd) != 0 || poll_one(peer) != 0) {
        rc = error(10, "[T006-FLIP-FAIL] evento no solicitado\n"); goto out;
    }
    flip.flags = 1; flip.fb_id = b.fb.fb_id; flip.user_data = 0x12345678abcdef09ULL;
    if (xioctl(fd, DRM_PAGE_FLIP, &flip) != 0) {
        rc = error(11, "[T006-FLIP-FAIL] PAGE_FLIP con evento\n"); goto out;
    }
    struct drm_crtc current; zero(&current, sizeof(current)); current.crtc_id = 1;
    if (failed(xioctl(fd, DRM_GETCRTC, &current)) || current.fb_id != b.fb.fb_id) {
        rc = error(12, "[T006-FLIP-FAIL] FB actual tras presentacion\n"); goto out;
    }
    if (poll_one(fd) != 1 || poll_one(dupfd) != 1 || poll_one(peer) != 0) {
        rc = error(13, "[T006-FLIP-FAIL] poll o aislamiento por apertura\n"); goto out;
    }
    u64 mask = (1ULL << fd) | (1ULL << peer);
    struct timepair timeout = {0, 0};
    long s = sc6(23, (fd > peer ? fd : peer) + 1, (long)&mask, 0, 0, (long)&timeout, 0);
    if (s != 1 || mask != (1ULL << fd)) {
        rc = error(14, "[T006-FLIP-FAIL] select readiness\n"); goto out;
    }
    mask = (1ULL << fd) | (1ULL << peer); timeout.sec = timeout.subsec = 0;
    s = sc6(270, (fd > peer ? fd : peer) + 1, (long)&mask, 0, 0, (long)&timeout, 0);
    if (s != 1 || mask != (1ULL << fd)) {
        rc = error(15, "[T006-FLIP-FAIL] pselect6 readiness\n"); goto out;
    }
    /* F_SETFL pertenece a la apertura compartida por dup, no al descriptor. */
    if (sc3(72, fd, 4, 0) != 0 || (sc3(72, dupfd, 3, 0) & 0x800) != 0 ||
        sc3(72, dupfd, 4, 0x800) != 0 || (sc3(72, fd, 3, 0) & 0x800) == 0 ||
        (sc3(72, peer, 3, 0) & 0x800) == 0) {
        rc = error(28, "[T006-FLIP-FAIL] F_SETFL compartido/aislado\n"); goto out;
    }
    struct drm_event_vblank event; zero(&event, sizeof(event));
    if (sc3(0, fd, 0x3000, sizeof(event)) != -14 || poll_one(fd) != 1) {
        rc = error(29, "[T006-FLIP-FAIL] EFAULT consumio evento\n"); goto out;
    }
    if (sc3(0, peer, (long)&event, sizeof(event)) != -11) {
        rc = error(16, "[T006-FLIP-FAIL] cola de otra apertura\n"); goto out;
    }
    if (sc3(0, fd, (long)&event, sizeof(event) - 1) != 0 || poll_one(fd) != 1) {
        rc = error(17, "[T006-FLIP-FAIL] lectura parcial consumio evento\n"); goto out;
    }
    if (sc3(3, fd, 0, 0) != 0) { rc = error(18, "[T006-FLIP-FAIL] cierre original\n"); goto out; }
    fd = -1;
    if (sc3(0, dupfd, (long)&event, sizeof(event)) != (long)sizeof(event) ||
        event.type != 2 || event.length != 32 || event.user_data != 0x12345678abcdef09ULL ||
        event.tv_usec >= 1000000 || event.sequence == 0 || event.crtc_id != 1) {
        rc = error(19, "[T006-FLIP-FAIL] evento o vida por dup\n"); goto out;
    }
    if (poll_one(dupfd) != 0 || sc3(0, dupfd, (long)&event, sizeof(event)) != -11) {
        rc = error(20, "[T006-FLIP-FAIL] cola no vacia o O_NONBLOCK\n"); goto out;
    }
    mask = 1ULL << dupfd; timeout.sec = timeout.subsec = 0;
    s = sc6(23, dupfd + 1, (long)&mask, 0, 0, (long)&timeout, 0);
    if (s != 0 || mask != 0) { rc = error(21, "[T006-FLIP-FAIL] select cola vacia\n"); goto out; }

    /* Un read bloqueante real despierta cuando otro proceso completa la copia. */
    if (sc3(72, dupfd, 4, 0) != 0) { rc = error(47, "[T006-FLIP-FAIL] read bloqueante flags\n"); goto out; }
    flip.fb_id = b.fb.fb_id; flip.flags = 1; flip.user_data = 0xb10cfeedULL;
    long wake_pid = sc3(57, 0, 0, 0);
    if (wake_pid < 0) { rc = error(48, "[T006-FLIP-FAIL] fork wake\n"); goto out; }
    if (wake_pid == 0) {
        struct timepair delay = {0, 80000000}; sc3(35, (long)&delay, 0, 0);
        int ok = xioctl(dupfd, DRM_PAGE_FLIP, &flip) == 0;
        sc3(60, ok ? 0 : 94, 0, 0); __builtin_unreachable();
    }
    zero(&event, sizeof(event));
    if (sc3(0, dupfd, (long)&event, sizeof(event)) != (long)sizeof(event) ||
        event.user_data != 0xb10cfeedULL) {
        rc = error(49, "[T006-FLIP-FAIL] read bloqueante/evento\n"); goto out;
    }
    int wake_status = -1;
    if (sc3(61, wake_pid, (long)&wake_status, 0) != wake_pid || wake_status != 0 ||
        sc3(72, dupfd, 4, 0x800) != 0) {
        rc = error(50, "[T006-FLIP-FAIL] finalizacion read bloqueante\n"); goto out;
    }
    msg("[T006-FLIP-READ-PASS] blocking=1 wake=1\n");

    /* 4 KiB por apertura: no puede aceptarse una copia que perdería el evento. */
    flip.crtc_id = 1; flip.fb_id = b.fb.fb_id; flip.flags = 1; flip.reserved = 0;
    for (u64 i = 0; i < 128; i++) {
        flip.user_data = i + 1;
        if (xioctl(dupfd, DRM_PAGE_FLIP, &flip) != 0) {
            rc = error(30, "[T006-FLIP-FAIL] llenar cola\n"); goto out;
        }
    }
    flip.fb_id = a.fb.fb_id;
    if (xioctl(dupfd, DRM_PAGE_FLIP, &flip) != -12) {
        rc = error(31, "[T006-FLIP-FAIL] capacidad cola\n"); goto out;
    }
    zero(&current, sizeof(current)); current.crtc_id = 1;
    if (xioctl(dupfd, DRM_GETCRTC, &current) != 0 || current.fb_id != b.fb.fb_id) {
        rc = error(32, "[T006-FLIP-FAIL] cola llena altero pantalla\n"); goto out;
    }
    struct drm_event_vblank batch[128]; zero(batch, sizeof(batch));
    if (sc3(0, dupfd, (long)batch, sizeof(batch)) != (long)sizeof(batch)) {
        rc = error(33, "[T006-FLIP-FAIL] lectura de lote\n"); goto out;
    }
    for (u64 i = 0; i < 128; i++) {
        if (batch[i].type != 2 || batch[i].length != 32 || batch[i].user_data != i + 1 ||
            (i && batch[i].sequence != batch[i-1].sequence + 1)) {
            rc = error(34, "[T006-FLIP-FAIL] orden/lote de eventos\n"); goto out;
        }
    }

    /* La cola sobrevive a fork y al cierre del padre, sin filtrarse al peer. */
    flip.fb_id = b.fb.fb_id; flip.user_data = 0xfeed123456789abcULL;
    if (xioctl(dupfd, DRM_PAGE_FLIP, &flip) != 0) {
        rc = error(35, "[T006-FLIP-FAIL] evento previo a fork\n"); goto out;
    }
    int syncfd[2] = {-1, -1};
    if (sc3(22, (long)syncfd, 0, 0) != 0) { rc = error(36, "[T006-FLIP-FAIL] pipe fork\n"); goto out; }
    long pid = sc3(57, 0, 0, 0);
    if (pid < 0) { rc = error(37, "[T006-FLIP-FAIL] fork\n"); goto out; }
    if (pid == 0) {
        char gate = 0; sc3(3, syncfd[1], 0, 0); sc3(3, peer, 0, 0);
        if (sc3(0, syncfd[0], (long)&gate, 1) != 1 || gate != 'G' ||
            sc3(0, dupfd, (long)&event, sizeof(event)) != (long)sizeof(event) ||
            event.user_data != 0xfeed123456789abcULL) sc3(60, 91, 0, 0);
        msg("[T006-FLIP-FORK-PASS] evento sobrevive al cierre del padre\n");
        sc3(60, 0, 0, 0); __builtin_unreachable();
    }
    sc3(3, syncfd[0], 0, 0);
    if (sc3(3, dupfd, 0, 0) != 0) { rc = error(38, "[T006-FLIP-FAIL] close padre\n"); goto out; }
    dupfd = -1;
    char gate = 'G';
    if (sc3(1, syncfd[1], (long)&gate, 1) != 1) { rc = error(39, "[T006-FLIP-FAIL] gate fork\n"); goto out; }
    sc3(3, syncfd[1], 0, 0);
    int status = -1;
    if (sc3(61, pid, (long)&status, 0) != pid || status != 0 || poll_one(peer) != 0) {
        rc = error(40, "[T006-FLIP-FAIL] vida de cola tras fork\n"); goto out;
    }
    dupfd = peer; peer = -1;

    /* CLOEXEC en una apertura y permanencia de otra, verificados tras exec real. */
    int clo = (int)sc3(2, (long)"/dev/dri/card0", 0x80802, 0);
    if (clo < 0 || sc3(72, clo, 1, 0) != 1 || sc3(292, clo, 10, 0x80000) != 10 ||
        sc3(292, dupfd, 11, 0) != 11) {
        rc = error(41, "[T006-FLIP-FAIL] preparar CLOEXEC\n"); goto out;
    }
    sc3(3, clo, 0, 0);
    pid = sc3(57, 0, 0, 0);
    if (pid < 0) { rc = error(42, "[T006-FLIP-FAIL] fork exec\n"); goto out; }
    if (pid == 0) {
        const char *path = "/usr/local/t006-fdexec";
        const char *argv[] = {path, 0}; const char *env[] = {0};
        sc3(59, (long)path, (long)argv, (long)env);
        sc3(60, 92, 0, 0); __builtin_unreachable();
    }
    sc3(3, 10, 0, 0); sc3(3, 11, 0, 0); status = -1;
    if (sc3(61, pid, (long)&status, 0) != pid || status != 0) {
        rc = error(43, "[T006-FLIP-FAIL] exec CLOEXEC/vida de fd\n"); goto out;
    }
    msg("[T006-FLIP-QUEUE-PASS] capacidad=128 efault=1 fork=1 exec=1\n");

    msg("[T006-FLIP-SCANOUT-READY] yellow=1 cyan=1 magenta=1 black=1\n");
    struct timepair delay = {8, 0};
    sc3(35, (long)&delay, 0, 0);
    u32 id = a.fb.fb_id;
    if (failed(xioctl(dupfd, DRM_RMFB, &id))) { rc = error(22, "[T006-FLIP-FAIL] RMFB a\n"); goto out; }
    id = b.fb.fb_id;
    if (failed(xioctl(dupfd, DRM_RMFB, &id))) { rc = error(23, "[T006-FLIP-FAIL] RMFB b\n"); goto out; }
    struct drm_destroy_dumb destroy = {a.bo.handle};
    if (failed(xioctl(dupfd, DRM_DESTROY_DUMB, &destroy))) { rc = error(24, "[T006-FLIP-FAIL] destroy a\n"); goto out; }
    destroy.handle = b.bo.handle;
    if (failed(xioctl(dupfd, DRM_DESTROY_DUMB, &destroy))) { rc = error(25, "[T006-FLIP-FAIL] destroy b\n"); goto out; }
    if (failed(sc3(11, a.map, a.bo.size, 0)) || failed(sc3(11, b.map, b.bo.size, 0))) {
        rc = error(26, "[T006-FLIP-FAIL] munmap\n"); goto out;
    }
    if (peer >= 0) { sc3(3, peer, 0, 0); }
    peer = -1;
    sc3(3, dupfd, 0, 0); dupfd = -1;
    /* Fallos por tabla llena no deben retener una apertura ni un dup. */
    int keep = (int)sc3(2, (long)"/dev/dri/card0", 0x802, 0);
    int full[32], used = 0;
    if (keep < 0) { rc = error(44, "[T006-FLIP-FAIL] open para EMFILE\n"); goto out; }
    for (;;) {
        int t = (int)sc3(2, (long)"/dev/null", 0, 0);
        if (t == -24) break;
        if (t < 0 || used >= 32) { rc = error(45, "[T006-FLIP-FAIL] llenar tabla fd\n"); goto out; }
        full[used++] = t;
    }
    for (int i = 0; i < 80; i++) {
        if (sc3(32, keep, 0, 0) != -24 || sc3(72, keep, 0, 0) != -24 ||
            sc3(2, (long)"/dev/dri/card0", 0x802, 0) != -24) {
            rc = error(46, "[T006-FLIP-FAIL] fallo EMFILE\n"); goto out;
        }
    }
    for (int i = 0; i < used; i++) sc3(3, full[i], 0, 0);
    sc3(3, keep, 0, 0);
    /* dup2(fd,fd) no crea una referencia nueva: detectar fugas acumuladas. */
    for (int i = 0; i < 80; i++) {
        int t = (int)sc3(2, (long)"/dev/dri/card0", 0x802, 0);
        if (t < 0 || sc3(33, t, t, 0) != t || sc3(3, t, 0, 0) != 0) {
            rc = error(27, "[T006-FLIP-FAIL] fuga de sesiones open/dup2/close\n"); goto out;
        }
    }
    msg("[T006-FLIP-PASS] copy=1 poll=1 select=1 pselect=1 event=1 isolation=1 dup=1 queue=1 fork=1 exec=1 emfile=1\n");
out:
    if (fd >= 0) sc3(3, fd, 0, 0);
    if (peer >= 0) sc3(3, peer, 0, 0);
    if (dupfd >= 0) sc3(3, dupfd, 0, 0);
    sc3(60, rc, 0, 0);
    __builtin_unreachable();
}
