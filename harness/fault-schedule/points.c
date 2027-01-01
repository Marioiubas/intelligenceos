/* Preloaded into the real `intelos`, unchanged. At each point that matters it tells the harness what the program is about
   to do, and waits for the answer. So the harness knows the order of everything, and can hold the program or kill it
   right there. The program never learns of it.

   It also gives the program its clock, and makes the ledger's files unreadable or full when the harness says so.

   The points:
     starts                    the program is there and is watched
     config, data, file PATH   the program opens intelos.toml, the data set, or another file of the workspace
     ledger                    SQLite opens the ledger
     spawn ARGS                it starts another program
     sql TEXT, done TEXT       a statement of the ledger begins, and is over
     locks KIND                SQLite asks the kernel for a lock on the ledger: `read` or `write`
     says TEXT                 it writes to standard output or error, or answers a request (HTTP ...)
     asked TEXT                it has received a request
     sends TEXT                it sends a request to a model
     failed KIND               a read or a write of the ledger fails because the harness wants it

   SQL is read with sqlite3_trace_v2, which is SQLite's own public function for this. The locks are seen on the other
   side of SQLite, in what it asks the kernel: nothing that names a statement takes part in that. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <link.h>
#include <pthread.h>
#include <spawn.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

/* The file `shared` of the harness. */
struct shared {
    volatile int64_t monotonic, realtime; /* nanoseconds */
    volatile int64_t unreadable, unwritable;
};
static struct shared *shared;
static char root[400]; /* the folder of this run */
static __thread int line = -1, inside;

#define NEXT(name) static __typeof__(name) *next; if (!next) next = dlsym(RTLD_NEXT, #name)

static void die(const char *why) {
    dprintf(2, "fault-schedule: %s\n", why);
    _exit(99);
}

