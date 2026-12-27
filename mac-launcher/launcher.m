// jmod / Future Warfare / CoD Online launcher for macOS.
//
// One small AppKit program, built three times (build.sh): jmod.app, Future
// Warfare.app and CoD Online.app. Info.plist's JmodEdition picks which one this is. It shows a
// native dialog (the app's icon, its name, the start options, the games, LAN
// and display), saves the choices, then replaces itself with the game
// (execv), so the game runs in this process under the app's one Dock icon.
//
// First launch asks where the games are: one folder holding them all, or
// each game's own folder (a Steam install can stay where it is). Games are
// told apart by their zone files, not by folder names.
//
// Info.plist keys (all optional):
//   JmodEdition  "jmod" (default), "fw" or "codol"
//   JmodRoot     the game's working folder (dev builds: the checkout);
//                default the jmod folder beside the apps
//   JmodGame     the game executable; default Contents/MacOS/jmod-game
//
// Flags: --no-launcher (straight into the game with the saved choices),
//        --preview=<png> / --setup-preview=<png> / --welcome-preview=<png>
//        (draw the dialog, the game folder panel or the welcome to a file
//        and quit; nothing is shown or started).
//
// Build: ./build.sh (clang, universal arm64 + x86_64). No Python.

#import <Cocoa/Cocoa.h>
#include <arpa/inet.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <netinet/in.h>
#include <signal.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

static const int kLanPort = 4433;
static NSString *const kLanServerName = @"iw4l-prod";
static const NSModalResponse kPlay = NSAlertFirstButtonReturn;
static const NSModalResponse kFolders = 1100;

static NSNumber *screenNumber(NSScreen *screen) {
    return screen.deviceDescription[@"NSScreenNumber"];
}

// ---------------------------------------------------------------------------
// Games

typedef struct {
    const char *key;     // link and preference name
    const char *label;   // shown name
    const char *prefix;  // the game's zone prefix (`t6:mp_raid`)
    uint32_t version;    // FastFile envelope version
} GameKind;

// In the order the dialog lists them.
static const GameKind kGames[] = {
    {"mw2", "Modern Warfare 2", "iw4", 0x114},
    {"cod4", "Call of Duty 4", "iw3", 5},
    {"waw", "World at War", "t4", 387},
    {"bo1", "Black Ops", "t5", 0x1D9},
    {"mw3", "Modern Warfare 3", "iw5", 1},
    {"bo2", "Black Ops II", "t6", 0x93},
};
static const int kGameCount = sizeof kGames / sizeof kGames[0];

// MW2 zone/dlc maps that load with no drawable world (CoD Online variants
// and the like); the game leaves them out of its lists too
// (asset_transport UNLOADABLE_MP_MAPS).
static BOOL unloadable(NSString *stem) {
    static NSSet *bad;
    if (!bad) bad = [NSSet setWithArray:@[@"mp_bloc_sh", @"mp_bog_sh", @"mp_cargoship_sh", @"mp_crash_tropical",
        @"mp_cross_fire", @"mp_estate_tropical", @"mp_fav_tropical", @"mp_rust_long", @"mp_shipment_long",
        @"mp_storm_spring"]];
    return [bad containsObject:stem];
}

/// A CoD Online zone in a game's folder (its fastfile version 0x13c–0x168,
/// none of the PC games'): the game cannot load it.
static BOOL codOnlineZone(NSString *path) {
    NSFileHandle *file = [NSFileHandle fileHandleForReadingAtPath:path];
    if (!file) return NO;
    NSData *head = [file readDataOfLength:12];
    [file closeFile];
    if (head.length < 12) return NO;
    uint32_t version = 0;
    [head getBytes:&version range:NSMakeRange(8, 4)];
    return version >= 0x13c && version <= 0x168;
}

static BOOL isDir(NSString *path) {
    BOOL dir = NO;
    return path && [NSFileManager.defaultManager fileExistsAtPath:path isDirectory:&dir] && dir;
}

static NSArray<NSString *> *children(NSString *dir) {
    NSMutableArray *out = [NSMutableArray array];
    for (NSString *name in [[NSFileManager.defaultManager contentsOfDirectoryAtPath:dir error:nil]
             sortedArrayUsingSelector:@selector(localizedStandardCompare:)])
        if (![name hasPrefix:@"."]) [out addObject:[dir stringByAppendingPathComponent:name]];
    return out;
}

static BOOL hasExtension(NSString *path, NSArray *extensions) {
    return [extensions containsObject:path.pathExtension.lowercaseString];
}

// .ff files under `zone/`, at most two folders down, as the game searches.
static NSArray<NSString *> *zoneFiles(NSString *folder, NSUInteger limit) {
    NSMutableArray *out = [NSMutableArray array];
    NSMutableArray *pending = [NSMutableArray arrayWithObject:@[[folder stringByAppendingPathComponent:@"zone"], @0]];
    while (pending.count && out.count < limit) {
        NSArray *item = pending.lastObject;
        [pending removeLastObject];
        for (NSString *path in children(item[0])) {
            if (isDir(path)) {
                if ([item[1] intValue] < 2) [pending addObject:@[path, @([item[1] intValue] + 1)]];
            } else if (hasExtension(path, @[@"ff"])) {
                [out addObject:path];
                if (out.count >= limit) break;
            }
        }
    }
    return out;
}

static BOOL zoneVersion(NSString *path, uint32_t *version) {
    int fd = open(path.fileSystemRepresentation, O_RDONLY);
    if (fd < 0) return NO;
    unsigned char header[12];
    ssize_t got = read(fd, header, sizeof header);
    close(fd);
    if (got != sizeof header) return NO;
    if (memcmp(header, "IWff", 4) && memcmp(header, "TAff", 4) && memcmp(header, "IW4x", 4)) return NO;
    *version = header[8] | header[9] << 8 | header[10] << 16 | (uint32_t)header[11] << 24;
    return YES;
}

// Which game a folder holding `zone/` is: the envelope version most of its
// FastFiles carry.
static const GameKind *identifyGame(NSString *folder) {
    if (!isDir([folder stringByAppendingPathComponent:@"zone"])) return NULL;
    int counts[kGameCount] = {0};
    for (NSString *file in zoneFiles(folder, 48)) {
        uint32_t version;
        if (!zoneVersion(file, &version)) continue;
        for (int i = 0; i < kGameCount; i++)
            if (kGames[i].version == version) counts[i]++;
    }
    int best = -1;
    for (int i = 0; i < kGameCount; i++)
        if (counts[i] && (best < 0 || counts[i] > counts[best])) best = i;
    return best < 0 ? NULL : &kGames[best];
}

static BOOL isNX1Folder(NSString *folder) {
    for (NSString *path in children(folder)) {
        NSString *name = path.lastPathComponent.lowercaseString;
        if ([name hasPrefix:@"mp_nx_"] && hasExtension(name, @[@"ff", @"ffm"])) return YES;
    }
    return NO;
}

// Sorts what the player picked into game folders and an NX1 folder: a pick
// is a game's own folder, NX1's folder, or a folder holding those (one or
// two levels down, as `nx1_game_files/NX1`).
// CoD Online maps the game cannot read yet (asset_transport's
// codol::UNREADABLE_MP_MAPS): left out of the list.
static BOOL codOnlineUnreadable(NSString *stem) {
    return [@[] containsObject:stem];
}

// A CoD Online install: its client beside client_shipRetail. Kept in the
// games list as "codol" (not one of kGames: listed after them).
static BOOL isCodOnlineFolder(NSString *folder) {
    return [NSFileManager.defaultManager fileExistsAtPath:[folder stringByAppendingPathComponent:@"codoMP_client_shipRetail.exe"]]
        && isDir([folder stringByAppendingPathComponent:@"client_shipRetail"]);
}

static void classifyPicks(NSArray<NSString *> *picks, NSMutableDictionary *games, NSString **nx1) {
    NSMutableArray *queue = [NSMutableArray array];
    for (NSString *pick in picks) [queue addObject:@[pick.stringByStandardizingPath, @0]];
    while (queue.count) {
        NSArray *item = queue.firstObject;
        [queue removeObjectAtIndex:0];
        NSString *path = item[0];
        int depth = [item[1] intValue];
        if (!isDir(path)) continue;
        if (isCodOnlineFolder(path)) {
            if (!games[@"codol"]) games[@"codol"] = path;
            continue;
        }
        const GameKind *game = identifyGame(path);
        if (game) {
            if (!games[@(game->key)]) games[@(game->key)] = path;
            continue;
        }
        if (isNX1Folder(path)) {
            if (nx1 && !*nx1) *nx1 = path;
            continue;
        }
        if (depth < 2)
            for (NSString *child in children(path))
                if (isDir(child)) [queue addObject:@[child, @(depth + 1)]];
    }
}

