#include <iostream>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

struct RouteStat {
    long long hits;
    long long bytes;
};

int main() {
    std::vector<std::string> routes = {
        "GET /api/v1/users/profile HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/orders/recent HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/health/status HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/metrics/query HTTP/1.1 — zero_copy_request_line_buffer",
    };

    std::unordered_map<long long, RouteStat> counts;
    for (long long k = 0; k < 4; ++k) {
        counts[k] = RouteStat{0, 0};
    }

    const long long iters = 10000000;
    for (long long i = 0; i < iters; ++i) {
        long long idx = i % 4;
        std::string_view path = std::string_view(routes[idx]).substr(4, 21);
        auto it = counts.find(idx);
        if (it != counts.end()) {
            it->second.hits += 1;
            it->second.bytes += static_cast<long long>(path.size());
        }
    }

    long long checksum = 0;
    for (long long j = 0; j < 4; ++j) {
        const auto &st = counts.at(j);
        checksum += st.hits * (j + 1) + st.bytes;
    }
    std::cout << checksum << "\n";
    return 0;
}
