#include <cstdint>
#include <iostream>
#include <vector>

struct Handle {
    uint32_t idx;
    uint32_t gen;
};

struct Slot {
    uint32_t gen;
    uint32_t dense_idx;
};

struct Node {
    int64_t val;
    int64_t weight;
    Handle next;
};

class DensePool {
public:
    std::vector<Slot> slots;
    std::vector<Node> values;
    std::vector<uint32_t> dense_to_slot;
    uint32_t free_head = 0xFFFFFFFFu;

    Handle insert(Node node) {
        uint32_t sidx = 0, gen = 1;
        uint32_t d = static_cast<uint32_t>(values.size());
        if (free_head != 0xFFFFFFFFu) {
            sidx = free_head;
            free_head = slots[sidx].dense_idx;
            gen = slots[sidx].gen + 1u;
            if (gen == 0u) gen = 1u;
            slots[sidx].gen = gen;
            slots[sidx].dense_idx = d;
        } else {
            sidx = static_cast<uint32_t>(slots.size());
            slots.push_back(Slot{1u, d});
        }
        values.push_back(node);
        dense_to_slot.push_back(sidx);
        return Handle{sidx, gen};
    }

    bool remove(Handle h) {
        if (h.gen == 0u || h.idx >= slots.size() || slots[h.idx].gen != h.gen) return false;
        uint32_t d = slots[h.idx].dense_idx;
        uint32_t last = static_cast<uint32_t>(values.size() - 1);
        if (d != last) {
            uint32_t moved = dense_to_slot[last];
            values[d] = values[last];
            dense_to_slot[d] = moved;
            slots[moved].dense_idx = d;
        }
        values.pop_back();
        dense_to_slot.pop_back();
        slots[h.idx].gen += 1u;
        slots[h.idx].dense_idx = free_head;
        free_head = h.idx;
        return true;
    }
};

int main() {
    DensePool pool;
    std::vector<Handle> handles;
    handles.reserve(400000);
    Handle prev{0, 0};

    for (int64_t i = 0; i < 400000; ++i) {
        Handle h = pool.insert(Node{(i * 13 + 7) % 1000003, (i % 97) + 1, prev});
        prev = h;
        handles.push_back(h);
    }
    for (int64_t r = 0; r < 400000; r += 5) {
        pool.remove(handles[static_cast<size_t>(r)]);
    }
    for (int64_t j = 0; j < 40000; ++j) {
        pool.insert(Node{(j * 29 + 3) % 1000003, (j % 53) + 1, Handle{0, 0}});
    }

    int64_t checksum = 0;
    for (int pass = 0; pass < 300; ++pass) {
        for (Node& n : pool.values) {
            int64_t v = (n.val + n.weight) % 1000003;
            n.val = v;
            checksum = (checksum + v) % 1000000007;
        }
    }
    std::cout << pool.values.size() << "\n" << checksum << "\n";
    return 0;
}