// Steam libraries on this Mac (and in CrossOver bottles), where a player who
// owns the games on Steam already has them.
static NSArray<NSString *> *steamFolders(void) {
    NSString *support = [NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support"];
    NSMutableArray *commons = [NSMutableArray arrayWithObject:
        [support stringByAppendingPathComponent:@"Steam/steamapps/common"]];
    for (NSString *bottle in children([support stringByAppendingPathComponent:@"CrossOver/Bottles"]))
        [commons addObject:[bottle stringByAppendingPathComponent:@"drive_c/Program Files (x86)/Steam/steamapps/common"]];
    NSMutableArray *found = [NSMutableArray array];
    for (NSString *common in commons)
        for (NSString *title in children(common))
            if ([title.lastPathComponent hasPrefix:@"Call of Duty"] && isDir([title stringByAppendingPathComponent:@"zone"]))
                [found addObject:title];
    return found;
}

static NSString *formatSize(unsigned long long bytes) {
    return [NSByteCountFormatter stringFromByteCount:(long long)bytes countStyle:NSByteCountFormatterCountStyleFile];
}

static unsigned long long folderSize(NSString *folder) {
    unsigned long long total = 0;
    NSURL *url = [NSURL fileURLWithPath:folder].URLByResolvingSymlinksInPath;
    NSDirectoryEnumerator *walk = [NSFileManager.defaultManager enumeratorAtURL:url
        includingPropertiesForKeys:@[NSURLTotalFileAllocatedSizeKey] options:0 errorHandler:nil];
    for (NSURL *file in walk) {
        NSNumber *size = nil;
        [file getResourceValue:&size forKey:NSURLTotalFileAllocatedSizeKey error:nil];
        total += size.unsignedLongLongValue;
    }
    return total;
}

// ---------------------------------------------------------------------------
// Environment and files

static NSDictionary<NSString *, NSString *> *readDotenv(NSString *path) {
    NSMutableDictionary *env = [NSMutableDictionary dictionary];
    NSString *text = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
    for (NSString *raw in [text componentsSeparatedByString:@"\n"]) {
        NSString *line = [raw stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        NSRange eq = [line rangeOfString:@"="];
        if (!line.length || [line hasPrefix:@"#"] || eq.location == NSNotFound) continue;
        NSString *key = [[line substringToIndex:eq.location] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        if ([key hasPrefix:@"export "]) key = [[key substringFromIndex:7] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        NSString *value = [[line substringFromIndex:eq.location + 1] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        value = [value stringByTrimmingCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"\""]];
        // Settings were IW4L_* before they were JMOD_*; an old .env still counts.
        if ([key hasPrefix:@"IW4L_"]) {
            key = [@"JMOD_" stringByAppendingString:[key substringFromIndex:5]];
            if (env[key]) continue;
        }
        env[key] = value;
    }
    return env;
}

static NSString *mtimeText(NSString *path) {
    NSDate *date = [NSFileManager.defaultManager attributesOfItemAtPath:path error:nil].fileModificationDate;
    if (!date) return nil;
    NSDateFormatter *format = [NSDateFormatter new];
    format.dateFormat = @"EEE d MMM yyyy, HH:mm";
    return [format stringFromDate:date];
}

// settings.cfg as ordered lines; only the `key=value` lines shown in the
// dialog are changed, binds and everything else stay as they are.
@interface SettingsFile : NSObject
@property NSString *path;
@property NSMutableArray<NSString *> *lines;
@end

@implementation SettingsFile
- (instancetype)initWithPath:(NSString *)path {
    if ((self = [super init])) {
        _path = path;
        NSString *text = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
        _lines = text ? [[text componentsSeparatedByString:@"\n"] mutableCopy] : [@[@"// IW4L user settings v4"] mutableCopy];
        while (_lines.count && ![_lines.lastObject length]) [_lines removeLastObject];
    }
    return self;
}
- (NSString *)get:(NSString *)key fallback:(NSString *)fallback {
    NSString *prefix = [key stringByAppendingString:@"="];
    for (NSString *line in self.lines)
        if ([line hasPrefix:prefix]) return [line substringFromIndex:prefix.length];
    return fallback;
}
- (void)set:(NSString *)key value:(NSString *)value {
    NSString *prefix = [key stringByAppendingString:@"="];
    NSString *line = [prefix stringByAppendingString:value];
    for (NSUInteger i = 0; i < self.lines.count; i++)
        if ([self.lines[i] hasPrefix:prefix]) { self.lines[i] = line; return; }
    // New keys go before the binds so the file keeps its shape.
    NSUInteger at = self.lines.count;
    for (NSUInteger i = 0; i < self.lines.count; i++)
        if ([self.lines[i] hasPrefix:@"unbindall"] || [self.lines[i] hasPrefix:@"bind "]) { at = i; break; }
    [self.lines insertObject:line atIndex:at];
}
- (BOOL)save:(NSError **)error {
    NSFileManager *files = NSFileManager.defaultManager;
    [files createDirectoryAtPath:self.path.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:nil];
    NSString *backup = [self.path stringByAppendingString:@".launcher-backup"];
    if ([files fileExistsAtPath:self.path] && ![files fileExistsAtPath:backup])
        [files copyItemAtPath:self.path toPath:backup error:nil];
    NSString *text = [[self.lines componentsJoinedByString:@"\n"] stringByAppendingString:@"\n"];
    return [text writeToFile:self.path atomically:YES encoding:NSUTF8StringEncoding error:error];
}
@end

// ---------------------------------------------------------------------------
// Where this app really is. An app opened from a download that still has
// its quarantine flag runs from a random read-only copy (App Translocation);
// Security.framework can name the original.
static NSString *originalBundlePath(void) {
    NSURL *url = NSBundle.mainBundle.bundleURL;
    void *security = dlopen("/System/Library/Frameworks/Security.framework/Security", RTLD_LAZY);
    Boolean (*isTranslocated)(CFURLRef, bool *, CFErrorRef *) = security ? dlsym(security, "SecTranslocateIsTranslocatedURL") : NULL;
    CFURLRef (*original)(CFURLRef, CFErrorRef *) = security ? dlsym(security, "SecTranslocateCreateOriginalPathForURL") : NULL;
    bool translocated = false;
    if (isTranslocated && original && isTranslocated((__bridge CFURLRef)url, &translocated, NULL) && translocated) {
        CFURLRef real = original((__bridge CFURLRef)url, NULL);
        if (real) return ((__bridge_transfer NSURL *)real).path;
    }
    return url.path;
}

// The app: where things are, and what was chosen last time

@interface App : NSObject
@property BOOL fw;
@property BOOL codol;              // CoD Online.app
@property BOOL zombies;            // Call of Duty Zombies.app: its own engine (zombies/)
@property NSString *name;          // "jmod" / "Future Warfare" / "CoD Online"
@property NSString *support;       // ~/Library/Application Support/<name> (Public Alpha 1's place)
@property NSString *jmod;          // the jmod folder: beside the apps (dev: the checkout)
@property NSString *root;          // the game's working folder (jmod, or jmod/Future Warfare)
@property NSString *maps;          // players' maps: jmod/Maps
@property NSString *game;          // the game executable
@property NSString *master;        // jmod-master beside it
@property NSString *configPath;
@property NSMutableDictionary *config;  // games{key:path}, nx1, prefs{}
@property NSDictionary *dotenv;    // the dev checkout's .env, if any
@property BOOL movedOld;           // an older install's files were moved in at this start
@end

@implementation App
- (instancetype)init {
    if ((self = [super init])) {
        NSBundle *bundle = NSBundle.mainBundle;
        NSString *edition = [bundle objectForInfoDictionaryKey:@"JmodEdition"];
        _fw = [edition isEqual:@"fw"];
        _codol = [edition isEqual:@"codol"];
        _zombies = [edition isEqual:@"zombies"];
        _name = _fw ? @"Future Warfare" : _codol ? @"CoD Online" : _zombies ? @"Call of Duty Zombies" : @"jmod";
        // JMOD_SUPPORT_DIR: a scratch folder in place of Application Support (tests).
        NSString *scratch = NSProcessInfo.processInfo.environment[@"JMOD_SUPPORT_DIR"];
        _support = scratch.length ? [scratch stringByAppendingPathComponent:_name]
            : [[NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support"] stringByAppendingPathComponent:_name];
        NSString *root = [bundle objectForInfoDictionaryKey:@"JmodRoot"];
        BOOL dev = root.length > 0;
        _jmod = dev ? root.stringByExpandingTildeInPath : [self jmodFolder];
        // Future Warfare and CoD Online keep their own settings, logs and data
        // in a folder of their own inside the jmod folder; maps are shared.
        _root = (_fw || _codol) && !dev ? [_jmod stringByAppendingPathComponent:_name] : _jmod;
        NSString *customMaps = NSProcessInfo.processInfo.environment[@"JMOD_MAPS_DIR"];
        _maps = customMaps.length ? customMaps.stringByExpandingTildeInPath : [_jmod stringByAppendingPathComponent:@"Maps"];
        NSString *game = [bundle objectForInfoDictionaryKey:@"JmodGame"];
        _game = game.length ? game.stringByExpandingTildeInPath : [bundle.executablePath.stringByDeletingLastPathComponent stringByAppendingPathComponent:_zombies ? @"jmod-zombies" : @"jmod-game"];
        _master = [_game.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"jmod-master"];
        _configPath = [[_root stringByAppendingPathComponent:@"Settings"] stringByAppendingPathComponent:@"launcher.plist"];
        _dotenv = readDotenv([_root stringByAppendingPathComponent:@".env"]);
        [self moveOldInstall];
        NSDictionary *saved = [NSDictionary dictionaryWithContentsOfFile:_configPath];
        _config = saved ? [saved mutableCopy] : [NSMutableDictionary dictionary];
        _config[@"games"] = [(_config[@"games"] ?: @{}) mutableCopy];
        _config[@"prefs"] = [(_config[@"prefs"] ?: @{}) mutableCopy];
        if (!saved) [self seed];
        [self seedArtifacts];
    }
    return self;
}

// The jmod folder holds the apps and everything a player keeps: Maps,
// Screenshots, Logs, Settings and Data (crates/app/diag/src/home.rs). An app
// copied loose into Applications uses Applications/jmod; a folder it cannot
// write to, Application Support.
- (NSString *)jmodFolder {
    NSString *folder = originalBundlePath().stringByDeletingLastPathComponent;
    if ([folder.lastPathComponent isEqual:@"Applications"])
        folder = [folder stringByAppendingPathComponent:@"jmod"];
    NSFileManager *files = NSFileManager.defaultManager;
    [files createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
    if ([files isWritableFileAtPath:folder]) return folder;
    return self.support;
}

// Public Alpha 1 kept the launcher's choices and an iw4l-artifacts folder in
// Application Support (a dev build: iw4l-artifacts in the checkout), and the
// game settings in ~/.config/iw4l. The game sorts the old folder into the jmod
// folder's layout (jmod-game --migrate-home), so this launcher finds its LAN
// keys and logs where they now are.
- (void)moveOldInstall {
    if (self.zombies) return;  // never had one, and its game takes no --migrate-home
    NSFileManager *files = NSFileManager.defaultManager;
    // A dev build only ever copies from Application Support: an installed
    // release may still be using it.
    BOOL dev = [[NSBundle.mainBundle objectForInfoDictionaryKey:@"JmodRoot"] length] > 0;
    NSString *oldPlist = [self.support stringByAppendingPathComponent:@"launcher.plist"];
    if (![oldPlist isEqual:self.configPath] && [files fileExistsAtPath:oldPlist] && ![files fileExistsAtPath:self.configPath]) {
        [files createDirectoryAtPath:self.configPath.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:nil];
        if (dev) [files copyItemAtPath:oldPlist toPath:self.configPath error:nil];
        else [files moveItemAtPath:oldPlist toPath:self.configPath error:nil];
        self.movedOld = YES;
    }
    NSString *old = [self.support stringByAppendingPathComponent:@"iw4l-artifacts"];
    if (dev || !isDir(old)) old = [self.root stringByAppendingPathComponent:@"iw4l-artifacts"];
    NSString *oldSettings = [NSHomeDirectory() stringByAppendingPathComponent:
        self.fw ? @".config/iw4l/future-warfare-settings.cfg" : @".config/iw4l/settings.cfg"];
    BOOL settings = [files fileExistsAtPath:oldSettings] && ![files fileExistsAtPath:self.settingsPath];
    if ((!isDir(old) && !settings) || ![files isExecutableFileAtPath:self.game]) return;
    [files createDirectoryAtPath:self.root withIntermediateDirectories:YES attributes:nil error:nil];
    NSTask *task = [NSTask new];
    task.executableURL = [NSURL fileURLWithPath:self.game];
    task.arguments = @[@"--migrate-home", old];
    task.currentDirectoryURL = [NSURL fileURLWithPath:self.root];
    NSMutableDictionary *env = [NSProcessInfo.processInfo.environment mutableCopy];
    env[@"JMOD_MAPS_DIR"] = self.maps;
    if (self.fw) env[@"JMOD_EDITION"] = @"fw";
    if (self.codol) env[@"JMOD_EDITION"] = @"codol";
    task.environment = env;
    if ([task launchAndReturnError:nil]) {
        [task waitUntilExit];
        self.movedOld = YES;
    }
}

// A release bundle carries jmod's own defaults: the starter Sandbox maps in
// Contents/Resources/Maps, anything else in Contents/Resources/Data. Each file is copied into the working
// folder once, only when it is missing there, so players' edits are kept.
- (void)seedArtifacts {
    [self seedFrom:[NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"Data"]
                to:[self.root stringByAppendingPathComponent:@"Data"]];
    [self seedFrom:[NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"Maps"] to:self.maps];
}
- (void)seedFrom:(NSString *)from to:(NSString *)to {
    if (!isDir(from)) return;
    NSFileManager *files = NSFileManager.defaultManager;
    NSDirectoryEnumerator *walk = [files enumeratorAtPath:from];
    for (NSString *rel in walk) {
        if (![walk.fileAttributes.fileType isEqual:NSFileTypeRegular]) continue;
        NSString *dest = [to stringByAppendingPathComponent:rel];
        if ([files fileExistsAtPath:dest]) continue;
        [files createDirectoryAtPath:dest.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:nil];
        [files copyItemAtPath:[from stringByAppendingPathComponent:rel] toPath:dest error:nil];
    }
}

- (NSMutableDictionary *)games { return self.config[@"games"]; }
- (NSMutableDictionary *)prefs { return self.config[@"prefs"]; }
- (NSString *)nx1 { return self.config[@"nx1"]; }

// A first run that can find the games without asking: the other edition's
// choices, or a dev checkout's .env.
- (void)seed {
    // jmod's Settings, or Future Warfare's inside the jmod folder; else the
    // other edition's old Application Support (a JMOD_SUPPORT_DIR test stays inside it).
    NSString *otherRoot = self.fw || self.codol ? self.jmod : [self.jmod stringByAppendingPathComponent:@"Future Warfare"];
    NSString *other = [[otherRoot stringByAppendingPathComponent:@"Settings"] stringByAppendingPathComponent:@"launcher.plist"];
    NSDictionary *theirs = [NSDictionary dictionaryWithContentsOfFile:other] ?: [NSDictionary dictionaryWithContentsOfFile:
        [[self.support.stringByDeletingLastPathComponent stringByAppendingPathComponent:self.fw ? @"jmod" : @"Future Warfare"]
            stringByAppendingPathComponent:@"launcher.plist"]];
    NSMutableDictionary *games = [NSMutableDictionary dictionary];
    NSString *nx1 = nil;
    for (NSString *key in theirs[@"games"]) if (isDir(theirs[@"games"][key])) games[key] = theirs[@"games"][key];
    if (isDir(theirs[@"nx1"])) nx1 = theirs[@"nx1"];
    NSMutableArray *picks = [NSMutableArray array];
    if (self.dotenv[@"JMOD_GAMES"]) [picks addObject:self.dotenv[@"JMOD_GAMES"]];
    if (self.dotenv[@"JMOD_NX1_ASSETS"]) [picks addObject:self.dotenv[@"JMOD_NX1_ASSETS"]];
    if (picks.count) classifyPicks(picks, games, &nx1);
    [self.games addEntriesFromDictionary:games];
    if (nx1) self.config[@"nx1"] = nx1;
    // The old Python launcher's last choices.
    NSString *old = [NSHomeDirectory() stringByAppendingPathComponent:self.fw ? @".config/iw4l/fw-launcher.json" : @".config/iw4l/launcher.json"];
    NSData *data = [NSData dataWithContentsOfFile:old];
    NSDictionary *json = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
    if ([json isKindOfClass:NSDictionary.class]) {
        for (NSString *key in @[@"start", @"map", @"mode", @"bots", @"lan", @"lan_addr"])
            if (json[key]) self.prefs[key] = json[key];
    }
}

- (BOOL)ready {
    for (NSString *key in self.games.allKeys)
        if (!isDir(self.games[key])) [self.games removeObjectForKey:key];
    if (self.nx1 && !isDir(self.nx1)) [self.config removeObjectForKey:@"nx1"];
    // CoD Online's install is often beside the other games: look there before asking.
    if (self.codol && !self.games[@"codol"]) {
        NSMutableArray *picks = [NSMutableArray array];
        if (self.games[@"mw2"]) [picks addObject:[self.games[@"mw2"] stringByDeletingLastPathComponent]];
        if (self.dotenv[@"JMOD_GAMES"]) [picks addObject:self.dotenv[@"JMOD_GAMES"]];
        NSMutableDictionary *found = [NSMutableDictionary dictionary];
        classifyPicks(picks, found, NULL);
        if (found[@"codol"]) {
            self.games[@"codol"] = found[@"codol"];
            [self save];
        }
    }
    if (self.zombies) return self.games[@"bo1"] != nil;
    return self.games[@"mw2"] && (!self.fw || self.nx1) && (!self.codol || self.games[@"codol"]);
}

// Future Warfare and CoD Online: one game's maps, no Sandbox or Games list.
- (BOOL)oneGame { return self.fw || self.codol || self.zombies; }

- (void)save {
    [NSFileManager.defaultManager createDirectoryAtPath:self.configPath.stringByDeletingLastPathComponent withIntermediateDirectories:YES attributes:nil error:nil];
    [self.config writeToFile:self.configPath atomically:YES];
}

- (NSString *)settingsPath {
    NSString *custom = NSProcessInfo.processInfo.environment[@"JMOD_SETTINGS_PATH"];
    return custom.length ? custom : [self.root stringByAppendingPathComponent:@"Settings/settings.cfg"];
}

// Zombies keeps settings of its own. Before its first start there are none:
// the dialog then shows jmod's, and what is chosen goes in a copy of them,
// which the game takes over (zombies/crates/launcher/src/jmod_settings.rs).
- (NSString *)zombiesSettings { return [self.root stringByAppendingPathComponent:@"Settings/Zombies/settings.cfg"]; }
- (NSString *)zombiesFirstSettings { return [self.root stringByAppendingPathComponent:@"Settings/Zombies/first-start.cfg"]; }
- (SettingsFile *)launcherSettings {
    if (!self.zombies) return [[SettingsFile alloc] initWithPath:self.settingsPath];
    if ([NSFileManager.defaultManager fileExistsAtPath:self.zombiesSettings])
        return [[SettingsFile alloc] initWithPath:self.zombiesSettings];
    SettingsFile *first = [[SettingsFile alloc] initWithPath:self.settingsPath];
    first.path = self.zombiesFirstSettings;
    return first;
}

- (NSString *)artifacts { return [self.root stringByAppendingPathComponent:@"Data"]; }
- (NSString *)logs { return [self.root stringByAppendingPathComponent:@"Logs"]; }
- (NSString *)lanDir { return [self.root stringByAppendingPathComponent:@"Settings/LAN/ca"]; }

// The games folder the game is given (JMOD_GAMES) and the folder names of
// the games switched off in it (JMOD_SKIP_GAMES). When every game sits in
// one folder that folder is used as it is; otherwise a folder of links to
// each game's own folder is made, so Steam installs can stay where they are.
- (NSString *)gamesRootSkipping:(NSArray<NSString *> *)off skip:(NSArray<NSString *> **)skip {
    NSMutableSet *parents = [NSMutableSet set];
    for (NSString *key in self.games) [parents addObject:[self.games[key] stringByDeletingLastPathComponent]];
    NSMutableArray *names = [NSMutableArray array];
    if (parents.count == 1) {
        for (NSString *key in off) if (self.games[key]) [names addObject:[self.games[key] lastPathComponent]];
        *skip = names;
        return parents.anyObject;
    }
    NSFileManager *files = NSFileManager.defaultManager;
    NSString *links = [self.artifacts stringByAppendingPathComponent:@"games"];
    [files createDirectoryAtPath:links withIntermediateDirectories:YES attributes:nil error:nil];
    for (NSString *path in children(links))
        if ([[files attributesOfItemAtPath:path error:nil].fileType isEqual:NSFileTypeSymbolicLink])
            [files removeItemAtPath:path error:nil];
    for (NSString *key in self.games) {
        NSString *name = [key stringByAppendingString:@"_game_files"];
        [files createSymbolicLinkAtPath:[links stringByAppendingPathComponent:name] withDestinationPath:self.games[key] error:nil];
        if ([off containsObject:key]) [names addObject:name];
    }
    *skip = names;
    return links;
}

- (NSString *)ffmpeg {
    NSArray *candidates = @[
        [NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"ffmpeg"],
        [self.root stringByAppendingPathComponent:@"context/externals/ffmpeg-intel/ffmpeg-macos-x86_64-v7.1"],
        @"/opt/homebrew/bin/ffmpeg", @"/usr/local/bin/ffmpeg"];
    for (NSString *path in candidates)
        if ([NSFileManager.defaultManager isExecutableFileAtPath:path]) return path;
    return nil;
}
@end

// ---------------------------------------------------------------------------
// LAN play: the host runs jmod-master on this Mac; every game connects to it.
// The master's certificate names the fixed label iw4l-prod, never an
// address. The master answers LAN discovery (--lan-ca), so joiners' FIND
// LOBBIES lists it and trusts ca.pem after the player compares its pairing
// code with the host's lobby. Typing an address and choosing ca.pem by hand
// still works.

static NSString *lanAddress(void) {
    struct ifaddrs *list = NULL;
    NSString *best = nil;
    if (getifaddrs(&list) == 0) {
        for (struct ifaddrs *it = list; it; it = it->ifa_next) {
            if (!it->ifa_addr || it->ifa_addr->sa_family != AF_INET) continue;
            if ((it->ifa_flags & IFF_LOOPBACK) || !(it->ifa_flags & IFF_UP)) continue;
            char text[INET_ADDRSTRLEN];
            inet_ntop(AF_INET, &((struct sockaddr_in *)it->ifa_addr)->sin_addr, text, sizeof text);
            NSString *address = @(text);
            if ([address hasPrefix:@"169.254."]) continue;
            // Wi-Fi / Ethernet (en*) before VPNs and bridges.
            if (!best || strncmp(it->ifa_name, "en", 2) == 0) best = address;
            if (strncmp(it->ifa_name, "en", 2) == 0) break;
        }
        freeifaddrs(list);
    }
    return best ?: @"127.0.0.1";
}

static BOOL masterRunning(void) {
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd < 0) return NO;
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_port = htons(kLanPort), .sin_addr.s_addr = htonl(INADDR_ANY)};
    BOOL taken = bind(fd, (struct sockaddr *)&addr, sizeof addr) != 0;
    close(fd);
    return taken;
}

static BOOL runOpenssl(NSString *dir, NSArray *args, NSString **error) {
    NSTask *task = [NSTask new];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/bin/openssl"];
    task.arguments = args;
    task.currentDirectoryURL = [NSURL fileURLWithPath:dir];
    task.standardOutput = NSFileHandle.fileHandleWithNullDevice;
    NSPipe *err = [NSPipe pipe];
    task.standardError = err;
    NSError *launchError = nil;
    if (![task launchAndReturnError:&launchError]) { *error = launchError.localizedDescription; return NO; }
    NSData *output = [err.fileHandleForReading readDataToEndOfFile];
    [task waitUntilExit];
    if (task.terminationStatus != 0) {
        *error = [[NSString alloc] initWithData:output encoding:NSUTF8StringEncoding];
        return NO;
    }
    return YES;
}

// The LAN CA and the master's certificate, made once.
static BOOL ensureCerts(NSString *dir, NSString **error) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSArray *names = @[@"ca.key", @"ca.pem", @"server.key", @"server.pem"];
    int have = 0;
    for (NSString *name in names) have += [files fileExistsAtPath:[dir stringByAppendingPathComponent:name]];
    if (have == 4) return YES;
    if (have) { *error = [NSString stringWithFormat:@"%@ holds only some of its keys. Move it aside to make new ones.", dir]; return NO; }
    [files createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions: @0700} error:nil];
    [@"basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n"
     "extendedKeyUsage=serverAuth\nsubjectAltName=DNS:iw4l-prod,DNS:iw4l-dev\n"
        writeToFile:[dir stringByAppendingPathComponent:@"server.ext"] atomically:YES encoding:NSUTF8StringEncoding error:nil];
    NSArray *steps = @[
        @[@"genpkey", @"-algorithm", @"RSA", @"-pkeyopt", @"rsa_keygen_bits:3072", @"-out", @"ca.key"],
        @[@"req", @"-x509", @"-new", @"-sha256", @"-days", @"3650", @"-key", @"ca.key", @"-out", @"ca.pem", @"-subj", @"/CN=jmod LAN CA"],
        @[@"genpkey", @"-algorithm", @"RSA", @"-pkeyopt", @"rsa_keygen_bits:3072", @"-out", @"server.key"],
        @[@"req", @"-new", @"-key", @"server.key", @"-out", @"server.csr", @"-subj", @"/CN=iw4l-prod"],
        @[@"x509", @"-req", @"-sha256", @"-days", @"825", @"-in", @"server.csr", @"-CA", @"ca.pem", @"-CAkey", @"ca.key",
          @"-CAserial", @"ca.srl", @"-CAcreateserial", @"-extfile", @"server.ext", @"-out", @"server.pem"]];
    for (NSArray *step in steps)
        if (!runOpenssl(dir, step, error)) return NO;
    for (NSString *leftover in @[@"server.csr", @"server.ext"])
        [files removeItemAtPath:[dir stringByAppendingPathComponent:leftover] error:nil];
    for (NSString *key in @[@"ca.key", @"server.key"])
        [files setAttributes:@{NSFilePosixPermissions: @0600} ofItemAtPath:[dir stringByAppendingPathComponent:key] error:nil];
    return YES;
}

static char **cStrings(NSArray<NSString *> *strings) {
    char **out = calloc(strings.count + 1, sizeof(char *));
    for (NSUInteger i = 0; i < strings.count; i++) out[i] = strdup(strings[i].UTF8String);
    return out;
}

// Starts the master in a small helper process that stops it once the game
// (which holds the other end of a pipe) has quit.
static BOOL startMaster(App *app, NSString **error) {
    if (masterRunning()) return YES;
    if (![NSFileManager.defaultManager isExecutableFileAtPath:app.master]) {
        *error = [NSString stringWithFormat:@"LAN hosting needs %@.", app.master];
        return NO;
    }
    if (!ensureCerts(app.lanDir, error)) return NO;
    [NSFileManager.defaultManager createDirectoryAtPath:app.logs withIntermediateDirectories:YES attributes:nil error:nil];
    char **argv = cStrings(@[app.master, @"serve", @"--bind", [NSString stringWithFormat:@"0.0.0.0:%d", kLanPort],
                             @"--cert", [app.lanDir stringByAppendingPathComponent:@"server.pem"],
                             @"--key", [app.lanDir stringByAppendingPathComponent:@"server.key"],
                             @"--lan-ca", [app.lanDir stringByAppendingPathComponent:@"ca.pem"]]);
    const char *log = strdup([app.logs stringByAppendingPathComponent:@"lan-master.log"].fileSystemRepresentation);
    const char *cwd = strdup(app.root.fileSystemRepresentation);
    int link[2];
    if (pipe(link) != 0) { *error = @(strerror(errno)); return NO; }
    // Everything that allocates is done before fork: the child only makes
    // system calls.
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, log, O_WRONLY | O_CREAT | O_APPEND, 0644);
    posix_spawn_file_actions_adddup2(&actions, STDOUT_FILENO, STDERR_FILENO);
    posix_spawn_file_actions_addopen(&actions, STDIN_FILENO, "/dev/null", O_RDONLY, 0);
    posix_spawn_file_actions_addclose(&actions, link[0]);
    pid_t helper = fork();
    if (helper < 0) { *error = @(strerror(errno)); return NO; }
    if (helper == 0) {
        close(link[1]);
        setsid();
        if (chdir(cwd) != 0) _exit(1);
        pid_t master;
        if (posix_spawn(&master, argv[0], &actions, NULL, argv, environ) != 0) _exit(1);
        // Blocks until the game, which holds the pipe's other end, is gone.
        char byte;
        ssize_t got;
        do { got = read(link[0], &byte, 1); } while (got < 0 && errno == EINTR);
        kill(master, SIGTERM);
        waitpid(master, NULL, 0);
        _exit(0);
    }
    posix_spawn_file_actions_destroy(&actions);
    close(link[0]);  // link[1] stays open through execv: the game holds it.
    return YES;
}

// ---------------------------------------------------------------------------
// The dialog

@interface FlippedView : NSView
@end
@implementation FlippedView
- (BOOL)isFlipped { return YES; }
@end

static NSTextField *makeLabel(NSString *text, CGFloat size, BOOL secondary) {
    NSTextField *label = [NSTextField wrappingLabelWithString:text];
    label.font = [NSFont systemFontOfSize:size];
    if (secondary) label.textColor = NSColor.secondaryLabelColor;
    label.selectable = NO;
    return label;
}

static NSString *mapTitle(NSString *stem) {
    stem = [stem hasPrefix:@"mp_"] ? [stem substringFromIndex:3] : stem;
    NSMutableArray *words = [NSMutableArray array];
    for (NSString *word in [stem componentsSeparatedByString:@"_"])
        if (word.length) [words addObject:word.length <= 2 ? word.uppercaseString : word.capitalizedString];
    return [words componentsJoinedByString:@" "];
}

static NSString *const kNX1Names[][2] = {
    {@"asylum_2", @"Asylum"}, {@"bom", @"BOM"}, {@"deadzone", @"DeadZone"}, {@"leg_crash", @"Legacy Crash"},
    {@"leg_over", @"Legacy Overgrown"}, {@"leg_term", @"Legacy Terminal"}, {@"lockdown_v2", @"Lockdown v2"},
    {@"ugvcontact", @"UGV Contact"}, {@"ugvhh", @"UGV Hithard"}, {@"ugvsand", @"UGV Sandstorm"}};

/// Black Ops' zombies maps, as Zombies' own main menu lists them.
static NSString *const kZombiesMaps[][2] = {
    {@"zombie_theater", @"Kino der Toten"}, {@"zombie_pentagon", @"“Five”"},
    {@"zombie_cod5_prototype", @"Nacht der Untoten"}, {@"zombie_cod5_asylum", @"Verrückt"},
    {@"zombie_cod5_sumpf", @"Shi No Numa"}, {@"zombie_cod5_factory", @"Der Riese"},
    {@"zombie_cosmodrome", @"Ascension"}, {@"zombie_coast", @"Call of the Dead"},
    {@"zombie_temple", @"Shangri-La"}, {@"zombie_moon", @"Moon"}};

static NSString *nx1Title(NSString *stem) {
    for (size_t i = 0; i < sizeof kNX1Names / sizeof kNX1Names[0]; i++)
        if ([stem isEqualToString:kNX1Names[i][0]]) return kNX1Names[i][1];
    return mapTitle(stem);
}

@interface Launcher : NSObject
@property App *app;
@property SettingsFile *settings;
@property NSAlert *alert;
@property FlippedView *view;
@property CGFloat y;
@property NSPopUpButton *start, *map, *mode, *bots, *lan, *display, *monitor, *resolution, *hud;
/// The chosen map's picture (taken in the map editor), when it has one.
@property NSImageView *mapPicture;
@property NSButton *mapAction, *originalMap;
@property NSTextField *address, *lanNote, *playerName;
@property NSButton *vsync;
@property NSMutableDictionary<NSString *, NSButton *> *gameBoxes;
/// The start the mode popup was last showing for: a Sandbox map keeps its own
/// mode choice (Sandbox unless the map has objectives to play).
@property NSString *modeStart;
@property NSMutableDictionary<NSString *, NSTextField *> *gameSizes;
@property NSTextField *builtNote;
@property NSButton *releaseButton;
@property NSString *releaseURL;
@end

@implementation Launcher

- (NSArray *)startChoices {
    if (self.app.codol || self.app.zombies) return @[@"Main menu", @"Map"];
    return self.app.fw ? @[@"Main menu", @"Map", @"Map editor"] : @[@"Main menu", @"Sandbox", @"Multiplayer map", @"Map editor", @"Minecraft"];
}
- (NSArray *)modes {
    return self.app.oneGame ? @[@[@"Free-for-all", @"dm"], @[@"Team Deathmatch", @"war"], @[@"Domination", @"dom"],
                           @[@"Demolition", @"dd"]]
                       : @[@[@"Free-for-all", @"dm"], @[@"Team Deathmatch", @"war"], @[@"Domination", @"dom"], @[@"Demolition", @"dd"], @[@"Search and Destroy", @"sd"], @[@"Capture the Flag", @"ctf"], @[@"Headquarters", @"koth"], @[@"Gun Game", @"gun"], @[@"Sandbox", @"sandbox"]];
}

- (NSArray<NSString *> *)gamesOff {
    NSMutableArray *off = [NSMutableArray array];
    for (NSString *key in self.gameBoxes)
        if (![key isEqual:@"mw2"] && self.gameBoxes[key].state != NSControlStateValueOn) [off addObject:key];
    return off;
}

// --- layout helpers (top-down) ---
static const CGFloat kWidth = 440, kLabelWidth = 100, kControlX = 108;

- (void)rowLabel:(NSString *)text {
    NSTextField *label = [NSTextField labelWithString:text];
    label.alignment = NSTextAlignmentRight;
    label.frame = NSMakeRect(0, self.y + 4, kLabelWidth, 17);
    [self.view addSubview:label];
}
- (NSPopUpButton *)popupRow:(NSString *)label items:(NSArray *)items width:(CGFloat)width action:(SEL)action {
    [self rowLabel:label];
    NSPopUpButton *popup = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(kControlX, self.y, width, 25) pullsDown:NO];
    [popup addItemsWithTitles:items];
    if (action) { popup.target = self; popup.action = action; }
    [self.view addSubview:popup];
    self.y += 30;
    return popup;
}
- (NSTextField *)note:(NSString *)text x:(CGFloat)x {
    NSTextField *note = makeLabel(text, 11, YES);
    note.preferredMaxLayoutWidth = kWidth - x;
    NSSize size = [note.cell cellSizeForBounds:NSMakeRect(0, 0, kWidth - x, 400)];
    note.frame = NSMakeRect(x, self.y, kWidth - x, ceil(size.height));
    [self.view addSubview:note];
    self.y += ceil(size.height) + 6;
    return note;
}
- (void)separator {
    self.y += 4;
    NSBox *line = [[NSBox alloc] initWithFrame:NSMakeRect(0, self.y, kWidth, 1)];
    line.boxType = NSBoxSeparator;
    [self.view addSubview:line];
    self.y += 10;
}
- (void)section:(NSString *)title {
    NSTextField *label = [NSTextField labelWithString:title];
    label.font = [NSFont boldSystemFontOfSize:NSFont.systemFontSize];
    label.frame = NSMakeRect(0, self.y, kWidth, 17);
    [self.view addSubview:label];
    self.y += 22;
}
static void selectTitle(NSPopUpButton *popup, NSString *title) {
    if (title && [popup itemWithTitle:title]) [popup selectItemWithTitle:title];
}
static void selectObject(NSPopUpButton *popup, id object) {
    NSInteger index = object ? [popup indexOfItemWithRepresentedObject:object] : -1;
    if (index >= 0) [popup selectItemAtIndex:index];
}

// --- maps ---
- (NSArray<NSString *> *)sandboxMaps {
    NSMutableArray *names = [NSMutableArray array];
    for (NSString *path in children(self.app.maps))
        if ([path.pathExtension isEqual:@"json"])
            [names addObject:path.lastPathComponent.stringByDeletingPathExtension];
    if (![names containsObject:@"flatgrass"]) [names insertObject:@"flatgrass" atIndex:0];
    return names;
}
// Maps/Edits/<zone>.json: the map editor's changes to a game's own map.
- (NSSet<NSString *> *)editedMaps {
    NSMutableSet *maps = [NSMutableSet set];
    for (NSString *path in children([self.app.maps stringByAppendingPathComponent:@"Edits"]))
        if ([path.pathExtension isEqual:@"json"])
            [maps addObject:path.lastPathComponent.stringByDeletingPathExtension];
    return maps;
}
- (NSArray<NSString *> *)nx1Stems {
    NSMutableArray *stems = [NSMutableArray array];
    for (NSString *path in children(self.app.nx1)) {
        NSString *name = path.lastPathComponent;
        if (![name hasPrefix:@"mp_nx_"] || !hasExtension(name, @[@"ff", @"ffm"])) continue;
        NSString *stem = [[name componentsSeparatedByString:@"."][0] substringFromIndex:6];
        if (![stem hasSuffix:@"_load"] && ![stems containsObject:stem]) [stems addObject:stem];
    }
    return stems;
}
- (void)addHeader:(NSString *)title {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:nil keyEquivalent:@""];
    item.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:@{
        NSFontAttributeName: [NSFont boldSystemFontOfSize:NSFont.smallSystemFontSize],
        NSForegroundColorAttributeName: NSColor.secondaryLabelColor}];
    item.enabled = NO;
    if (self.map.menu.numberOfItems) [self.map.menu addItem:NSMenuItem.separatorItem];
    [self.map.menu addItem:item];
}
- (void)addMap:(NSString *)title value:(NSString *)value {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:nil keyEquivalent:@""];
    item.representedObject = value;
    [self.map.menu addItem:item];
}
- (NSString *)retailEditsKey:(NSString *)value {
    if ([value hasPrefix:@"edit:"]) value = [value substringFromIndex:5];
    if ([value hasPrefix:@"nx1:nx_"]) return [@"nx1sp_" stringByAppendingString:[value substringFromIndex:7]];
    if ([value hasPrefix:@"iw4:"]) return [value substringFromIndex:4];
    return [value stringByReplacingOccurrencesOfString:@":" withString:@"_"];
}

