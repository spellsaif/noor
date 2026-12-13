#[derive(Clone, Copy)]
struct Handle {
    idx: u32,
    gen_num: u32,
}

struct Slot {
    gen_num: u32,
    dense_idx: u32,
}

#[derive(Clone, Copy)]
struct Node {
    val: i64,
    weight: i64,
    next: Option<Handle>,
}

struct DensePool {
    slots: Vec<Slot>,
    values: Vec<Node>,
    dense_to_slot: Vec<u32>,
    free_head: u32,
}

impl DensePool {
    fn new() -> Self {
        Self {
            slots: Vec::new(),
            values: Vec::new(),
            dense_to_slot: Vec::new(),
            free_head: u32::MAX,
        }
    }

    fn insert(&mut self, node: Node) -> Handle {
        let d = self.values.len() as u32;
        let (sidx, gen_num);
        if self.free_head != u32::MAX {
            sidx = self.free_head;
            self.free_head = self.slots[sidx as usize].dense_idx;
            let mut g = self.slots[sidx as usize].gen_num.wrapping_add(1);
            if g == 0 {
                g = 1;
            }
            gen_num = g;
            self.slots[sidx as usize].gen_num = gen_num;
            self.slots[sidx as usize].dense_idx = d;
        } else {
            sidx = self.slots.len() as u32;
            gen_num = 1;
            self.slots.push(Slot {
                gen_num: 1,
                dense_idx: d,
            });
        }
        self.values.push(node);
        self.dense_to_slot.push(sidx);
        Handle { idx: sidx, gen_num }
    }

    fn remove(&mut self, h: Handle) -> Option<Node> {
        if h.gen_num == 0 || h.idx as usize >= self.slots.len() {
            return None;
        }
        if self.slots[h.idx as usize].gen_num != h.gen_num {
            return None;
        }
        let d = self.slots[h.idx as usize].dense_idx as usize;
        let last = self.values.len() - 1;
        let out = self.values.swap_remove(d);
        self.dense_to_slot.swap_remove(d);
        if d != last {
            let moved = self.dense_to_slot[d] as usize;
            self.slots[moved].dense_idx = d as u32;
        }
        self.slots[h.idx as usize].gen_num = self.slots[h.idx as usize].gen_num.wrapping_add(1);
        self.slots[h.idx as usize].dense_idx = self.free_head;
        self.free_head = h.idx;
        Some(out)
    }
}

fn main() {
    let mut pool = DensePool::new();
    let mut handles = Vec::with_capacity(400_000);
    let mut prev: Option<Handle> = None;

    for i in 0..400_000i64 {
        let h = pool.insert(Node {
            val: (i * 13 + 7) % 1_000_003,
            weight: (i % 97) + 1,
            next: prev,
        });
        prev = Some(h);
        handles.push(h);
    }
    for r in (0..400_000usize).step_by(5) {
        pool.remove(handles[r]);
    }
    for j in 0..40_000i64 {
        pool.insert(Node {
            val: (j * 29 + 3) % 1_000_003,
            weight: (j % 53) + 1,
            next: None,
        });
    }

    let mut checksum: i64 = 0;
    for _ in 0..300 {
        for n in &mut pool.values {
            let v = (n.val + n.weight) % 1_000_003;
            n.val = v;
            checksum = (checksum + v) % 1_000_000_007;
        }
    }
    println!("{}\n{}", pool.values.len(), checksum);
}
