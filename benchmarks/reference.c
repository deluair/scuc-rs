#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <stdint.h>

static uint64_t now(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) abort();
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static inline void post_flows(size_t n, const double *restrict base,
                              const double *restrict lodf, double lost,
                              double *restrict output) {
    for (size_t i = 0; i < n; ++i) output[i] = base[i] + lost * lodf[i];
}

int main(int argc, char **argv) {
    if (argc != 4) return 1;
    size_t n = strtoul(argv[1], NULL, 10);
    FILE *f = fopen(argv[2], "rb");
    if (!f || !n || fseek(f, 0, SEEK_END)) return 1;
    long len = ftell(f);
    if (len <= 0 || (size_t)len % sizeof(double)) return 1;
    rewind(f);
    size_t count = (size_t)len / sizeof(double);
    if (count <= n || (count - n) % (n + 1)) return 1;
    size_t rows = (count - n) / (n + 1);
    double *data = malloc(len), *out = malloc(rows * n * sizeof(double));
    if (!data || !out || fread(data, sizeof(double), count, f) != count) return 1;
    fclose(f);
    for (int run = 0; run < 16; ++run) {
        uint64_t start = now();
        for (int r = 0; r < 2000; ++r) {
            for (size_t k = 0; k < rows; ++k) {
                const double *row = data + n + k * (n + 1);
                post_flows(n, data, row + 1, *row, out + k*n);
            }
            __asm__ volatile("" : : "r"(out) : "memory");
        }
        uint64_t elapsed = now() - start;
        if (run >= 5) printf("%llu\n", (unsigned long long)elapsed);
    }
    f = fopen(argv[3], "wb");
    if (!f || fwrite(out, sizeof(double), rows*n, f) != rows*n) return 1;
    free(data);
    free(out);
    return fclose(f);
}