- (void)mapChanged:(id)sender {
    NSString *value = self.map.selectedItem.representedObject ?: @"";
    NSString *start = self.start.titleOfSelectedItem;
    BOOL editor = [start isEqual:@"Map editor"];
    BOOL sandbox = [start isEqual:@"Sandbox"] || (editor && ![value hasPrefix:@"edit:"] && !self.app.oneGame);
    BOOL retail = value.length && !sandbox && (editor || [start isEqual:@"Multiplayer map"] || [start isEqual:@"Map"]);
    NSString *key = retail ? [self retailEditsKey:value] : value;
    NSString *folder = retail ? [self.app.maps stringByAppendingPathComponent:@"Edits"] : self.app.maps;
    NSString *path = key.length ? [[folder stringByAppendingPathComponent:@"Thumbnails"]
        stringByAppendingPathComponent:[key stringByAppendingPathExtension:@"png"]] : nil;
    self.mapPicture.image = path ? [[NSImage alloc] initWithContentsOfFile:path] : nil;
    self.mapPicture.hidden = self.mapPicture.image == nil;

    self.mapAction.hidden = !sandbox || ![self.sandboxMaps containsObject:value];
    self.mapAction.title = editor ? @"Play Sandbox" : @"Edit map";
    self.originalMap.hidden = editor || !retail || ![self.editedMaps containsObject:key];
    self.originalMap.state = NSControlStateValueOff;
}

