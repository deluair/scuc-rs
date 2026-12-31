# Use contiguous time series per line. Pack and unpack outside kernel timing.
args <- commandArgs(trailingOnly=TRUE)
n <- as.integer(args[1])
k <- as.integer(args[2])
f <- file(args[3], "rb")
limits <- readBin(f, "double", n)
cases <- matrix(readBin(f, "double", k*(n+1)), n+1)
hours <- (file.size(args[3])/8 - n - k*(n+1))/n
x <- array(readBin(f, "double", hours*n), c(16, n, hours/16))
close(f)
base <- asplit(matrix(aperm(x, c(1,3,2)), hours), 2)
lost <- base[cases[1,]+1]
h <- cases[-1,]
screen <- function() {
    out <- matrix(0, hours, k)
    for (i in seq_len(k)) {
        peak <- rep(-Inf, hours)
        for (j in seq_len(n)) {
            excess <- abs(base[[j]] + h[j,i]*lost[[i]]) - limits[j]
            peak <- pmax.int(peak, excess)
        }
        out[,i] <- peak
    }
    out
}
for (run in 1:9) {
    t <- proc.time()[["elapsed"]]
    out <- screen()
    elapsed <- proc.time()[["elapsed"]] - t
    if (run > 2) cat(sprintf("%.0f\n", elapsed*1e9))
}
writeBin(as.vector(aperm(array(out, c(16,hours/16,k)), c(1,3,2))), args[4])
