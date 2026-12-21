#include <cstdint>
#include <iostream>
#include <vector>

int main() {
    const int64_t n = 20000000;
    std::vector<uint8_t> is_prime(static_cast<size_t>(n + 1), 1);
    is_prime[0] = 0;
    is_prime[1] = 0;
    for (int64_t p = 2; p * p <= n; ++p) {
        if (is_prime[p]) {
            for (int64_t m = p * p; m <= n; m += p) {
                is_prime[m] = 0;
            }
        }
    }
    int64_t count = 0;
    int64_t sum = 0;
    for (int64_t k = 2; k <= n; ++k) {
        if (is_prime[k]) {
            ++count;
            sum += k;
        }
    }
    std::cout << count << "\n" << sum << "\n";
    return 0;
}
