/* Sonda T-006 sin libc: DRM/KMS sobre el framebuffer de firmware.
 * No usa libdrm: las estructuras y requests siguen drm.h/drm_mode.h x86-64. */
typedef unsigned int u32;
typedef unsigned long long u64;
typedef unsigned long usize;

struct drm_version {
    int major, minor, patch;
    usize name_len; char *name;
    usize date_len; char *date;
    usize desc_len; char *desc;
};
struct drm_get_cap { u64 capability, value; };
struct drm_modeinfo {
    u32 clock;
    unsigned short hdisplay, hsync_start, hsync_end, htotal, hskew;
    unsigned short vdisplay, vsync_start, vsync_end, vtotal, vscan;
    u32 vrefresh, flags, type;
    char name[32];
};
struct drm_card_res {
    u64 fb_ptr, crtc_ptr, connector_ptr, encoder_ptr;
    u32 count_fbs, count_crtcs, count_connectors, count_encoders;
    u32 min_width, max_width, min_height, max_height;
};
struct drm_connector {
    u64 encoders_ptr, modes_ptr, props_ptr, prop_values_ptr;
    u32 count_modes, count_props, count_encoders;
    u32 encoder_id, connector_id, connector_type, connector_type_id;
    u32 connection, mm_width, mm_height, subpixel, pad;
};
struct drm_encoder { u32 encoder_id, encoder_type, crtc_id, possible_crtcs, possible_clones; };
struct drm_crtc {
    u64 connectors_ptr;
    u32 count_connectors, crtc_id, fb_id, x, y, gamma_size, mode_valid;
    struct drm_modeinfo mode;
};
struct drm_fb { u32 fb_id, width, height, pitch, bpp, depth, handle; };
struct drm_fb2 {
    u32 fb_id, width, height, pixel_format, flags;
    u32 handles[4], pitches[4], offsets[4], pad;
    u64 modifier[4];
};
struct drm_create_dumb { u32 height, width, bpp, flags, handle, pitch; u64 size; };
struct drm_map_dumb { u32 handle, pad; u64 offset; };
struct drm_destroy_dumb { u32 handle; };
struct drm_gem_close { u32 handle, pad; };
struct drm_plane_res { u64 plane_id_ptr; u32 count_planes, pad; };
struct drm_obj_props {
    u64 props_ptr, prop_values_ptr;
    u32 count_props, obj_id, obj_type, pad;
};

#define DRM_VERSION        0xc0406400UL
#define DRM_GET_CAP        0xc010640cUL
#define DRM_GEM_CLOSE      0x40086409UL
#define DRM_GETRESOURCES   0xc04064a0UL
#define DRM_GETCRTC        0xc06864a1UL
#define DRM_SETCRTC        0xc06864a2UL
#define DRM_GETENCODER     0xc01464a6UL
#define DRM_GETCONNECTOR   0xc05064a7UL
#define DRM_GETFB          0xc01c64adUL
#define DRM_ADDFB          0xc01c64aeUL
#define DRM_RMFB           0xc00464afUL
#define DRM_ADDFB2         0xc06864b8UL
#define DRM_CREATE_DUMB    0xc02064b2UL
#define DRM_MAP_DUMB       0xc01064b3UL
#define DRM_DESTROY_DUMB   0xc00464b4UL
#define DRM_GETPLANERESOURCES 0xc01064b5UL
#define DRM_OBJ_GETPROPERTIES 0xc02064b9UL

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
static void msg(const char *s) { usize n = 0; while (s[n]) n++; sc3(1, 2, (long)s, n); }
static int error(int code, const char *s) { msg(s); return code; }
static int same(const char *a, const char *b) {
    usize i = 0; while (a[i] && a[i] == b[i]) i++; return a[i] == b[i];
}
static void zero(void *p, usize n) { volatile unsigned char *q = p; while (n--) *q++ = 0; }
static long xioctl(int fd, unsigned long req, void *arg) { return sc3(16, fd, req, (long)arg); }

