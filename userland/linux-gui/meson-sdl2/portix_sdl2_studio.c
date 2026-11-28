/*
 * portix_sdl2_studio.c — Aplicación SDL2 real sobre Wayland dentro de Portix OS.
 * Compilada con Meson + Ninja y GCC-14; ventana SDL con driver "wayland".
 */
#include <SDL.h>
#include <stdio.h>

static void write_state(int events, const char *reason) {
    FILE *f = fopen("/tmp/sdl2-studio-state", "w");
    if (!f) return;
    fprintf(f, "app=org.portix.Sdl2Studio\nsdl=%d.%d.%d\ndriver=wayland\neventos=%d\nmotivo=%s\n",
            SDL_MAJOR_VERSION, SDL_MINOR_VERSION, SDL_PATCHLEVEL, events, reason);
    fclose(f);
}

int main(int argc, char *argv[]) {
    (void)argc; (void)argv;
    if (SDL_Init(SDL_INIT_VIDEO) != 0) {
        printf("[SDL2-STUDIO] init fallo: %s\n", SDL_GetError());
        return 1;
    }
    SDL_version v;
    SDL_GetVersion(&v);
    printf("[SDL2-STUDIO] sdl=%d.%d.%d driver=%s\n",
           v.major, v.minor, v.patch, SDL_GetCurrentVideoDriver());
    fflush(stdout);
    SDL_Window *win = SDL_CreateWindow("Portix SDL2 Studio (Meson + SDL2)",
        SDL_WINDOWPOS_UNDEFINED, SDL_WINDOWPOS_UNDEFINED, 420, 280, SDL_WINDOW_SHOWN);
    if (!win) {
        printf("[SDL2-STUDIO] ventana fallo: %s\n", SDL_GetError());
        SDL_Quit();
        return 1;
    }
    SDL_Renderer *ren = SDL_CreateRenderer(win, -1, SDL_RENDERER_SOFTWARE);
    int events = 0;
    write_state(events, "inicio");
    int running = 1;
    while (running) {
        SDL_Event e;
        while (SDL_PollEvent(&e)) {
            if (e.type == SDL_QUIT) { running = 0; break; }
            if (e.type == SDL_KEYDOWN) {
                /* Comparacion directa del keysym: SDL_GetKeyName puede
                 * devolver NULL y el acceso name[0] provocaba un #PF.
                 * En SDL2 las letras son SDLK_a..SDLK_z en minusculas; el
                 * shift viaja en keysym.mod, no en el keycode. */
                SDL_Keycode sym = e.key.keysym.sym;
                if (sym == SDLK_t) {
                    events++;
                    printf("[SDL2-STUDIO] evento=%d\n", events);
                    fflush(stdout);
                    write_state(events, "evento");
                } else if (sym == SDLK_q) {
                    running = 0;
                }
            }
        }
        if (ren) {
            if (events % 2 == 0) SDL_SetRenderDrawColor(ren, 15, 23, 42, 255);
            else SDL_SetRenderDrawColor(ren, 6, 78, 59, 255);
            SDL_RenderClear(ren);
            /* [T006-WM-PASS] El WM exige que el primer frame NO sea
             * uniforme: un clear sólido parece un buffer sin renderizar
             * y se rechaza ([T006-FAIL] buffer uniforme → rc=-22).
             * Dibujamos una escena mínima cuyo byte azul (248/21)
             * difiere del clear (42/59) en cualquier muestreo. */
            SDL_SetRenderDrawColor(ren, 56, 189, 248, 255);
            SDL_Rect barra = { 0, 0, 420, 32 };
            SDL_RenderFillRect(ren, &barra);
            SDL_SetRenderDrawColor(ren, 250, 204, 21, 255);
            SDL_Rect caja = { 48, 72, 324, 140 };
            SDL_RenderFillRect(ren, &caja);
            SDL_RenderPresent(ren);
        }
        SDL_Delay(16);
    }
    write_state(events, "salir");
    if (ren) SDL_DestroyRenderer(ren);
    SDL_DestroyWindow(win);
    SDL_Quit();
    return 0;
}
