#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <stdint.h>
#include <math.h>
#include <pthread.h>
#define WORKERS 4
#define TILE 16

static uint64_t now(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) abort();
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static inline void screen(size_t n, const double *base, const double *lodf,
                          const double *lost, const double *limits, double *restrict out) {
    double peak[TILE];
    for (size_t j = 0; j < TILE; ++j) peak[j] = -INFINITY;
    for (size_t i = 0; i < n; ++i) {
        for (size_t j = 0; j < TILE; ++j) {
            double v = fabs(base[i*TILE+j] + lodf[i]*lost[j]) - limits[i];
            peak[j] = fmax(peak[j],v);
        }
    }
    for (size_t j = 0; j < TILE; ++j) out[j] = peak[j];
}

struct job {
    size_t first, end, n, k;
    const double *data;
    double *out;
};

static void *worker(void *ptr) {
    const struct job *job = ptr;
    const size_t n = job->n, k = job->k;
    const double *data = job->data;
    for (size_t t = job->first; t < job->end; ++t) {
        const double *base = data+n+k*(n+1)+t*n*TILE;
        for (size_t i = 0; i < k; ++i) {
            const double *row = data+n+i*(n+1);
            screen(n, base, row+1, base+(size_t)*row*TILE, data, job->out+(t*k+i)*TILE);
        }
    }
    return NULL;
}

int main(int argc, char **argv) {
    if (argc != 5) return 1;
    size_t n = strtoul(argv[1], NULL, 10), k = strtoul(argv[2], NULL, 10);
    FILE *f = fopen(argv[3], "rb");
    if (!f || !n || !k || fseek(f, 0, SEEK_END)) return 1;
    long len = ftell(f);
    if (len <= 0 || (size_t)len % sizeof(double)) return 1;
    rewind(f);
    size_t count = (size_t)len / sizeof(double), head = n + k*(n+1);
    if (count <= head || (count-head) % (n*TILE)) return 1;
    size_t tiles = (count-head)/(n*TILE), size = tiles*k*TILE;
    double *data = malloc(len), *out = malloc(size*sizeof(double));
    if (!data || !out || fread(data, sizeof(double), count, f) != count) return 1;
    fclose(f);
    for (size_t i = 0; i < k; i++) {
        double index = data[n+i*(n+1)];
        if (!(index >= 0 && index < n)) return 1;
    }
    for (int run = 0; run < 9; ++run) {
        uint64_t start = now();
        pthread_t threads[WORKERS];
        struct job jobs[WORKERS];
        size_t batch = (tiles+WORKERS-1)/WORKERS;
        for (size_t i = 0; i < WORKERS; i++) {
            size_t end = (i+1)*batch;
            jobs[i] = (struct job){i*batch, end < tiles ? end : tiles, n, k, data, out};
            if (pthread_create(&threads[i], NULL, worker, &jobs[i])) abort();
        }
        for (size_t i = 0; i < WORKERS; i++)
            if (pthread_join(threads[i], NULL)) abort();
        __asm__ volatile("" : : "r"(out) : "memory");
        uint64_t elapsed = now() - start;
        if (run >= 2) printf("%llu\n", (unsigned long long)elapsed);
    }
    f = fopen(argv[4], "wb");
    if (!f || fwrite(out, sizeof(double), size, f) != size) return 1;
    free(data);
    free(out);
    return fclose(f);
}