static int get_cap(int fd, u64 capability, u64 *value) {
    struct drm_get_cap cap; cap.capability = capability; cap.value = 0;
    long r = xioctl(fd, DRM_GET_CAP, &cap);
    if (failed(r)) return (int)r;
    *value = cap.value; return 0;
}

__attribute__((noreturn)) void _start(void) {
    int rc = 0;
    int fd = (int)sc3(2, (long)"/dev/dri/card0", 2, 0); /* open O_RDWR */
    if (fd == -19) { rc = error(1, "[T006-DRM-FAIL] open /dev/dri/card0: ENODEV\n"); goto out; }
    if (fd == -2) { rc = error(1, "[T006-DRM-FAIL] open /dev/dri/card0: ENOENT\n"); goto out; }
    if (fd < 0) { rc = error(1, "[T006-DRM-FAIL] open /dev/dri/card0: otro errno\n"); goto out; }

    char name[32], date[32], desc[96];
    zero(name, sizeof(name)); zero(date, sizeof(date)); zero(desc, sizeof(desc));
    struct drm_version ver;
    ver.major = ver.minor = ver.patch = -1;
    ver.name_len = sizeof(name); ver.name = name;
    ver.date_len = sizeof(date); ver.date = date;
    ver.desc_len = sizeof(desc); ver.desc = desc;
    if (failed(xioctl(fd, DRM_VERSION, &ver)) || ver.major != 1 || !same(name, "portix-vbe")) {
        rc = error(2, "[T006-DRM-FAIL] VERSION\n"); goto out;
    }
    /* Contrato real de libdrm: consulta longitudes y despues pasa exactamente
     * esas capacidades; el NUL lo escribe el cliente en longitud + 1. */
    struct drm_version lengths; zero(&lengths, sizeof(lengths));
    if (failed(xioctl(fd, DRM_VERSION, &lengths)) || lengths.name_len != 10 ||
        lengths.date_len != 8 || lengths.desc_len == 0 || lengths.desc_len >= 96) {
        rc = error(2, "[T006-DRM-FAIL] VERSION lengths\n"); goto out;
    }
    char exact_name[32], exact_date[32], exact_desc[96];
    zero(exact_name, sizeof(exact_name)); zero(exact_date, sizeof(exact_date));
    zero(exact_desc, sizeof(exact_desc));
    struct drm_version exact = lengths;
    exact.name = exact_name; exact.date = exact_date; exact.desc = exact_desc;
    if (failed(xioctl(fd, DRM_VERSION, &exact)) || !same(exact_name, "portix-vbe") ||
        !same(exact_date, "20261105")) {
        rc = error(2, "[T006-DRM-FAIL] VERSION exact-capacity\n"); goto out;
    }
    u64 value = 0;
    if (get_cap(fd, 1, &value) || value != 1) { rc = error(3, "[T006-DRM-FAIL] CAP_DUMB_BUFFER\n"); goto out; }
    if (get_cap(fd, 3, &value) || value != 24) { rc = error(4, "[T006-DRM-FAIL] CAP_PREFERRED_DEPTH\n"); goto out; }
    if (get_cap(fd, 4, &value) || value != 1) { rc = error(5, "[T006-DRM-FAIL] CAP_PREFER_SHADOW\n"); goto out; }
    if (get_cap(fd, 0xdeadbeefU, &value) != -22) { rc = error(6, "[T006-DRM-FAIL] capacidad invalida\n"); goto out; }

    struct drm_obj_props props; zero(&props, sizeof(props));
    props.obj_id = 1; props.obj_type = 0xccccccccU;
    if (failed(xioctl(fd, DRM_OBJ_GETPROPERTIES, &props)) || props.count_props != 0) {
        rc = error(70, "[T006-DRM-FAIL] CRTC properties\n"); goto out;
    }
    props.obj_type = 0xc0c0c0c0U;
    if (failed(xioctl(fd, DRM_OBJ_GETPROPERTIES, &props)) || props.count_props != 0) {
        rc = error(70, "[T006-DRM-FAIL] connector properties\n"); goto out;
    }
    props.obj_id = 2;
    if (xioctl(fd, DRM_OBJ_GETPROPERTIES, &props) != -2) {
        rc = error(70, "[T006-DRM-FAIL] invalid properties object\n"); goto out;
    }
    struct drm_plane_res planes; zero(&planes, sizeof(planes));
    if (failed(xioctl(fd, DRM_GETPLANERESOURCES, &planes)) || planes.count_planes != 0) {
        rc = error(71, "[T006-DRM-FAIL] plane resources\n"); goto out;
    }

    struct drm_card_res res; zero(&res, sizeof(res));
    if (failed(xioctl(fd, DRM_GETRESOURCES, &res)) || res.count_crtcs != 1 ||
        res.count_connectors != 1 || res.count_encoders != 1) {
        rc = error(7, "[T006-DRM-FAIL] GETRESOURCES count\n"); goto out;
    }
    u32 crtc_id = 0, connector_id = 0, encoder_id = 0;
    res.crtc_ptr = (u64)&crtc_id; res.connector_ptr = (u64)&connector_id; res.encoder_ptr = (u64)&encoder_id;
    if (failed(xioctl(fd, DRM_GETRESOURCES, &res)) || crtc_id != 1 || connector_id != 1 || encoder_id != 1) {
        rc = error(8, "[T006-DRM-FAIL] GETRESOURCES ids\n"); goto out;
    }

    struct drm_connector conn; zero(&conn, sizeof(conn)); conn.connector_id = connector_id;
    if (failed(xioctl(fd, DRM_GETCONNECTOR, &conn)) || conn.count_modes != 1 ||
        conn.count_encoders != 1 || conn.connection != 1) {
        rc = error(9, "[T006-DRM-FAIL] GETCONNECTOR count\n"); goto out;
    }
    struct drm_modeinfo mode; zero(&mode, sizeof(mode));
    conn.modes_ptr = (u64)&mode; conn.encoders_ptr = (u64)&encoder_id;
    if (failed(xioctl(fd, DRM_GETCONNECTOR, &conn)) || !mode.hdisplay || !mode.vdisplay) {
        rc = error(10, "[T006-DRM-FAIL] GETCONNECTOR mode\n"); goto out;
    }
    struct drm_encoder enc; zero(&enc, sizeof(enc)); enc.encoder_id = encoder_id;
    if (failed(xioctl(fd, DRM_GETENCODER, &enc)) || enc.crtc_id != crtc_id) {
        rc = error(11, "[T006-DRM-FAIL] GETENCODER\n"); goto out;
    }
    struct drm_crtc current; zero(&current, sizeof(current)); current.crtc_id = crtc_id;
    if (failed(xioctl(fd, DRM_GETCRTC, &current)) || !current.mode_valid) {
        rc = error(12, "[T006-DRM-FAIL] GETCRTC\n"); goto out;
    }

    struct drm_create_dumb invalid; zero(&invalid, sizeof(invalid));
    invalid.width = 64; invalid.height = 64; invalid.bpp = 24;
    if (xioctl(fd, DRM_CREATE_DUMB, &invalid) != -22) { rc = error(13, "[T006-DRM-FAIL] dumb bpp invalido\n"); goto out; }
    struct drm_map_dumb bad_map; zero(&bad_map, sizeof(bad_map)); bad_map.handle = 0xdeadbeefU;
    if (xioctl(fd, DRM_MAP_DUMB, &bad_map) != -2) { rc = error(14, "[T006-DRM-FAIL] handle invalido\n"); goto out; }

    struct drm_create_dumb gem; zero(&gem, sizeof(gem));
    gem.width = 64; gem.height = 64; gem.bpp = 32;
    if (failed(xioctl(fd, DRM_CREATE_DUMB, &gem))) { rc = error(15, "[T006-DRM-FAIL] CREATE_DUMB GEM\n"); goto out; }
    struct drm_gem_close gem_close; gem_close.handle = gem.handle; gem_close.pad = 0;
    if (failed(xioctl(fd, DRM_GEM_CLOSE, &gem_close))) { rc = error(15, "[T006-DRM-FAIL] GEM_CLOSE\n"); goto out; }
    struct drm_map_dumb gem_map; zero(&gem_map, sizeof(gem_map)); gem_map.handle = gem.handle;
    if (xioctl(fd, DRM_MAP_DUMB, &gem_map) != -2) { rc = error(15, "[T006-DRM-FAIL] GEM handle sigue vivo\n"); goto out; }

    struct drm_create_dumb bo; zero(&bo, sizeof(bo));
    bo.width = mode.hdisplay; bo.height = mode.vdisplay; bo.bpp = 32;
    if (failed(xioctl(fd, DRM_CREATE_DUMB, &bo)) || !bo.handle ||
        bo.pitch != bo.width * 4 || bo.size < (u64)bo.pitch * bo.height || (bo.size & 4095)) {
        rc = error(15, "[T006-DRM-FAIL] CREATE_DUMB\n"); goto out;
    }
    struct drm_map_dumb map; zero(&map, sizeof(map)); map.handle = bo.handle;
    if (failed(xioctl(fd, DRM_MAP_DUMB, &map)) || !map.offset || (map.offset & 4095)) {
        rc = error(16, "[T006-DRM-FAIL] MAP_DUMB\n"); goto out;
    }
    long bad = sc6(9, 0, bo.size, 3, 1, fd, map.offset + 4096);
    if (bad != -2) { rc = error(16, "[T006-DRM-FAIL] mmap offset invalido\n"); goto out; }
    bad = sc6(9, 0, bo.size, 3, 2, fd, map.offset); /* MAP_PRIVATE no admitido */
    if (bad != -22) { rc = error(16, "[T006-DRM-FAIL] mmap privado\n"); goto out; }
    long a = sc6(9, 0, bo.size, 3, 1, fd, map.offset); /* mmap RW SHARED */
    long b = sc6(9, 0, bo.size, 3, 1, fd, map.offset);
    if (failed(a) || failed(b) || a == b) { rc = error(17, "[T006-DRM-FAIL] mmap dumb\n"); goto out; }
    volatile u32 *pa = (volatile u32 *)a;
    volatile u32 *pb = (volatile u32 *)b;
    for (u32 y = 0; y < bo.height; y++) {
        for (u32 x = 0; x < bo.width; x++) {
            u32 color = y < bo.height / 2
                ? (x < bo.width / 2 ? 0x00ff0000U : 0x0000ff00U)
                : (x < bo.width / 2 ? 0x000000ffU : 0x00ffffffU);
            pa[(u64)y * bo.pitch / 4 + x] = color;
        }
    }
    u32 xs[4] = { bo.width / 4, bo.width * 3 / 4, bo.width / 4, bo.width * 3 / 4 };
    u32 ys[4] = { bo.height / 4, bo.height / 4, bo.height * 3 / 4, bo.height * 3 / 4 };
    u32 expected[4] = { 0x00ff0000U, 0x0000ff00U, 0x000000ffU, 0x00ffffffU };
    for (int i = 0; i < 4; i++) {
        u32 v = pb[(u64)ys[i] * bo.pitch / 4 + xs[i]];
        if (v != expected[i]) { rc = error(18, "[T006-DRM-FAIL] mappings no comparten paginas\n"); goto out; }
    }

    struct drm_fb fb; zero(&fb, sizeof(fb));
    fb.width = bo.width; fb.height = bo.height; fb.pitch = bo.pitch;
    fb.bpp = 32; fb.depth = 24; fb.handle = bo.handle;
    if (failed(xioctl(fd, DRM_ADDFB, &fb)) || !fb.fb_id) { rc = error(19, "[T006-DRM-FAIL] ADDFB\n"); goto out; }
    struct drm_fb got; zero(&got, sizeof(got)); got.fb_id = fb.fb_id;
    if (failed(xioctl(fd, DRM_GETFB, &got)) || got.handle != bo.handle || got.pitch != bo.pitch) {
        rc = error(20, "[T006-DRM-FAIL] GETFB\n"); goto out;
    }
    struct drm_fb2 fb2; zero(&fb2, sizeof(fb2));
    fb2.width = bo.width; fb2.height = bo.height; fb2.pixel_format = 0x34325258U;
    fb2.handles[0] = bo.handle; fb2.pitches[0] = bo.pitch;
    fb2.flags = 2; fb2.modifier[0] = 0xffffffffffffffULL;
    if (xioctl(fd, DRM_ADDFB2, &fb2) != -22) {
        rc = error(72, "[T006-DRM-FAIL] ADDFB2 modifier invalid\n"); goto out;
    }
    fb2.flags = 0; fb2.modifier[0] = 0;
    if (failed(xioctl(fd, DRM_ADDFB2, &fb2)) || !fb2.fb_id) {
        rc = error(72, "[T006-DRM-FAIL] ADDFB2 linear\n"); goto out;
    }
    struct drm_crtc set; zero(&set, sizeof(set));
    set.connectors_ptr = (u64)&connector_id; set.count_connectors = 1;
    set.crtc_id = crtc_id; set.fb_id = fb.fb_id; set.mode_valid = 1; set.mode = mode;
    if (failed(xioctl(fd, DRM_SETCRTC, &set))) { rc = error(21, "[T006-DRM-FAIL] SETCRTC\n"); goto out; }

    msg("[T006-DRM-SCANOUT-READY] shared=2 quadrants=4\n");
    struct { long sec, nsec; } delay = { 8, 0 };
    sc3(35, (long)&delay, 0, 0); /* nanosleep: el anfitrión captura el LFB real */

    u32 fb2_id = fb2.fb_id;
    if (failed(xioctl(fd, DRM_RMFB, &fb2_id))) { rc = error(22, "[T006-DRM-FAIL] RMFB2\n"); goto out; }
    u32 fb_id = fb.fb_id;
    if (failed(xioctl(fd, DRM_RMFB, &fb_id))) { rc = error(22, "[T006-DRM-FAIL] RMFB\n"); goto out; }
    struct drm_destroy_dumb destroy; destroy.handle = bo.handle;
    if (failed(xioctl(fd, DRM_DESTROY_DUMB, &destroy))) { rc = error(23, "[T006-DRM-FAIL] DESTROY_DUMB\n"); goto out; }
    /* El handle muere, pero los mappings ya creados conservan sus referencias. */
    for (int i = 0; i < 4; i++) {
        if (pb[(u64)ys[i] * bo.pitch / 4 + xs[i]] != expected[i]) {
            rc = error(24, "[T006-DRM-FAIL] vida del mapping tras destroy\n"); goto out;
        }
    }
    if (xioctl(fd, DRM_DESTROY_DUMB, &destroy) != -2) { rc = error(25, "[T006-DRM-FAIL] doble destroy\n"); goto out; }
    if (failed(sc3(11, a, bo.size, 0)) || failed(sc3(11, b, bo.size, 0))) {
        rc = error(26, "[T006-DRM-FAIL] munmap\n"); goto out;
    }
    msg("[T006-DRM-PASS] version=1 resources=1 dumb=1 shared=2 scanout=1 lifetime=1\n");
out:
    if (fd >= 0) sc3(3, fd, 0, 0);
    sc3(60, rc, 0, 0);
    __builtin_unreachable();
}
