/* Future Warfare.app's executable: runs launch.sh (next to the app) in this
 * process. launch.sh execs Python's GUI binary, so the launcher window stays
 * inside the app: one Dock icon, and macOS asks the app (not bash) for folder
 * access. Build: see README.md. */
#include <libgen.h>
#include <limits.h>
#include <mach-o/dyld.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(void) {
    char exe[PATH_MAX], real[PATH_MAX], script[PATH_MAX];
    uint32_t size = sizeof exe;
    if (_NSGetExecutablePath(exe, &size) != 0 || !realpath(exe, real)) return 1;
    /* .../fw-launcher/Future Warfare.app/Contents/MacOS/FutureWarfare -> .../fw-launcher */
    char *dir = real;
    for (int i = 0; i < 4; i++) dir = dirname(dir);
    snprintf(script, sizeof script, "%s/launch.sh", dir);
    char *args[] = {"/bin/bash", script, NULL};
    execv("/bin/bash", args);
    perror("Future Warfare: launch.sh");
    return 1;
}
