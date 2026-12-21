#include <cstdint>
#include <iostream>
#include <utility>
#include <vector>

static void heap_push(std::vector<int64_t> &hd, std::vector<int64_t> &hn, int64_t d, int64_t u) {
    hd.push_back(d);
    hn.push_back(u);
    size_t idx = hd.size() - 1;
    while (idx > 0) {
        size_t parent = (idx - 1) / 2;
        if (hd[parent] <= hd[idx]) break;
        std::swap(hd[parent], hd[idx]);
        std::swap(hn[parent], hn[idx]);
        idx = parent;
    }
}

static void heap_pop(std::vector<int64_t> &hd, std::vector<int64_t> &hn) {
    hd[0] = hd.back();
    hn[0] = hn.back();
    hd.pop_back();
    hn.pop_back();
    size_t n = hd.size();
    size_t idx = 0;
    while (true) {
        size_t left = idx * 2 + 1;
        size_t right = left + 1;
        size_t smallest = idx;
        if (left < n && hd[left] < hd[smallest]) smallest = left;
        if (right < n && hd[right] < hd[smallest]) smallest = right;
        if (smallest == idx) break;
        std::swap(hd[idx], hd[smallest]);
        std::swap(hn[idx], hn[smallest]);
        idx = smallest;
    }
}

int main() {
    const int64_t v_count = 50000;
    const int64_t deg = 6;
    std::vector<int64_t> to, wt;
    to.reserve(static_cast<size_t>(v_count * deg));
    wt.reserve(static_cast<size_t>(v_count * deg));
    for (int64_t u = 0; u < v_count; ++u) {
        for (int64_t k = 0; k < deg; ++k) {
            to.push_back((u * 7919LL + k * 104729LL + 13LL) % v_count);
            wt.push_back(((u + k * 17LL) % 97LL) + 1LL);
        }
    }

    const int64_t inf = 1000000000000LL;
    std::vector<int64_t> dist(static_cast<size_t>(v_count), inf);
    dist[0] = 0;
    std::vector<int64_t> hd, hn;
    hd.reserve(static_cast<size_t>(v_count));
    hn.reserve(static_cast<size_t>(v_count));
    heap_push(hd, hn, 0, 0);

    while (!hd.empty()) {
        int64_t d = hd[0];
        int64_t cur = hn[0];
        heap_pop(hd, hn);
        if (d > dist[cur]) continue;
        int64_t base = cur * deg;
        for (int64_t k = 0; k < deg; ++k) {
            int64_t nxt = to[base + k];
            int64_t nd = d + wt[base + k];
            if (nd < dist[nxt]) {
                dist[nxt] = nd;
                heap_push(hd, hn, nd, nxt);
            }
        }
    }

    int64_t reached = 0, checksum = 0;
    for (int64_t j = 0; j < v_count; ++j) {
        if (dist[j] < inf) {
            ++reached;
            checksum = (checksum + dist[j]) % 1000000007LL;
        }
    }
    std::cout << reached << "\n" << checksum << "\n";
    return 0;
}