- (void)switchMapAction:(id)sender {
    NSString *start = [self.start.titleOfSelectedItem isEqual:@"Map editor"] ? @"Sandbox" : @"Map editor";
    selectTitle(self.start, start);
    [self startChanged:sender];
}

- (void)fillMaps {
    NSString *keep = self.map.selectedItem.representedObject ?: self.app.prefs[self.app.zombies ? @"zombies_map" : @"map"];
    [self.map removeAllItems];
    self.map.autoenablesItems = NO;
    NSString *start = self.start.titleOfSelectedItem;
    if (self.app.zombies) {
        NSMutableSet *installed = [NSMutableSet set];
        for (NSString *file in zoneFiles(self.app.games[@"bo1"], 4000))
            [installed addObject:file.lastPathComponent.stringByDeletingPathExtension.lowercaseString];
        for (size_t i = 0; i < sizeof kZombiesMaps / sizeof kZombiesMaps[0]; i++)
            if ([installed containsObject:kZombiesMaps[i][0]]) [self addMap:kZombiesMaps[i][1] value:kZombiesMaps[i][0]];
        if (!self.map.numberOfItems) [self addMap:@"(no zombies maps found)" value:@""];
    } else if (self.app.codol) {
        // CoD Online's multiplayer maps: each has its `_load` zone beside it.
        NSString *zones = [self.app.games[@"codol"] stringByAppendingPathComponent:@"client_shipRetail/chinese"];
        NSMutableArray *stems = [NSMutableArray array];
        for (NSString *path in children(zones)) {
            NSString *name = path.lastPathComponent.lowercaseString;
            if (![name hasPrefix:@"mp_"] || ![name hasSuffix:@".ff"] || [name hasSuffix:@"_load.ff"]) continue;
            NSString *stem = name.stringByDeletingPathExtension;
            if (codOnlineUnreadable(stem)) continue;
            if ([NSFileManager.defaultManager fileExistsAtPath:[zones stringByAppendingPathComponent:[stem stringByAppendingString:@"_load.ff"]]])
                [stems addObject:stem];
        }
        for (NSString *stem in [stems sortedArrayUsingComparator:^(NSString *a, NSString *b) {
                 return [mapTitle(a) localizedStandardCompare:mapTitle(b)]; }])
            [self addMap:mapTitle(stem) value:[@"codol:" stringByAppendingString:stem]];
        if (!self.map.numberOfItems) [self addMap:@"(no CoD Online maps found)" value:@""];
    } else if (self.app.fw) {
        // The editor changes a map itself (`edit:nx_<stem>`, every mode).
        BOOL editor = [start isEqual:@"Map editor"];
        NSSet *edited = editor ? self.editedMaps : nil;
        if (editor) [self addHeader:@"Multiplayer maps"];
        for (NSString *stem in [self.nx1Stems sortedArrayUsingComparator:^(NSString *a, NSString *b) {
                 return [nx1Title(a) localizedStandardCompare:nx1Title(b)]; }]) {
            NSString *value = [@"nx_" stringByAppendingString:stem];
            if (editor)
                [self addMap:[edited containsObject:value] ? [nx1Title(stem) stringByAppendingString:@" (edited)"] : nx1Title(stem)
                       value:[@"edit:" stringByAppendingString:value]];
            else
                [self addMap:nx1Title(stem) value:value];
        }
        // The campaign's maps, edited in place too (`nx1:nx_<stem>`; their
        // edits are `edits_nx1sp_<stem>`).
        if (editor) {
            NSArray *campaign = @[@[@"border", @"Border"], @[@"exfil", @"Exfil"], @[@"harbor", @"Harbor"],
                                  @[@"hithard", @"Hit Hard"], @[@"hithard_b", @"Hit Hard (part 2)"],
                                  @[@"hospital", @"Hospital"], @[@"lava", @"Lava"], @[@"lunar", @"Lunar"],
                                  @[@"rocket", @"Rocket"], @[@"skyscraper", @"Skyscraper"]];
            BOOL header = NO;
            for (NSArray *map in campaign) {
                NSString *stem = map[0];
                BOOL found = NO;
                for (NSString *ext in @[@"ffm", @"ff"])
                    found |= [NSFileManager.defaultManager fileExistsAtPath:[self.app.nx1 stringByAppendingPathComponent:
                        [NSString stringWithFormat:@"nx_%@.%@", stem, ext]]];
                if (!found) continue;
                if (!header) { [self addHeader:@"Campaign maps"]; header = YES; }
                NSString *title = [edited containsObject:[@"nx1sp_" stringByAppendingString:stem]]
                    ? [map[1] stringByAppendingString:@" (edited)"] : map[1];
                [self addMap:title value:[@"edit:nx1:nx_" stringByAppendingString:stem]];
            }
        }
        if (!self.map.numberOfItems) [self addMap:@"(no NX1 maps found)" value:@""];
    } else if ([start isEqual:@"Sandbox"]) {
        for (NSString *name in self.sandboxMaps) [self addMap:mapTitle(name) value:name];
        if ([self.nx1Stems containsObject:@"pitstop"]) [self addMap:@"Pitstop (NX1)" value:@"nx_pitstop"];
    } else if ([start isEqual:@"Map editor"]) {
        // Sandbox maps, then MW2's own maps, which the editor changes in place
        // (only tested on MW2's maps). Values are what `jmod-game editor` takes.
        NSArray *own = self.sandboxMaps;
        [self addHeader:@"Sandbox maps"];
        for (NSString *name in own) [self addMap:mapTitle(name) value:name];
        NSString *folder = self.app.games[@"mw2"];
        NSMutableOrderedSet *stems = [NSMutableOrderedSet orderedSet];
        if (folder)
            for (NSString *file in zoneFiles(folder, 4000)) {
                NSString *stem = file.lastPathComponent.stringByDeletingPathExtension.lowercaseString;
                if ([stem hasPrefix:@"mp_"] && ![stem hasSuffix:@"_load"] && ![stem hasSuffix:@"_shaders"] && !unloadable(stem) && ![own containsObject:stem]
                    && !codOnlineZone(file))
                    [stems addObject:stem];
            }
        if (stems.count) {
            NSSet *edited = self.editedMaps;
            [self addHeader:@"Edit an MW2 map itself (every mode)"];
            for (NSString *stem in [stems.array sortedArrayUsingSelector:@selector(compare:)])
                [self addMap:[edited containsObject:stem] ? [mapTitle(stem) stringByAppendingString:@" (edited)"] : mapTitle(stem)
                       value:[@"edit:" stringByAppendingString:stem]];
        }
        // The other games' maps, edited in place too (`<game>:<map>`; their
        // edits are `edits_<game>_<map>`).
        NSArray *off = self.gamesOff;
        NSSet *edited = self.editedMaps;
        for (int i = 0; i < kGameCount; i++) {
            NSString *key = @(kGames[i].key), *gameFolder = self.app.games[key];
            if ([key isEqual:@"mw2"] || !gameFolder || [off containsObject:key]) continue;
            NSMutableOrderedSet *found = [NSMutableOrderedSet orderedSet];
            for (NSString *file in zoneFiles(gameFolder, 4000)) {
                NSString *stem = file.lastPathComponent.stringByDeletingPathExtension.lowercaseString;
                if ([stem hasPrefix:@"mp_"] && ![stem hasSuffix:@"_load"] && ![stem hasSuffix:@"_shaders"] && !unloadable(stem)
                    && !codOnlineZone(file))
                    [found addObject:stem];
            }
            if (!found.count) continue;
            [self addHeader:[NSString stringWithFormat:@"Edit a %s map itself", kGames[i].label]];
            for (NSString *stem in [found.array sortedArrayUsingSelector:@selector(compare:)]) {
                NSString *mark = [NSString stringWithFormat:@"%s_%@", kGames[i].prefix, stem];
                [self addMap:[edited containsObject:mark] ? [mapTitle(stem) stringByAppendingString:@" (edited)"] : mapTitle(stem)
                       value:[NSString stringWithFormat:@"edit:%s:%@", kGames[i].prefix, stem]];
            }
        }
    } else if ([start isEqual:@"Multiplayer map"]) {
        NSArray *off = self.gamesOff;
        for (int i = 0; i < kGameCount; i++) {
            NSString *key = @(kGames[i].key), *folder = self.app.games[key];
            if (!folder || [off containsObject:key]) continue;
            NSMutableOrderedSet *stems = [NSMutableOrderedSet orderedSet];
            for (NSString *file in zoneFiles(folder, 4000)) {
                NSString *stem = file.lastPathComponent.stringByDeletingPathExtension.lowercaseString;
                if ([stem hasPrefix:@"mp_"] && ![stem hasSuffix:@"_load"] && ![stem hasSuffix:@"_shaders"] && !unloadable(stem) && !codOnlineZone(file)) [stems addObject:stem];
            }
            if (!stems.count) continue;
            [self addHeader:@(kGames[i].label)];
            for (NSString *stem in [stems.array sortedArrayUsingSelector:@selector(compare:)])
                [self addMap:mapTitle(stem) value:[NSString stringWithFormat:@"%s:%@", kGames[i].prefix, stem]];
        }
        if ([self.nx1Stems containsObject:@"pitstop"]) {
            [self addHeader:@"Future Warfare"];
            [self addMap:@"Pitstop" value:@"nx_pitstop"];
        }
    }
    BOOL has = self.map.numberOfItems > 0;
    self.map.enabled = has;
    if (!has) { [self.map addItemWithTitle:@"—"]; return; }
    selectObject(self.map, keep);
    // The Python launcher saved `mp_dome` (no game prefix) and FW map titles.
    if (keep && ![self.map.selectedItem.representedObject isEqual:keep])
        for (NSMenuItem *item in self.map.itemArray)
            if ([item.representedObject hasSuffix:[@":" stringByAppendingString:keep]] || [item.title isEqual:keep]) {
                [self.map selectItem:item];
                break;
            }
    // The same map between Map and Map editor.
    if (keep && ![self.map.selectedItem.representedObject isEqual:keep])
        selectObject(self.map, [keep hasPrefix:@"edit:"] ? [keep substringFromIndex:5] : [@"edit:" stringByAppendingString:keep]);
    if (!self.map.selectedItem.representedObject) {
        for (NSString *fallback in @[@"iw4:mp_rust", @"flatgrass", @"nx_sandstorm", @"edit:nx_sandstorm"]) selectObject(self.map, fallback);
        if (!self.map.selectedItem.representedObject)
            for (NSMenuItem *item in self.map.itemArray)
                if (item.representedObject) { [self.map selectItem:item]; break; }
    }
}

