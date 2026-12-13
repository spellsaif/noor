#include <condition_variable>
#include <cstdint>
#include <iostream>
#include <mutex>
#include <optional>
#include <thread>
#include <vector>

class BoundedChannel {
    std::mutex mtx_;
    std::condition_variable not_empty_;
    std::condition_variable not_full_;
    std::vector<int64_t> buf_;
    size_t head_ = 0;
    size_t len_ = 0;
    size_t cap_;
    int senders_;
    bool closed_ = false;

public:
    BoundedChannel(size_t cap, int senders) : buf_(cap), cap_(cap), senders_(senders) {}

    void send(int64_t v) {
        std::unique_lock<std::mutex> lk(mtx_);
        not_full_.wait(lk, [&] { return len_ < cap_ || closed_; });
        if (closed_) return;
        buf_[(head_ + len_) % cap_] = v;
        ++len_;
        not_empty_.notify_one();
    }

    void close_sender() {
        std::lock_guard<std::mutex> lk(mtx_);
        if (--senders_ <= 0) {
            closed_ = true;
            not_empty_.notify_all();
            not_full_.notify_all();
        }
    }

    std::optional<int64_t> recv() {
        std::unique_lock<std::mutex> lk(mtx_);
        not_empty_.wait(lk, [&] { return len_ > 0 || closed_; });
        if (len_ == 0) return std::nullopt;
        int64_t v = buf_[head_];
        head_ = (head_ + 1) % cap_;
        --len_;
        not_full_.notify_one();
        return v;
    }
};

int main() {
    BoundedChannel ch(64, 2);
    std::thread p1([&] {
        for (int64_t i = 1; i <= 200000; ++i) ch.send(i);
        ch.close_sender();
    });
    std::thread p2([&] {
        for (int64_t i = 1; i <= 200000; ++i) ch.send(i);
        ch.close_sender();
    });

    int64_t total = 0;
    while (auto v = ch.recv()) {
        total += *v;
    }
    p1.join();
    p2.join();
    std::cout << total << "\n";
    return 0;
}