/* Says something to the harness and waits until it may go on. */
static void tell(const char *what, const char *text, size_t length) {
    if (!shared || inside) return;
    inside = 1;
    int before = errno;
    if (line < 0) {
        struct sockaddr_un to = {.sun_family = AF_UNIX}; /* a name of 107 characters at most, so not the whole path */
        int folder = syscall(SYS_openat, AT_FDCWD, root, O_PATH | O_CLOEXEC);
        snprintf(to.sun_path, sizeof to.sun_path, "/proc/self/fd/%d/harness", folder);
        line = syscall(SYS_socket, AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (line < 0 || syscall(SYS_connect, line, &to, sizeof to)) die("the harness is not there");
        syscall(SYS_close, folder);
    }
    char message[1200];
    if (length > 900) length = 900;
    /* with the time that the program would be told now */
    int n = snprintf(message, sizeof message, "%d %ld %ld %s ", getpid(), (long)syscall(SYS_gettid), (long)shared->realtime, what);
    for (size_t i = 0; i < length; i++) /* one message is one line: a line of the text ends with \v */
        message[n++] = text[i] == '\n' ? '\v' : (unsigned char)text[i] < ' ' ? ' ' : text[i];
    message[n++] = '\n';
    for (int sent = 0; sent < n;) {
        long k = syscall(SYS_write, line, message + sent, n - sent);
        if (k <= 0) die("the harness does not listen");
        sent += k;
    }
    char answer;
    long k;
    do k = syscall(SYS_read, line, &answer, 1); while (k < 0 && errno == EINTR);
    if (k != 1) die("the harness has gone");
    errno = before;
    inside = 0;
}

/* ---------- SQLite, which is a part of the program ---------- */

struct db; struct statement;
static char *(*sql_of)(struct statement *);
static void (*give_back)(void *);
static struct db *(*db_of)(struct statement *);
static int (*forget_pages)(struct db *);
static int (*trace)(struct db *, unsigned, int (*)(unsigned, void *, void *, void *), void *);
enum { BEGINS = 1, OVER = 2 };

static int statement(unsigned what, void *context, void *p, void *x) {
    (void)context;
    /* A trigger reports itself as a comment, in the middle of its statement. */
    if (what == BEGINS && !strncmp(x, "--", 2)) return 0;
    char *text = sql_of(p);
    if (!text) die("SQLite does not say what it does");
    tell(what == BEGINS ? "sql" : "done", text, strlen(text));
    give_back(text);
    /* What SQLite still has in memory needs no read. So while the disk fails it has to forget that. It may have begun to
       fail while the program was waiting here. */
    if (what == BEGINS && shared->unreadable) forget_pages(db_of(p));
    return 0;
}

static int opened(struct db *db, const char **error, const void *api) {
    (void)error, (void)api;
    return trace(db, BEGINS | OVER, statement, 0);
}

static int first(struct dl_phdr_info *info, size_t size, void *base) {
    (void)size;
    *(uintptr_t *)base = info->dlpi_addr;
    return 1;
}

static void find_sqlite(void) {
    uintptr_t base;
    dl_iterate_phdr(first, &base);
    int fd = syscall(SYS_openat, AT_FDCWD, "/proc/self/exe", O_RDONLY | O_CLOEXEC);
    struct stat s;
    if (fd < 0 || fstat(fd, &s)) die("the program cannot be read");
    char *file = mmap(0, s.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    syscall(SYS_close, fd);
    if (file == MAP_FAILED) die("the program cannot be read");
    int (*at_open)(void (*)(void)) = 0;
    struct { const char *name; void **to; } wanted[] = {
        {"sqlite3_expanded_sql", (void **)&sql_of}, {"sqlite3_free", (void **)&give_back}, {"sqlite3_db_handle", (void **)&db_of},
        {"sqlite3_db_release_memory", (void **)&forget_pages}, {"sqlite3_trace_v2", (void **)&trace},
        {"sqlite3_auto_extension", (void **)&at_open}};
    Elf64_Ehdr *head = (void *)file;
    Elf64_Shdr *sections = (void *)(file + head->e_shoff);
    for (int i = 0; i < head->e_shnum; i++) {
        if (sections[i].sh_type != SHT_SYMTAB) continue;
        Elf64_Sym *symbols = (void *)(file + sections[i].sh_offset);
        const char *names = file + sections[sections[i].sh_link].sh_offset;
        for (size_t k = 0; k < sections[i].sh_size / sizeof *symbols; k++)
            for (size_t w = 0; w < sizeof wanted / sizeof *wanted; w++)
                if (symbols[k].st_value && !strcmp(names + symbols[k].st_name, wanted[w].name))
                    *wanted[w].to = (void *)(base + symbols[k].st_value);
    }
    munmap(file, s.st_size);
    for (size_t w = 0; w < sizeof wanted / sizeof *wanted; w++)
        if (!*wanted[w].to) die("the program has no symbols of SQLite: build it without `strip`");
    if (at_open((void (*)(void))opened)) die("SQLite refuses to be watched");
}

__attribute__((constructor)) static void start(void) {
    const char *folder = getenv("FAULT_SCHEDULE"), *program = getenv("FAULT_SCHEDULE_PROGRAM");
    char path[500];
    long n = syscall(SYS_readlinkat, AT_FDCWD, "/proc/self/exe", path, sizeof path - 1);
    if (!folder || !program || n <= 0) return;
    path[n] = 0;
    if (strcmp(path, program)) return; /* git, sh and the like run as they are */
    if (snprintf(root, sizeof root, "%s", folder) >= (int)sizeof root) die("the name of the folder is too long");
    snprintf(path, sizeof path, "%s/shared", root);
    int fd = syscall(SYS_openat, AT_FDCWD, path, O_RDONLY | O_CLOEXEC);
    void *m = mmap(0, sizeof *shared, PROT_READ, MAP_SHARED, fd, 0);
    if (fd < 0 || m == MAP_FAILED) die("there is no clock");
    syscall(SYS_close, fd);
    find_sqlite();
    shared = m;
    tell("starts", "", 0);
}

/* ---------- the clock ---------- */

int clock_gettime(clockid_t id, struct timespec *t) {
    NEXT(clock_gettime);
    if (!shared || (id != CLOCK_MONOTONIC && id != CLOCK_REALTIME && id != CLOCK_BOOTTIME)) return next(id, t);
    int64_t now = id == CLOCK_REALTIME ? shared->realtime : shared->monotonic;
    t->tv_sec = now / 1000000000;
    t->tv_nsec = now % 1000000000;
    return 0;
}

/* ---------- files ---------- */

static int ends(const char *path, const char *with) {
    size_t n = strlen(path), k = strlen(with);
    return n >= k && !strcmp(path + n - k, with);
}

static void opens(const char *path) {
    if (!shared || inside) return;
    size_t n = strlen(root);
    if (strncmp(path, root, n) && path[0] == '/') return;
    if (ends(path, "/intelos.toml")) tell("config", "", 0);
    else if (ends(path, "/data.jsonl")) tell("data", "", 0);
    else if (ends(path, "/ledger.db")) tell("ledger", "", 0);
    else if (!strstr(path, "ledger.db")) tell("file", path, strlen(path));
}

#define OPEN(name) \
    int name(const char *path, int flags, ...) { \
        NEXT(name); \
        va_list more; va_start(more, flags); int mode = va_arg(more, int); va_end(more); \
        opens(path); \
        return next(path, flags, mode); \
    }
OPEN(open)
OPEN(open64)

/* Whether this is one of the three files of the ledger. */
static int of_the_ledger(int fd) {
    char link[40], path[500];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    long n = syscall(SYS_readlinkat, AT_FDCWD, link, path, sizeof path - 1);
    if (n <= 0) return 0;
    path[n] = 0;
    return strstr(path, "/ledger.db") != 0;
}

static int refuses(int fd, int write) {
    if (!shared || inside || !(shared->unreadable || (write && shared->unwritable)) || !of_the_ledger(fd)) return 0;
    tell("failed", write ? "write" : "read", write ? 5 : 4);
    errno = write ? ENOSPC : EIO;
    return 1;
}

ssize_t pread64(int fd, void *to, size_t n, off64_t at) {
    NEXT(pread64);
    return refuses(fd, 0) ? -1 : next(fd, to, n, at);
}
ssize_t pread(int fd, void *to, size_t n, off_t at) {
    NEXT(pread);
    return refuses(fd, 0) ? -1 : next(fd, to, n, at);
}
ssize_t pwrite64(int fd, const void *from, size_t n, off64_t at) {
    NEXT(pwrite64);
    return refuses(fd, 1) ? -1 : next(fd, from, n, at);
}
ssize_t pwrite(int fd, const void *from, size_t n, off_t at) {
    NEXT(pwrite);
    return refuses(fd, 1) ? -1 : next(fd, from, n, at);
}

/* SQLite's locks on the file `ledger.db-shm`: byte 120 is the one writer's, 123 to 127 are the readers'. */
static void locks(int command, void *argument) {
    if (!shared || inside || (command != F_SETLK && command != F_SETLKW)) return;
    struct flock *l = argument;
    if (l->l_len != 1) return;
    if (l->l_type == F_WRLCK && l->l_start == 120) tell("locks", "write", 5);
    if (l->l_type == F_RDLCK && l->l_start >= 123 && l->l_start <= 127) tell("locks", "read", 4);
}

int fcntl(int fd, int command, ...) {
    NEXT(fcntl);
    va_list more; va_start(more, command); void *argument = va_arg(more, void *); va_end(more);
    locks(command, argument);
    return next(fd, command, argument);
}
int fcntl64(int fd, int command, ...) {
    NEXT(fcntl64);
    va_list more; va_start(more, command); void *argument = va_arg(more, void *); va_end(more);
    locks(command, argument);
    return next(fd, command, argument);
}

/* ---------- what it says and hears ---------- */

static int begins(const char *text, size_t n, const char *with) {
    size_t k = strlen(with);
    return n >= k && !memcmp(text, with, k);
}

static void writes(int fd, const char *text, size_t n) {
    if (!shared || inside) return;
    if (begins(text, n, "HTTP/1.1 ")) tell("says", text, n);
    else if (begins(text, n, "POST /")) tell("sends", text, n);
    else if (fd == 1 || fd == 2) tell("says", text, n);
}
static void received(const char *text, ssize_t n) {
    if (shared && !inside && n > 0 && begins(text, n, "POST /")) tell("asked", text, n);
}

ssize_t write(int fd, const void *from, size_t n) {
    NEXT(write);
    writes(fd, from, n);
    return next(fd, from, n);
}
ssize_t writev(int fd, const struct iovec *from, int count) {
    NEXT(writev);
    if (count > 0) writes(fd, from[0].iov_base, from[0].iov_len);
    return next(fd, from, count);
}
ssize_t send(int fd, const void *from, size_t n, int flags) {
    NEXT(send);
    writes(fd, from, n);
    return next(fd, from, n, flags);
}
ssize_t read(int fd, void *to, size_t n) {
    NEXT(read);
    ssize_t k = next(fd, to, n);
    received(to, k);
    return k;
}
ssize_t recv(int fd, void *to, size_t n, int flags) {
    NEXT(recv);
    ssize_t k = next(fd, to, n, flags);
    received(to, k);
    return k;
}

/* ---------- other programs ---------- */

static void spawns(char *const *arguments) {
    char text[900];
    size_t n = 0;
    for (; *arguments && n + strlen(*arguments) + 2 < sizeof text; arguments++)
        n += snprintf(text + n, sizeof text - n, "%s%s", n ? " " : "", *arguments);
    tell("spawn", text, n);
}
int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *how,
                 char *const arguments[], char *const environment[]) {
    NEXT(posix_spawnp);
    spawns(arguments);
    return next(pid, file, actions, how, arguments, environment);
}
int posix_spawn(pid_t *pid, const char *file, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *how,
                char *const arguments[], char *const environment[]) {
    NEXT(posix_spawn);
    spawns(arguments);
    return next(pid, file, actions, how, arguments, environment);
}
