#include <cstdint>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

struct Span {
    uint32_t start;
    uint32_t len;
};

struct Tok {
    int64_t kind;
    Span span;
};

int main() {
    std::string seed = "token-payload-benchmark-over-twenty-three-bytes-alpha-beta-gamma-delta";
    int64_t checksum = 0;
    for (int iter = 0; iter < 4000; ++iter) {
        std::vector<char> str_buf;
        std::vector<Tok> toks;
        for (int j = 0; j < 200; ++j) {
            uint32_t start = static_cast<uint32_t>(str_buf.size());
            uint32_t len = static_cast<uint32_t>(seed.size());
            str_buf.resize(start + len);
            std::memcpy(str_buf.data() + start, seed.data(), len);
            toks.push_back(Tok{j % 7, Span{start, len}});
        }
        for (const Tok& t : toks) {
            checksum = (checksum + t.kind + t.span.len + (t.span.start % 17)) % 1000000007;
        }
    }
    std::cout << checksum << "\n";
    return 0;
}