- (void)startChanged:(id)sender {
    NSString *start = self.start.titleOfSelectedItem;
    BOOL onMap = self.app.oneGame ? ([start isEqual:@"Map"] || [start isEqual:@"Map editor"]) : ([start isEqual:@"Sandbox"] || [start isEqual:@"Multiplayer map"] || [start isEqual:@"Map editor"]);
    BOOL match = self.app.oneGame ? [start isEqual:@"Map"] : [start isEqual:@"Multiplayer map"];
    BOOL sandbox = !self.app.oneGame && [start isEqual:@"Sandbox"];
    // Each of the two keeps its own mode: switching shows the other's.
    if (!self.app.oneGame && self.modeStart && ![self.modeStart isEqual:start] && self.mode.titleOfSelectedItem) {
        if ([self.modeStart isEqual:@"Sandbox"]) self.app.prefs[@"sandbox_mode"] = self.mode.titleOfSelectedItem;
        else if ([self.modeStart isEqual:@"Multiplayer map"]) self.app.prefs[@"mode"] = self.mode.titleOfSelectedItem;
    }
    if (!self.app.oneGame && ![self.modeStart isEqual:start]) {
        if (sandbox) selectTitle(self.mode, self.app.prefs[@"sandbox_mode"] ?: @"Sandbox");
        else if (match) selectTitle(self.mode, self.app.prefs[@"mode"]);
    }
    self.modeStart = start;
    [self fillMaps];
    [self mapChanged:nil];
    self.map.enabled = onMap && self.map.selectedItem.representedObject;
    self.mode.enabled = match || sandbox;
    self.bots.enabled = match || sandbox;
    if (self.lan) [self lanChanged:nil];
}
- (void)gamesChanged:(id)sender { [self startChanged:sender]; }

- (void)lanChanged:(id)sender {
    NSInteger choice = self.lan.indexOfSelectedItem;
    self.address.enabled = choice == 2;
    NSString *text = @"";
    if (choice == 1 && [self.start.titleOfSelectedItem isEqual:@"Map editor"])
        text = [NSString stringWithFormat:@"Friends join with %@ (FIND LOBBIES, then JOIN; they need this Mac's LAN key) and watch "
                "or play while you edit: props you place or move show at once, and a Build reloads everyone into the new "
                "version. Only you edit.", lanAddress()];
    else if (choice == 1)
        text = [NSString stringWithFormat:@"In the main menu: CREATE GAME, then GAME SETUP > MAKE PUBLIC (a map start hosts right away). "
                "Friends on this network see your game in FIND LOBBIES and check the LAN code your lobby shows. "
                "From elsewhere they type %@ and need this Mac's LAN key (Show LAN Key…).", lanAddress()];
    else if (choice == 2)
        text = @"Leave the address empty: FIND LOBBIES lists games on this network. Choose one whose code matches the host's lobby. "
                "With an address you'll be asked for the host's LAN key the first time.";
    if (!self.app.oneGame && choice) text = [text stringByAppendingString:@" Everyone needs the same games switched on."];
    self.lanNote.stringValue = text;
}
- (void)displayChanged:(id)sender {
    self.resolution.enabled = self.display.indexOfSelectedItem == 0;
}

- (void)showLanKey:(id)sender {
    NSString *error = nil;
    if (!ensureCerts(self.app.lanDir, &error)) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"Couldn't make the LAN key";
        alert.informativeText = error ?: @"";
        [alert runModal];
        return;
    }
    [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[[NSURL fileURLWithPath:[self.app.lanDir stringByAppendingPathComponent:@"ca.pem"]]]];
}
- (void)openMaps:(id)sender {
    [NSFileManager.defaultManager createDirectoryAtPath:self.app.maps withIntermediateDirectories:YES attributes:nil error:nil];
    [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:self.app.maps]];
}
// --- newer release ---
// Release builds ask GitHub for the newest release and, when it is not this
// one, say so with a button that opens its page. Nothing is downloaded: the
// apps never update themselves.
- (void)checkForRelease {
    NSBundle *bundle = NSBundle.mainBundle;
    BOOL dev = [[bundle objectForInfoDictionaryKey:@"JmodRoot"] length] > 0;
    if (dev && !NSProcessInfo.processInfo.environment[@"JMOD_RELEASE_CHECK"]) return;
    NSString *tag = [bundle objectForInfoDictionaryKey:@"JmodReleaseTag"];
    NSString *built = [bundle objectForInfoDictionaryKey:@"CFBundleShortVersionString"];
    NSURL *url = [NSURL URLWithString:@"https://api.github.com/repos/jack-fallon/jmod/releases?per_page=1"];
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    request.timeoutInterval = 6;
    [request setValue:@"application/vnd.github+json" forHTTPHeaderField:@"Accept"];
    [request setValue:@"jmod-launcher" forHTTPHeaderField:@"User-Agent"];
    __weak Launcher *weakSelf = self;
    [[NSURLSession.sharedSession dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        if (error || !data) return;
        id list = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
        NSDictionary *newest = [list isKindOfClass:NSArray.class] && [list count] ? [list firstObject] : nil;
        NSString *newTag = [newest isKindOfClass:NSDictionary.class] ? newest[@"tag_name"] : nil;
        NSString *page = [newest isKindOfClass:NSDictionary.class] ? newest[@"html_url"] : nil;
        NSString *published = [newest isKindOfClass:NSDictionary.class] ? newest[@"published_at"] : nil;
        if (![newTag isKindOfClass:NSString.class] || ![page isKindOfClass:NSString.class]) return;
        BOOL newer;
        if (tag.length) {
            newer = ![newTag isEqual:tag];
        } else {
            // A build from before tags were stamped: newer when it was
            // published days after this one was built (yyyy.mm.dd).
            NSString *day = [published isKindOfClass:NSString.class] && published.length >= 10
                ? [[published substringToIndex:10] stringByReplacingOccurrencesOfString:@"-" withString:@"."] : nil;
            NSDateFormatter *format = [NSDateFormatter new];
            format.dateFormat = @"yyyy.MM.dd";
            format.timeZone = [NSTimeZone timeZoneWithName:@"UTC"];
            NSDate *a = built ? [format dateFromString:built] : nil, *b = day ? [format dateFromString:day] : nil;
            newer = a && b && [b timeIntervalSinceDate:a] > 2 * 86400;
        }
        if (!newer) return;
        dispatch_async(dispatch_get_main_queue(), ^{ [weakSelf showRelease:newTag url:page]; });
    }] resume];
}
- (void)showRelease:(NSString *)tag url:(NSString *)url {
    self.releaseURL = url;
    NSTextField *note = self.builtNote;
    note.stringValue = [NSString stringWithFormat:@"%@ is available.", tag];
    [note sizeToFit];
    NSRect frame = self.releaseButton.frame;
    frame.origin = NSMakePoint(NSMaxX(note.frame) + 8, note.frame.origin.y - 3);
    self.releaseButton.frame = frame;
    self.releaseButton.hidden = NO;
}
- (void)openRelease:(id)sender {
    if (self.releaseURL) [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:self.releaseURL]];
}
- (void)openLogs:(id)sender {
    [NSFileManager.defaultManager createDirectoryAtPath:self.app.logs withIntermediateDirectories:YES attributes:nil error:nil];
    [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:self.app.logs]];
}
- (void)changeFolders:(id)sender {
    [NSApp stopModalWithCode:kFolders];
}

- (NSArray<NSString *> *)resolutions {
    NSMutableArray *list = [@[@"1280x720", @"1440x900", @"1600x900", @"1680x1050", @"1920x1080", @"1920x1200",
                              @"2560x1440", @"2560x1600", @"2880x1800", @"3840x2160", @"5120x2880", @"6016x3384"] mutableCopy];
    for (NSScreen *screen in NSScreen.screens) {
        NSSize points = screen.frame.size;
        NSString *native = [NSString stringWithFormat:@"%.0fx%.0f", points.width * screen.backingScaleFactor, points.height * screen.backingScaleFactor];
        NSString *looks = [NSString stringWithFormat:@"%.0fx%.0f", points.width, points.height];
        for (NSString *size in @[looks, native]) if (![list containsObject:size]) [list addObject:size];
    }
    NSString *current = [self.settings get:@"resolution" fallback:@"1280x720"];
    if (![list containsObject:current]) [list addObject:current];
    [list sortUsingComparator:^(NSString *a, NSString *b) {
        NSInteger wa = a.integerValue, wb = b.integerValue;
        if (wa != wb) return wa < wb ? NSOrderedAscending : NSOrderedDescending;
        return [a compare:b options:NSNumericSearch]; }];
    return list;
}

