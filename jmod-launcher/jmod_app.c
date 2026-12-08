/* jmod.app's executable: runs launch.sh (next to the app) in this process.
 * launch.sh execs Python's GUI binary, so the launcher window stays inside
 * jmod.app: one Dock icon, and macOS asks jmod (not bash) for folder access.
 * Build: clang -O2 -o jmod.app/Contents/MacOS/jmod jmod_app.c */
#include <libgen.h>
#include <limits.h>
#include <mach-o/dyld.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    char exe[PATH_MAX], real[PATH_MAX], script[PATH_MAX];
    uint32_t size = sizeof exe;
    if (_NSGetExecutablePath(exe, &size) != 0 || !realpath(exe, real)) return 1;
    /* .../jmod-launcher/jmod.app/Contents/MacOS/jmod -> .../jmod-launcher */
    char *dir = real;
    for (int i = 0; i < 4; i++) dir = dirname(dir);
    snprintf(script, sizeof script, "%s/launch.sh", dir);
    (void)argc;
    char *args[] = {"/bin/bash", script, NULL};
    (void)argv;
    execv("/bin/bash", args);
    perror("jmod: launch.sh");
    return 1;
}
