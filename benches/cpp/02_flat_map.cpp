#include <cstdint>
#include <iostream>
#include <unordered_map>

int main() {
    std::unordered_map<int64_t, int64_t> m;
    const int64_t n = 200000;

    for (int64_t i = 0; i < n; ++i) {
        m[i] = (i * 17 + 3) % 1000003;
    }
    for (int64_t step = 0; step < 2000000; ++step) {
        int64_t k = (step * 7919) % n;
        int64_t delta = (step % 13) + 1;
        auto& v = m[k];
        v = (v + delta) % 1000003;
    }
    int64_t acc = 0;
    for (int64_t q = 0; q < n; ++q) {
        auto it = m.find(q);
        if (it != m.end()) {
            acc = (acc + it->second) % 1000000007;
        }
    }
    std::cout << m.size() << "\n" << acc << "\n";
    return 0;
}