- (void)build {
    App *app = self.app;
    NSDictionary *prefs = app.prefs;
    self.view = [[FlippedView alloc] initWithFrame:NSMakeRect(0, 0, kWidth, 10)];
    self.y = 0;

    CGFloat actionY = self.y;
    self.start = [self popupRow:@"Start in" items:self.startChoices width:200 action:@selector(startChanged:)];
    selectTitle(self.start, prefs[app.zombies ? @"zombies_start" : @"start"]);
    self.mapAction = [NSButton buttonWithTitle:@"Edit map" target:self action:@selector(switchMapAction:)];
    self.mapAction.frame = NSMakeRect(kWidth - 104, actionY, 104, 24);
    self.mapAction.hidden = YES;
    [self.view addSubview:self.mapAction];
    self.originalMap = [NSButton checkboxWithTitle:@"Original map" target:nil action:nil];
    self.originalMap.frame = NSMakeRect(kWidth - 104, actionY, 104, 24);
    self.originalMap.hidden = YES;
    self.originalMap.toolTip = @"Play the shipped version for this launch";
    [self.view addSubview:self.originalMap];
    self.mapPicture = [[NSImageView alloc] initWithFrame:NSMakeRect(kWidth - 96, self.y, 96, 72)];
    self.mapPicture.imageScaling = NSImageScaleProportionallyUpOrDown;
    [self.view addSubview:self.mapPicture];
    self.map = [self popupRow:@"Map" items:@[] width:220 action:@selector(mapChanged:)];
    // Zombies has one mode, no bots and no LAN play.
    if (!app.zombies) {
        NSMutableArray *modeNames = [NSMutableArray array];
        for (NSArray *mode in self.modes) [modeNames addObject:mode[0]];
        self.mode = [self popupRow:@"Game mode" items:modeNames width:170 action:nil];
        selectTitle(self.mode, prefs[@"mode"]);
        self.y -= 30;
        NSTextField *botsLabel = [NSTextField labelWithString:@"Bots"];
        botsLabel.frame = NSMakeRect(kControlX + 180, self.y + 4, 34, 17);
        [self.view addSubview:botsLabel];
        self.bots = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(kControlX + 214, self.y, 62, 25) pullsDown:NO];
        for (int i = 0; i <= 17; i++) [self.bots addItemWithTitle:[NSString stringWithFormat:@"%d", i]];
        selectTitle(self.bots, [NSString stringWithFormat:@"%@", prefs[@"bots"] ?: @0]);
        [self.view addSubview:self.bots];
        self.y += 30;
    }

    if (!app.oneGame) {
        [self separator];
        [self section:@"Games"];
        self.gameBoxes = [NSMutableDictionary dictionary];
        self.gameSizes = [NSMutableDictionary dictionary];
        NSArray *off = prefs[@"games_off"] ?: @[];
        int shown = 0;
        // After kGames: CoD Online and Future Warfare (NX1).
        for (int i = 0; i < kGameCount + 2; i++) {
            BOOL own = i < kGameCount;
            NSString *key = own ? @(kGames[i].key) : i == kGameCount ? @"codol" : @"nx1";
            NSString *folder = [key isEqual:@"nx1"] ? app.nx1 : app.games[key];
            NSString *title = own ? @(kGames[i].label) : i == kGameCount ? @"CoD Online" : @"Future Warfare";
            CGFloat x = (shown % 2) * (kWidth / 2), rowY = self.y + (shown / 2) * 24;
            NSButton *box = [NSButton checkboxWithTitle:title target:self action:@selector(gamesChanged:)];
            [box sizeToFit];
            box.frame = NSMakeRect(x, rowY, box.frame.size.width, 20);
            NSTextField *size = makeLabel(folder ? @"…" : @"not found", 11, YES);
            size.frame = NSMakeRect(x + box.frame.size.width + 4, rowY + 3, kWidth / 2 - box.frame.size.width - 8, 15);
            if ([key isEqual:@"mw2"]) { box.state = NSControlStateValueOn; box.enabled = NO; }
            else if (!folder) { box.state = NSControlStateValueOff; box.enabled = NO; }
            else box.state = [off containsObject:key] ? NSControlStateValueOff : NSControlStateValueOn;
            [self.view addSubview:box];
            [self.view addSubview:size];
            if (folder) { self.gameBoxes[key] = box; self.gameSizes[key] = size; }
            shown++;
        }
        self.y += ((shown + 1) / 2) * 24 + 2;
        [self note:@"Each game added increases load time." x:0];
        for (NSString *key in self.gameSizes) {
            NSString *folder = [key isEqual:@"nx1"] ? app.nx1 : app.games[key];
            NSTextField *label = self.gameSizes[key];
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
                NSString *text = formatSize(folderSize(folder));
                dispatch_async(dispatch_get_main_queue(), ^{ label.stringValue = text; });
            });
        }
    }

    if (!app.zombies) {
        [self separator];
        self.lan = [self popupRow:@"LAN play" items:@[@"Off", @"Host a game", @"Join a game"] width:150 action:@selector(lanChanged:)];
        NSString *lanChoice = prefs[@"lan"];
        if ([lanChoice hasPrefix:@"Host"]) [self.lan selectItemAtIndex:1];
        if ([lanChoice hasPrefix:@"Join"]) [self.lan selectItemAtIndex:2];
        self.address = [[NSTextField alloc] initWithFrame:NSMakeRect(kControlX + 158, self.y - 28, kWidth - kControlX - 158, 22)];
        self.address.placeholderString = @"host address";
        self.address.stringValue = prefs[@"lan_addr"] ?: @"";
        [self.view addSubview:self.address];
        self.lanNote = [self note:@"" x:kControlX];
        // Room for the longest note.
        NSRect frame = self.lanNote.frame;
        frame.size.height = 44;
        self.lanNote.frame = frame;
        self.y = NSMaxY(frame) + 6;
    }

    [self separator];
    self.display = [self popupRow:@"Display mode" items:@[@"Windowed", @"Full screen"] width:150 action:@selector(displayChanged:)];
    [self.display selectItemAtIndex:[[self.settings get:@"fullscreen" fallback:@"false"] isEqual:@"true"]];
    self.vsync = [NSButton checkboxWithTitle:@"VSync" target:nil action:nil];
    self.vsync.frame = NSMakeRect(kControlX + 166, self.y - 27, 100, 20);
    self.vsync.state = [[self.settings get:@"vsync" fallback:@"true"] isEqual:@"true"];
    [self.view addSubview:self.vsync];
    NSArray<NSScreen *> *screens = NSScreen.screens;
    if (screens.count > 1) {
        self.monitor = [self popupRow:@"Monitor" items:@[@"System default"] width:270 action:nil];
        for (NSScreen *screen in screens) {
            NSNumber *number = screenNumber(screen);
            if (!number) continue;
            NSString *title = [NSString stringWithFormat:@"%@ · %ld Hz", screen.localizedName,
                               (long)screen.maximumFramesPerSecond];
            if ([self.monitor itemWithTitle:title]) {
                title = [NSString stringWithFormat:@"%@ · Display %lu", title,
                         (unsigned long)[screens indexOfObjectIdenticalTo:screen] + 1];
            }
            [self.monitor addItemWithTitle:title];
            self.monitor.lastItem.representedObject = number;
        }
        selectObject(self.monitor, prefs[@"monitor"]);
    }
    self.resolution = [self popupRow:@"Window size" items:self.resolutions width:150 action:nil];
    selectTitle(self.resolution, [self.settings get:@"resolution" fallback:@"1280x720"]);
    if (app.fw) {
        self.hud = [self popupRow:@"HUD style" items:@[@"Auto", @"PC", @"Xbox 360", @"PS3"] width:150 action:nil];
        [self.hud selectItemAtIndex:MAX(0, MIN(3, [self.settings get:@"hud_style" fallback:@"0"].integerValue))];
    }
    [self rowLabel:@"Player name"];
    self.playerName = [[NSTextField alloc] initWithFrame:NSMakeRect(kControlX + 3, self.y + 1, 150, 22)];
    self.playerName.stringValue = [self.settings get:@"player_name" fallback:@"Player"];
    [self.view addSubview:self.playerName];
    self.y += 34;

    CGFloat x = 0;
    NSArray *buttons = @[@[@"Game Folders…", @"changeFolders:"], @[@"Logs…", @"openLogs:"]];
    if (!app.zombies)
        buttons = @[buttons[0], @[@"Maps Folder…", @"openMaps:"], buttons[1], @[@"Show LAN Key…", @"showLanKey:"]];
    for (NSArray *button in buttons) {
        NSButton *b = [NSButton buttonWithTitle:button[0] target:self action:NSSelectorFromString(button[1])];
        [b sizeToFit];
        b.frame = NSMakeRect(x, self.y, b.frame.size.width, 24);
        [self.view addSubview:b];
        x += b.frame.size.width + 6;
    }
    self.y += 30;
    NSString *built = mtimeText(app.game);
    self.builtNote = [self note:built ? [NSString stringWithFormat:@"Game built %@.", built]
                                      : [NSString stringWithFormat:@"The game isn't built yet (%@).", app.game] x:0];
    self.releaseButton = [NSButton buttonWithTitle:@"Release Page" target:self action:@selector(openRelease:)];
    self.releaseButton.controlSize = NSControlSizeSmall;
    self.releaseButton.font = [NSFont systemFontOfSize:11];
    [self.releaseButton sizeToFit];
    self.releaseButton.hidden = YES;
    [self.view addSubview:self.releaseButton];
    [self checkForRelease];

    [self.view setFrameSize:NSMakeSize(kWidth, self.y)];
    [self startChanged:nil];
    [self lanChanged:nil];
    [self displayChanged:nil];

    self.alert = [NSAlert new];
    self.alert.messageText = app.name;
    self.alert.icon = NSApp.applicationIconImage;
    [self.alert addButtonWithTitle:@"Play"];
    [self.alert addButtonWithTitle:@"Quit"];
    self.alert.accessoryView = self.view;
}

- (void)remember {
    NSMutableDictionary *prefs = self.app.prefs;
    if (self.monitor) prefs[@"monitor"] = self.monitor.selectedItem.representedObject;
    if (self.app.zombies) {
        prefs[@"zombies_start"] = self.start.titleOfSelectedItem;
        if (self.map.selectedItem.representedObject) prefs[@"zombies_map"] = self.map.selectedItem.representedObject;
        [self.app save];
        [self rememberDisplay];
        return;
    }
    prefs[@"start"] = self.start.titleOfSelectedItem;
    if (self.map.selectedItem.representedObject) prefs[@"map"] = self.map.selectedItem.representedObject;
    if ([self.start.titleOfSelectedItem isEqual:@"Sandbox"]) prefs[@"sandbox_mode"] = self.mode.titleOfSelectedItem;
    else if ([self.start.titleOfSelectedItem isEqual:@"Multiplayer map"] || [self.start.titleOfSelectedItem isEqual:@"Map"]) prefs[@"mode"] = self.mode.titleOfSelectedItem;
    prefs[@"bots"] = @(self.bots.indexOfSelectedItem);
    prefs[@"lan"] = self.lan.titleOfSelectedItem;
    prefs[@"lan_addr"] = [self.address.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
    if (self.gameBoxes) prefs[@"games_off"] = self.gamesOff;
    [prefs removeObjectForKey:@"original_map"];
    [self.app save];
    prefs[@"original_map"] = @(!self.originalMap.hidden && self.originalMap.state == NSControlStateValueOn);
    [self rememberDisplay];
}

- (void)rememberDisplay {
    [self.settings set:@"fullscreen" value:self.display.indexOfSelectedItem ? @"true" : @"false"];
    [self.settings set:@"vsync" value:self.vsync.state ? @"true" : @"false"];
    [self.settings set:@"resolution" value:self.resolution.titleOfSelectedItem];
    if (self.hud) [self.settings set:@"hud_style" value:[NSString stringWithFormat:@"%ld", (long)self.hud.indexOfSelectedItem]];
    NSString *name = [self.playerName.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
    if (name.length) [self.settings set:@"player_name" value:name];
}
@end

// ---------------------------------------------------------------------------
// First run: where are the games?

static NSString *const kExample =
    @"Games/\n"
     "  mw2_game_files/     Modern Warfare 2 (needed)\n"
     "  mw3_game_files/     Modern Warfare 3\n"
     "  bo1_game_files/     Black Ops\n"
     "  bo2_game_files/     Black Ops II\n"
     "  waw_game_files/     World at War\n"
     "  cod4_game_files/    Call of Duty 4\n"
     "  nx1_game_files/NX1  Future Warfare's files";

static NSAlert *setupAlert(App *app, NSArray *found, BOOL again) {
    NSAlert *alert = [NSAlert new];
    alert.icon = NSApp.applicationIconImage;
    alert.messageText = app.oneGame ? @"Where are your game files?" : @"Where are your games?";
    NSMutableString *text = [NSMutableString string];
    if (app.fw)
        [text appendString:@"Future Warfare needs Modern Warfare 2's files and NX1's files (the folder with the mp_nx_ maps). "];
    else if (app.codol)
        [text appendString:@"CoD Online needs Modern Warfare 2's files and your CoD Online install (the folder with codoMP_client_shipRetail.exe). "];
    else if (app.zombies)
        [text appendString:@"Call of Duty Zombies needs Black Ops with its zombies maps. "];
    else
        [text appendString:@"jmod needs Modern Warfare 2. Call of Duty 4, World at War, Black Ops, Modern Warfare 3 and "
                            "Black Ops II are optional and add their maps and guns. "];
    [text appendString:@"Choose one folder that holds them all, or select each game's own folder (⌘-click to select several). "
                        "Games bought on Steam can stay where Steam put them.\n\nAn easy layout to copy:"];
    alert.informativeText = text;
    NSTextField *example = [NSTextField labelWithString:kExample];
    example.font = [NSFont monospacedSystemFontOfSize:11 weight:NSFontWeightRegular];
    example.textColor = NSColor.secondaryLabelColor;
    [example sizeToFit];
    NSView *box = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, MAX(340, example.frame.size.width), example.frame.size.height + (found.count ? 40 : 0))];
    example.frame = NSMakeRect(0, box.frame.size.height - example.frame.size.height, example.frame.size.width, example.frame.size.height);
    [box addSubview:example];
    if (found.count) {
        NSMutableArray *names = [NSMutableArray array];
        for (NSString *path in found) [names addObject:path.lastPathComponent];
        NSTextField *note = makeLabel([NSString stringWithFormat:@"Found on this Mac: %@.", [names componentsJoinedByString:@", "]], 11, NO);
        note.frame = NSMakeRect(0, 0, box.frame.size.width, 34);
        [box addSubview:note];
    }
    alert.accessoryView = box;
    [alert addButtonWithTitle:@"Choose Folders…"];
    if (found.count) [alert addButtonWithTitle:@"Use Found Games"];
    [alert addButtonWithTitle:again ? @"Cancel" : @"Quit"];
    return alert;
}

