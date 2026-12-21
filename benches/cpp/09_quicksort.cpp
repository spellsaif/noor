#include <cstdint>
#include <iostream>
#include <utility>
#include <vector>

int main() {
    const int64_t n = 1000000;
    std::vector<int64_t> a;
    a.reserve(static_cast<size_t>(n));
    int64_t s = 42;
    for (int64_t i = 0; i < n; ++i) {
        s = (s * 1103515245LL + 12345LL) % 2147483648LL;
        a.push_back(s);
    }

    std::vector<int64_t> stack_lo, stack_hi;
    stack_lo.reserve(128);
    stack_hi.reserve(128);
    stack_lo.push_back(0);
    stack_hi.push_back(n - 1);

    while (!stack_lo.empty()) {
        int64_t lo = stack_lo.back(); stack_lo.pop_back();
        int64_t hi = stack_hi.back(); stack_hi.pop_back();
        while (lo < hi) {
            int64_t mid = lo + (hi - lo) / 2;
            int64_t pivot = a[mid];
            int64_t l = lo, r = hi;
            while (l <= r) {
                while (a[l] < pivot) ++l;
                while (a[r] > pivot) --r;
                if (l <= r) {
                    std::swap(a[l], a[r]);
                    ++l;
                    --r;
                }
            }
            if (r - lo < hi - l) {
                if (l < hi) { stack_lo.push_back(l); stack_hi.push_back(hi); }
                hi = r;
            } else {
                if (lo < r) { stack_lo.push_back(lo); stack_hi.push_back(r); }
                lo = l;
            }
        }
    }

    int64_t checksum = 0;
    for (int64_t k = 0; k < n; ++k) {
        if (k > 0 && a[k] < a[k - 1]) {
            std::cout << -1 << "\n";
            return 0;
        }
        checksum = (checksum + (a[k] % 1000003LL) * (k + 1)) % 1000000007LL;
    }
    std::cout << checksum << "\n";
    return 0;
}