// Shown once: what jmod is, where its folder is and what goes in it. Comes
// before the game folder panel on a new install, and once after an update.
static NSAlert *welcomeAlert(App *app) {
    NSAlert *alert = [NSAlert new];
    alert.icon = NSApp.applicationIconImage;
    alert.messageText = [NSString stringWithFormat:@"Welcome to %@", app.name];
    alert.informativeText = app.fw
        ? @"Future Warfare plays NX1's maps and guns in jmod's engine. It needs your own copy of "
           "Modern Warfare 2 and NX1's files."
        : app.codol
        ? @"CoD Online plays Call of Duty Online's maps in jmod's engine. It needs your own copy of "
           "Modern Warfare 2 and a CoD Online install."
        : @"jmod plays Modern Warfare 2 in a new engine, with maps and guns from other Call of Duty "
           "games, Sandbox and Minecraft. It needs your own copy of Modern Warfare 2; the other games are optional.";
    CGFloat width = 400;
    __block CGFloat y = 0;
    FlippedView *box = [[FlippedView alloc] initWithFrame:NSMakeRect(0, 0, width, 10)];
    void (^add)(NSTextField *, CGFloat) = ^(NSTextField *label, CGFloat gap) {
        y += gap;
        CGFloat height = [label.cell cellSizeForBounds:NSMakeRect(0, 0, width, 1000)].height;
        label.frame = NSMakeRect(0, y, width, height);
        [box addSubview:label];
        y += height;
    };
    if (app.movedOld)
        add(makeLabel(@"Your maps, settings and logs from the last version were moved into this folder.", 11, NO), 0);
    NSTextField *heading = makeLabel(@"Your jmod folder", 12, NO);
    heading.font = [NSFont boldSystemFontOfSize:12];
    add(heading, app.movedOld ? 10 : 0);
    NSTextField *path = makeLabel(app.jmod.stringByAbbreviatingWithTildeInPath, 11, YES);
    path.font = [NSFont monospacedSystemFontOfSize:11 weight:NSFontWeightRegular];
    path.lineBreakMode = NSLineBreakByTruncatingMiddle;
    add(path, 2);
    NSArray *rows = app.oneGame ? @[
        @[@"Maps", @"Sandbox maps, shared with jmod. Put maps people send you here."],
        @[app.name, @"Its own Screenshots (F12 in game), Logs and Settings."],
    ] : @[
        @[@"Maps", @"Sandbox maps. Put maps people send you here."],
        @[@"Screenshots", @"Press F12 in game."],
        @[@"Logs", @"Attach game-stdout.log to a bug report."],
        @[@"Settings", @"Your settings, classes and LAN keys."],
    ];
    for (NSArray *row in rows) {
        NSTextField *line = makeLabel(@"", 11, NO);
        NSMutableAttributedString *text = [[NSMutableAttributedString alloc] initWithString:[row[0] stringByAppendingString:@"  "]
            attributes:@{NSFontAttributeName: [NSFont boldSystemFontOfSize:11], NSForegroundColorAttributeName: NSColor.labelColor}];
        [text appendAttributedString:[[NSAttributedString alloc] initWithString:row[1]
            attributes:@{NSFontAttributeName: [NSFont systemFontOfSize:11], NSForegroundColorAttributeName: NSColor.secondaryLabelColor}]];
        line.attributedStringValue = text;
        add(line, 6);
    }
    add(makeLabel(@"Keep the apps in this folder. To update, replace just the apps.", 11, YES), 10);
    add(makeLabel(@"The first match takes a few minutes while shaders compile. Later ones start faster.", 11, YES), 6);
    box.frame = NSMakeRect(0, 0, width, y);
    alert.accessoryView = box;
    [alert addButtonWithTitle:[app ready] ? @"Continue" : @"Find My Games…"];
    [alert addButtonWithTitle:@"Show in Finder"];
    [alert addButtonWithTitle:@"Quit"];
    return alert;
}

// NO if the player quits. Show in Finder leaves the welcome up.
static BOOL runWelcome(App *app) {
    while (YES) {
        NSModalResponse response = [welcomeAlert(app) runModal];
        if (response == NSAlertFirstButtonReturn) {
            app.prefs[@"welcomed"] = @YES;
            return YES;
        }
        if (response != NSAlertSecondButtonReturn) return NO;
        [NSFileManager.defaultManager createDirectoryAtPath:app.maps withIntermediateDirectories:YES attributes:nil error:nil];
        [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:app.jmod]];
    }
}

static void tell(NSString *title, NSString *text) {
    NSAlert *alert = [NSAlert new];
    alert.messageText = title;
    alert.informativeText = text ?: @"";
    [alert runModal];
}

// Asks until MW2 (and for Future Warfare, NX1) is found. NO if the player quits.
static BOOL runSetup(App *app) {
    NSArray *steam = steamFolders();
    BOOL again = [app ready];
    while (YES) {
        NSAlert *alert = setupAlert(app, steam, again);
        NSModalResponse response = [alert runModal];
        NSMutableDictionary *games = [NSMutableDictionary dictionary];
        NSString *nx1 = nil;
        if (response == NSAlertFirstButtonReturn) {
            NSOpenPanel *panel = [NSOpenPanel openPanel];
            panel.canChooseDirectories = YES;
            panel.canChooseFiles = NO;
            panel.allowsMultipleSelection = YES;
            panel.prompt = @"Use";
            panel.message = @"Choose the folder that holds your games, or each game's own folder.";
            if ([panel runModal] != NSModalResponseOK) continue;
            NSMutableArray *picks = [NSMutableArray array];
            for (NSURL *url in panel.URLs) [picks addObject:url.path];
            classifyPicks(picks, games, &nx1);
        } else if (steam.count && response == NSAlertSecondButtonReturn) {
            classifyPicks(steam, games, &nx1);
        } else {
            return NO;
        }
        // A new pick replaces that game's folder; the rest are kept.
        [app.games addEntriesFromDictionary:games];
        if (nx1) app.config[@"nx1"] = nx1;
        if (!games.count && !nx1) {
            tell(@"No games found there", @"A game's folder has a folder named zone inside it. Choose that game folder, or the folder holding several of them.");
            continue;
        }
        if (app.zombies) {
            if (!app.games[@"bo1"]) {
                tell(@"Black Ops wasn't found", @"Choose the Black Ops folder (the one with zone inside).");
                continue;
            }
            [app save];
            return YES;
        }
        if (!app.games[@"mw2"]) {
            tell(@"Modern Warfare 2 wasn't found", @"The rest of the game is built on Modern Warfare 2's files. Choose its folder too (the one with zone inside).");
            continue;
        }
        if (app.fw && !app.nx1) {
            tell(@"NX1's files weren't found", @"Choose the folder holding the mp_nx_ map files (for example nx1_game_files/NX1).");
            continue;
        }
        if (app.codol && !app.games[@"codol"]) {
            tell(@"CoD Online wasn't found", @"Choose the CoD Online folder (the one with codoMP_client_shipRetail.exe and client_shipRetail inside).");
            continue;
        }
        [app save];
        return YES;
    }
}

// ---------------------------------------------------------------------------
// Starting the game

static BOOL gameRunning(NSString *name) {
    NSTask *task = [NSTask new];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/bin/pgrep"];
    task.arguments = @[@"-x", name];
    task.standardOutput = NSFileHandle.fileHandleWithNullDevice;
    if (![task launchAndReturnError:nil]) return NO;
    [task waitUntilExit];
    return task.terminationStatus == 0;
}

static int fail(NSString *title, NSString *text) {
    tell(title, text);
    return 1;
}

static int launch(App *app, NSDictionary *prefs) {
    NSFileManager *files = NSFileManager.defaultManager;
    if (![files isExecutableFileAtPath:app.game])
        return fail(@"The game wasn't found", [NSString stringWithFormat:@"Expected it at %@.", app.game]);
    if (gameRunning(@"jmod-game"))
        return fail([NSString stringWithFormat:@"%@ is already running", app.name], @"Quit the running game first.");

    NSMutableDictionary *env = [NSProcessInfo.processInfo.environment mutableCopy];
    for (NSString *key in env.allKeys)
        if ([key hasPrefix:@"JMOD_GAMETYPE"] || [key hasPrefix:@"JMOD_SKIP_GAMES"] || [key hasPrefix:@"JMOD_MASTER_HOST_NAME"]
            || [key hasPrefix:@"JMOD_EDITOR"] || [key isEqual:@"JMOD_ORIGINAL_MAP"] || [key isEqual:@"JMOD_LOCAL_DRAFT"])
            [env removeObjectForKey:key];
    NSArray *off = app.oneGame ? @[] : (prefs[@"games_off"] ?: @[]);
    if (app.oneGame) {
        NSMutableArray *others = [NSMutableArray array];
        for (NSString *key in app.games)
            if (![key isEqual:@"mw2"] && !(app.codol && [key isEqual:@"codol"])) [others addObject:key];
        off = others;
    }
    NSArray *skip = nil;
    env[@"JMOD_GAMES"] = [app gamesRootSkipping:off skip:&skip];
    env[@"JMOD_MAPS_DIR"] = app.maps;
    if (app.nx1 && [off containsObject:@"nx1"]) skip = [skip ?: @[] arrayByAddingObject:@"nx1"];
    if (skip.count) env[@"JMOD_SKIP_GAMES"] = [skip componentsJoinedByString:@","];
    // NX1 sits outside the games folder. Switched off, it is named as nothing
    // (left out, a checkout's .env would name it again).
    if (app.nx1 && ![off containsObject:@"nx1"]) env[@"JMOD_NX1_ASSETS"] = app.nx1;
    else env[@"JMOD_NX1_ASSETS"] = @"";
    if (app.codol) {
        env[@"JMOD_EDITION"] = @"codol";
        if (!env[@"JMOD_PRESENT_MODE"]) env[@"JMOD_PRESENT_MODE"] = @"Fifo";
    } else if (app.fw) {
        env[@"JMOD_EDITION"] = @"fw";
        if (!env[@"JMOD_NX1_HOST"]) env[@"JMOD_NX1_HOST"] = @"iw4:mp_rust";
        if (!env[@"JMOD_PRESENT_MODE"]) env[@"JMOD_PRESENT_MODE"] = @"Fifo";
        NSString *ffmpeg = app.ffmpeg;
        if (ffmpeg && !env[@"JMOD_FFMPEG"]) env[@"JMOD_FFMPEG"] = ffmpeg;
    } else {
        [env removeObjectForKey:@"JMOD_EDITION"];
    }
    env[@"JMOD_SETTINGS_PATH"] = app.settingsPath;
    [env removeObjectForKey:@"JMOD_MONITOR_ID"];
    for (NSScreen *screen in NSScreen.screens) {
        NSNumber *number = screenNumber(screen);
        if ([number isEqual:prefs[@"monitor"]]) {
            env[@"JMOD_MONITOR_ID"] = number.stringValue;
            break;
        }
    }
    // Homebrew tools (ffmpeg) for anything the game runs.
    env[@"PATH"] = [@"/opt/homebrew/bin:/usr/local/bin:" stringByAppendingString:env[@"PATH"] ?: @"/usr/bin:/bin"];

    NSString *start = prefs[@"start"] ?: @"Main menu";
    NSString *map = [prefs[@"map"] isKindOfClass:NSString.class] ? prefs[@"map"] : @"";
    // The Python FW launcher saved a map's title (`Sandstorm`): find its file.
    if (app.fw && map.length && ![map hasPrefix:@"nx_"] && ![map hasPrefix:@"edit:"]) {
        NSString *title = map;
        map = @"";
        for (NSString *path in children(app.nx1)) {
            NSString *name = path.lastPathComponent;
            if (![name hasPrefix:@"mp_nx_"]) continue;
            NSString *stem = [[name componentsSeparatedByString:@"."][0] substringFromIndex:6];
            if ([nx1Title(stem) isEqualToString:title]) { map = [@"nx_" stringByAppendingString:stem]; break; }
        }
    }
    NSInteger lan = [prefs[@"lan"] hasPrefix:@"Host"] ? 1 : [prefs[@"lan"] hasPrefix:@"Join"] ? 2 : 0;
    if (lan == 2) start = @"Main menu";  // joining is FIND LOBBIES in the menu
    NSString *gametype = nil;
    for (NSArray *mode in app.oneGame ? @[@[@"Free-for-all", @"dm"], @[@"Team Deathmatch", @"war"], @[@"Domination", @"dom"],
                                     @[@"Demolition", @"dd"]]
                                 : @[@[@"Free-for-all", @"dm"], @[@"Team Deathmatch", @"war"], @[@"Domination", @"dom"], @[@"Demolition", @"dd"], @[@"Search and Destroy", @"sd"], @[@"Capture the Flag", @"ctf"], @[@"Headquarters", @"koth"], @[@"Gun Game", @"gun"], @[@"Sandbox", @"sandbox"]])
        if ([mode[0] isEqual:([start isEqual:@"Sandbox"] ? (prefs[@"sandbox_mode"] ?: @"Sandbox") : prefs[@"mode"])]) gametype = mode[1];
    NSMutableArray *args = [NSMutableArray array];
    NSMutableArray *cmds = [NSMutableArray array];
    NSInteger bots = [prefs[@"bots"] integerValue];
    if ([start isEqual:@"Minecraft"]) {
        [args addObjectsFromArray:@[@"map", @"minecraft:overworld"]];
    } else if ([start isEqual:@"Map editor"]) {
        // `jmod-game editor <map>` opens a sandbox map, or edits a retail map in place.
        NSString *name = [map hasPrefix:@"edit:"] ? [map substringFromIndex:5] : map;
        [args addObjectsFromArray:@[@"editor", name.length ? name : app.fw ? @"nx_sandstorm" : @"flatgrass"]];
    } else if ([start isEqual:@"Sandbox"]) {
        NSString *zone = [map isEqual:@"nx_pitstop"] ? @"nx1:mp_nx_pitstop" :
            (!map.length || [map isEqual:@"flatgrass"]) ? @"sandbox" : [@"sandbox_" stringByAppendingString:map];
        [args addObjectsFromArray:@[@"map", zone]];
        // A sandbox map with objectives plays as Domination, Demolition…
        env[@"JMOD_GAMETYPE"] = gametype ?: @"sandbox";
        if (bots > 0) [cmds addObjectsFromArray:@[@"wait world", [NSString stringWithFormat:@"bot add %ld", (long)bots]]];
    } else if (([start isEqual:@"Multiplayer map"] || [start isEqual:@"Map"]) && map.length) {
        [args addObjectsFromArray:@[@"map", map]];
        env[@"JMOD_GAMETYPE"] = gametype ?: @"dm";
        if ([prefs[@"original_map"] boolValue]) env[@"JMOD_ORIGINAL_MAP"] = @"1";
        if (bots > 0) [cmds addObjectsFromArray:@[@"wait world", [NSString stringWithFormat:@"bot add %ld", (long)bots]]];
    } else {
        [args addObject:@"menu"];
    }
    if (cmds.count) [args insertObjects:@[@"--cmds", [cmds componentsJoinedByString:@";"]] atIndexes:[NSIndexSet indexSetWithIndexesInRange:NSMakeRange(0, 2)]];

    // Joining with no address: the game's FIND LOBBIES finds hosts on this
    // network itself and trusts one after its pairing code is checked.
    if (lan == 2 && ![prefs[@"lan_addr"] length]) lan = 0;
    if (lan) {
        NSString *ca = [app.lanDir stringByAppendingPathComponent:@"ca.pem"];
        if (lan == 1) {
            NSString *error = nil;
            if (!startMaster(app, &error)) return fail(@"Couldn't host the LAN game", error);
            NSString *name = [[[SettingsFile alloc] initWithPath:app.settingsPath] get:@"player_name" fallback:app.name];
            env[@"JMOD_MASTER_ADDR"] = [NSString stringWithFormat:@"127.0.0.1:%d", kLanPort];
            env[@"JMOD_MASTER_HOST_NAME"] = [NSString stringWithFormat:@"%@'s game", name];
        } else {
            NSString *address = prefs[@"lan_addr"] ?: @"";
            if (![address containsString:@":"]) address = [NSString stringWithFormat:@"%@:%d", address, kLanPort];
            if (![files fileExistsAtPath:ca]) {
                NSOpenPanel *panel = [NSOpenPanel openPanel];
                panel.message = @"Choose the host's LAN key (ca.pem). The host finds it with Show LAN Key….";
                panel.prompt = @"Use Key";
                panel.allowedFileTypes = @[@"pem"];
                if ([panel runModal] != NSModalResponseOK) return 0;
                [files createDirectoryAtPath:app.lanDir withIntermediateDirectories:YES attributes:nil error:nil];
                NSError *error = nil;
                if (![files copyItemAtPath:panel.URL.path toPath:ca error:&error])
                    return fail(@"Couldn't copy the LAN key", error.localizedDescription);
            }
            env[@"JMOD_MASTER_ADDR"] = address;
        }
        env[@"JMOD_MASTER_SERVER_NAME"] = kLanServerName;
        env[@"JMOD_MASTER_CA_CERT"] = ca;
    }

    // The game's own log gets everything but a crash's last words: keep its
    // output beside it.
    [files createDirectoryAtPath:app.logs withIntermediateDirectories:YES attributes:nil error:nil];
    if (chdir(app.root.fileSystemRepresentation) != 0)
        return fail(@"Couldn't open the game folder", [NSString stringWithFormat:@"%@: %s", app.root, strerror(errno)]);
    NSString *log = [app.logs stringByAppendingPathComponent:@"game-stdout.log"];
    int out = open(log.fileSystemRepresentation, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (out >= 0) { dup2(out, STDOUT_FILENO); dup2(out, STDERR_FILENO); if (out > STDERR_FILENO) close(out); }
    int null = open("/dev/null", O_RDONLY);
    if (null >= 0) { dup2(null, STDIN_FILENO); if (null > STDIN_FILENO) close(null); }

    NSMutableArray *argv = [NSMutableArray arrayWithObject:app.game];
    [argv addObjectsFromArray:args];
    NSMutableArray *envp = [NSMutableArray array];
    for (NSString *key in env) [envp addObject:[NSString stringWithFormat:@"%@=%@", key, env[key]]];
    char **cargv = cStrings(argv), **cenv = cStrings(envp);
    execve(cargv[0], cargv, cenv);
    int saved = errno;
    return fail(@"Couldn't start the game", [NSString stringWithFormat:@"%@: %s", app.game, strerror(saved)]);
}

// Call of Duty Zombies, which has an engine of its own. What it keeps is in the jmod folder's Settings/Zombies, Data/zombies and Logs.
static int launchZombies(App *app) {
    NSFileManager *files = NSFileManager.defaultManager;
    if (![files isExecutableFileAtPath:app.game])
        return fail(@"The game wasn't found", [NSString stringWithFormat:@"Expected it at %@.", app.game]);
    if (gameRunning(app.game.lastPathComponent)) return fail(@"Zombies is already running", @"Quit the running game first.");
    NSString *data = [app.root stringByAppendingPathComponent:@"Data/zombies"];
    NSString *settings = [app.root stringByAppendingPathComponent:@"Settings/Zombies"];
    NSString *games = [data stringByAppendingPathComponent:@"games"];
    for (NSString *folder in @[games, settings, app.logs])
        [files createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
    // A games folder with Black Ops alone: jmod's can hold several.
    NSString *link = [games stringByAppendingPathComponent:@"bo1_game_files"];
    if ([[files attributesOfItemAtPath:link error:nil].fileType isEqual:NSFileTypeSymbolicLink])
        [files removeItemAtPath:link error:nil];
    NSError *error = nil;
    if (![files createSymbolicLinkAtPath:link withDestinationPath:app.games[@"bo1"] error:&error])
        return fail(@"Couldn't set up the game folder", error.localizedDescription);

    NSMutableDictionary *env = [NSProcessInfo.processInfo.environment mutableCopy];
    env[@"IW4L_GAMES"] = games;
    env[@"IW4L_ARTIFACTS_DIR"] = data;
    env[@"IW4L_LOG"] = [app.logs stringByAppendingPathComponent:@"zombies.log"];
    env[@"IW4L_SETTINGS_PATH"] = app.zombiesSettings;
    env[@"IW4L_PROFILE_PATH"] = [settings stringByAppendingPathComponent:@"profile.cfg"];
    env[@"IW4L_ACCOUNT_PATH"] = [settings stringByAppendingPathComponent:@"account.dat"];
    // The first start takes these over.
    env[@"JMOD_SETTINGS_PATH"] = [files fileExistsAtPath:app.zombiesFirstSettings] ? app.zombiesFirstSettings : app.settingsPath;
    [env removeObjectForKey:@"JMOD_ZOMBIES_MAP"];
    if ([app.prefs[@"zombies_start"] isEqual:@"Map"] && [app.prefs[@"zombies_map"] length] && ![env[@"JMOD_ZOMBIES_CMDS"] length])
        env[@"JMOD_ZOMBIES_MAP"] = app.prefs[@"zombies_map"];
    [env removeObjectForKey:@"JMOD_MONITOR_ID"];
    for (NSScreen *screen in NSScreen.screens)
        if ([screenNumber(screen) isEqual:app.prefs[@"monitor"]]) env[@"JMOD_MONITOR_ID"] = screenNumber(screen).stringValue;
    if ([env[@"JMOD_MUTE"] isEqual:@"1"]) env[@"IW4L_SOUND"] = @"off";

    if (chdir(app.root.fileSystemRepresentation) != 0)
        return fail(@"Couldn't open the game folder", [NSString stringWithFormat:@"%@: %s", app.root, strerror(errno)]);
    int out = open([app.logs stringByAppendingPathComponent:@"zombies-stdout.log"].fileSystemRepresentation, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (out >= 0) { dup2(out, STDOUT_FILENO); dup2(out, STDERR_FILENO); if (out > STDERR_FILENO) close(out); }
    NSMutableArray *argv = [NSMutableArray arrayWithObjects:app.game, @"menu", nil];
    NSString *cmds = env[@"JMOD_ZOMBIES_CMDS"];  // a console script, for tests
    if (cmds.length) [argv addObjectsFromArray:@[@"--cmds", cmds]];
    NSMutableArray *envp = [NSMutableArray array];
    for (NSString *key in env) [envp addObject:[NSString stringWithFormat:@"%@=%@", key, env[key]]];
    char **cargv = cStrings(argv), **cenv = cStrings(envp);
    execve(cargv[0], cargv, cenv);
    int saved = errno;
    return fail(@"Couldn't start the game", [NSString stringWithFormat:@"%@: %s", app.game, strerror(saved)]);
}

// ---------------------------------------------------------------------------

static void writePreview(NSAlert *alert, NSString *path) {
    [alert layout];
    NSView *content = alert.window.contentView;
    [content layoutSubtreeIfNeeded];
    NSBitmapImageRep *bitmap = [content bitmapImageRepForCachingDisplayInRect:content.bounds];
    [content cacheDisplayInRect:content.bounds toBitmapImageRep:bitmap];
    NSImage *image = [[NSImage alloc] initWithSize:content.bounds.size];
    [image lockFocus];
    [NSColor.windowBackgroundColor setFill];
    NSRectFill(content.bounds);
    NSImage *snapshot = [[NSImage alloc] initWithSize:content.bounds.size];
    [snapshot addRepresentation:bitmap];
    [snapshot drawInRect:content.bounds fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1];
    [image unlockFocus];
    NSBitmapImageRep *flat = [NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
    [[flat representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
}

int main(int argc, char **argv) {
    @autoreleasepool {
        BOOL bypass = NO, play = NO;
        NSString *preview = nil, *setupPreview = nil, *welcomePreview = nil;
        for (int i = 1; i < argc; i++) {
            if (!strcmp(argv[i], "--no-launcher")) bypass = YES;
            if (!strcmp(argv[i], "--play")) play = YES;  // tests: Play pressed at once
            if (!strncmp(argv[i], "--preview=", 10)) preview = @(argv[i] + 10);
            if (!strncmp(argv[i], "--setup-preview=", 16)) setupPreview = @(argv[i] + 16);
            if (!strncmp(argv[i], "--welcome-preview=", 18)) welcomePreview = @(argv[i] + 18);
        }
        [NSApplication sharedApplication];
        App *app = [App new];
        // A test's console script needs no dialog.
        if ([NSProcessInfo.processInfo.environment[@"JMOD_ZOMBIES_CMDS"] length]) bypass = YES;
        // Straight into the game, which brings its own window forward.
        if (app.zombies && bypass && [app ready]) return launchZombies(app);
        if (preview || setupPreview || welcomePreview) {
            NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        } else {
            NSApp.activationPolicy = NSApplicationActivationPolicyRegular;
            [NSApp activateIgnoringOtherApps:YES];
        }
        if (setupPreview) {
            writePreview(setupAlert(app, steamFolders(), NO), setupPreview);
            return 0;
        }
        if (welcomePreview) {
            if (NSProcessInfo.processInfo.environment[@"JMOD_PREVIEW_MOVED"]) app.movedOld = YES;
            writePreview(welcomeAlert(app), welcomePreview);
            return 0;
        }
        if (!app.zombies && !preview && !bypass && ![app.prefs[@"welcomed"] boolValue]) {
            if (!runWelcome(app)) return 0;
            [app save];
        }
        BOOL ready = [app ready];
        if (!preview && !ready && !runSetup(app)) return 0;
        [app save];
        if (bypass) return app.zombies ? launchZombies(app) : launch(app, app.prefs);
        while (YES) {
            Launcher *launcher = [Launcher new];
            launcher.app = app;
            launcher.settings = [app launcherSettings];
            [launcher build];
            if (preview) {
                // Let the folder sizes fill in first.
                [[NSRunLoop mainRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:3]];
                writePreview(launcher.alert, preview);
                return 0;
            }
            NSModalResponse response = play ? kPlay : [launcher.alert runModal];
            if (response == kFolders) {
                [launcher.alert.window orderOut:nil];
                runSetup(app);
                continue;
            }
            if (response != kPlay) return 0;
            [launcher remember];
            NSError *error = nil;
            if (![launcher.settings save:&error])
                return fail(@"Couldn't save the settings", error.localizedDescription);
            [launcher.alert.window orderOut:nil];
            return app.zombies ? launchZombies(app) : launch(app, app.prefs);
        }
    }
}
